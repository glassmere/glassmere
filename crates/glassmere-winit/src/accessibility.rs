use accesskit::{
    Action, ActionData, ActionRequest, Node, NodeId, Rect, Role, ScrollUnit, TextDirection,
    TextPosition, TextSelection, TreeId, TreeInfo, TreeUpdate,
};
use glassmere_core::{
    Action as CoreAction, Context, EditorPoint, EditorText, NodeId as CoreNodeId, Role as CoreRole,
};
use std::ops::Range;

/// Text runs take ids no node of the tree has: the top bit, the editor they
/// belong to, the paragraph, the wrapped line of the paragraph and the piece
/// of the line. They name text, not a place in the list, so a line keeps its
/// id when others scroll out of the declared window or are inserted around it.
/// A part that does not fit its bits stops at the largest value, and runs
/// that then share an id are left out.
const RUN_ID: u64 = 1 << 63;
const OWNER_BITS: u32 = 24;
const PARAGRAPH_BITS: u32 = 22;
const WRAP_BITS: u32 = 9;
const PIECE_BITS: u32 = 8;

/// The platform tree indexes the characters and word starts of a run in a
/// byte, so a longer line is cut into several runs.
const RUN_CHARACTERS: usize = 255;

/// A stretch of the characters of one line of an editor.
struct Run {
    id: NodeId,
    line: usize,
    characters: Range<usize>,
}

fn run_id(owner: CoreNodeId, paragraph: usize, wrap: usize, piece: usize) -> NodeId {
    let part = |value: u64, bits: u32| value.min((1 << bits) - 1);
    let mut id = part(owner.0, OWNER_BITS);
    id = id << PARAGRAPH_BITS | part(paragraph as u64, PARAGRAPH_BITS);
    id = id << WRAP_BITS | part(wrap as u64, WRAP_BITS);
    id = id << PIECE_BITS | part(piece as u64, PIECE_BITS);
    NodeId(RUN_ID | id)
}

fn runs(owner: CoreNodeId, text: &EditorText) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    let mut wrap = 0;
    for (line, entry) in text.lines.iter().enumerate() {
        wrap = match line.checked_sub(1).map(|before| &text.lines[before]) {
            Some(before) if before.paragraph == entry.paragraph => wrap + 1,
            _ => 0,
        };
        let count = entry.characters.len();
        let mut from = 0;
        let mut piece = 0;
        loop {
            let to = (from + RUN_CHARACTERS).min(count);
            let id = run_id(owner, entry.paragraph, wrap, piece);
            if runs.last().is_none_or(|last| last.id != id) {
                runs.push(Run {
                    id,
                    line,
                    characters: from..to,
                });
            }
            if to == count {
                break;
            }
            from = to;
            piece += 1;
        }
    }
    runs
}

/// Where the run nodes are, as the platform expects a selection.
fn text_position(text: &EditorText, runs: &[Run], point: EditorPoint) -> Option<TextPosition> {
    let of_paragraph = |line: &&glassmere_core::EditorLine| line.paragraph == point.paragraph;
    let line = text
        .lines
        .iter()
        .rposition(|line| of_paragraph(&line) && line.start <= point.byte)
        .or_else(|| text.lines.iter().rposition(|line| of_paragraph(&line)))?;
    let entry = &text.lines[line];
    let offset = point.byte.saturating_sub(entry.start);
    let (mut index, mut at) = (0, 0);
    for character in &entry.characters {
        if at >= offset {
            break;
        }
        at += character.len;
        index += 1;
    }
    let count = entry.characters.len();
    let run = runs.iter().position(|run| {
        run.line == line
            && index >= run.characters.start
            && (index < run.characters.end || run.characters.end == count)
    })?;
    Some(TextPosition {
        node: runs[run].id,
        character_index: index - runs[run].characters.start,
    })
}

/// The place in the editor a position of the platform stands for.
fn editor_point(text: &EditorText, runs: &[Run], position: TextPosition) -> Option<EditorPoint> {
    let run = runs.iter().find(|run| run.id == position.node)?;
    let line = run.line;
    let entry = &text.lines[line];
    let index = (run.characters.start + position.character_index).min(entry.characters.len());
    let byte: usize = entry.characters[..index]
        .iter()
        .map(|character| character.len)
        .sum();
    // The line break that ends a paragraph is a character of its last line,
    // and the place after it is the start of the next paragraph.
    let last_of_paragraph = text
        .lines
        .get(line + 1)
        .is_none_or(|next| next.paragraph != entry.paragraph);
    Some(
        if last_of_paragraph && entry.text.ends_with('\n') && byte == entry.text.len() {
            EditorPoint {
                paragraph: entry.paragraph + 1,
                byte: 0,
            }
        } else {
            EditorPoint {
                paragraph: entry.paragraph,
                byte: entry.start + byte,
            }
        },
    )
}

/// The text run nodes of an editor and the selection in them.
fn text_runs(
    owner: CoreNodeId,
    text: &EditorText,
    scale: f64,
) -> (Vec<(NodeId, Node)>, Option<TextSelection>) {
    let runs = runs(owner, text);
    let nodes = runs
        .iter()
        .enumerate()
        .map(|(index, run)| {
            let entry = &text.lines[run.line];
            let characters = &entry.characters[run.characters.clone()];
            // Byte offset of each character of the line, and the end.
            let mut starts = Vec::with_capacity(entry.characters.len() + 1);
            let mut at = 0;
            for character in &entry.characters {
                starts.push(at);
                at += character.len;
            }
            starts.push(at);
            let bytes = starts[run.characters.start]..starts[run.characters.end];
            let mut node = Node::new(Role::TextRun);
            node.set_value(&entry.text[bytes.clone()]);
            node.set_character_lengths(
                characters
                    .iter()
                    .map(|character| character.len as u8)
                    .collect::<Vec<_>>(),
            );
            let bounds = entry.bounds;
            let (first, last) = characters.iter().fold((f32::MAX, f32::MIN), |(a, b), c| {
                (a.min(c.position), b.max(c.position + c.width))
            });
            let (first, last) = if characters.is_empty() {
                (0.0, 0.0)
            } else {
                (first, last)
            };
            // Positions are measured from the edge a line starts at.
            let (left, right) = if entry.rtl {
                (
                    bounds.x + bounds.width - last,
                    bounds.x + bounds.width - first,
                )
            } else {
                (bounds.x + first, bounds.x + last)
            };
            node.set_bounds(Rect {
                x0: f64::from(left) * scale,
                y0: f64::from(bounds.y) * scale,
                x1: f64::from(right) * scale,
                y1: f64::from(bounds.y + bounds.height) * scale,
            });
            node.set_character_positions(
                characters
                    .iter()
                    .map(|c| ((c.position - first) as f64 * scale) as f32)
                    .collect::<Vec<_>>(),
            );
            node.set_character_widths(
                characters
                    .iter()
                    .map(|c| (f64::from(c.width) * scale) as f32)
                    .collect::<Vec<_>>(),
            );
            node.set_word_starts(
                entry
                    .word_starts
                    .iter()
                    .filter_map(|start| starts.binary_search(start).ok())
                    .filter(|character| run.characters.contains(character))
                    .map(|character| (character - run.characters.start) as u8)
                    .collect::<Vec<_>>(),
            );
            node.set_text_direction(if entry.rtl {
                TextDirection::RightToLeft
            } else {
                TextDirection::LeftToRight
            });
            if index > 0 && runs[index - 1].line == run.line {
                node.set_previous_on_line(runs[index - 1].id);
            }
            if runs
                .get(index + 1)
                .is_some_and(|next| next.line == run.line)
            {
                node.set_next_on_line(runs[index + 1].id);
            }
            (run.id, node)
        })
        .collect();
    let selection = text.selection.and_then(|selection| {
        text_position(text, &runs, selection.anchor).zip(text_position(
            text,
            &runs,
            selection.focus,
        ))
    });
    (
        nodes,
        selection.map(|(anchor, focus)| TextSelection { anchor, focus }),
    )
}

pub(crate) fn tree(context: &Context, title: &str, scale: f64) -> TreeUpdate {
    let root = context.root();
    let snapshots = context.snapshots();
    let popups: Vec<_> = snapshots
        .iter()
        .filter(|node| node.is_popup)
        .map(|node| node.id)
        .collect();
    let focus = context
        .focused()
        .and_then(|id| {
            context
                .node(id)
                .and_then(|node| node.active_descendant)
                .or(Some(id))
        })
        .unwrap_or(root);
    let nodes = snapshots
        .into_iter()
        .flat_map(|snapshot| {
            let (runs, selection) = context
                .editor_text(snapshot.id)
                .map(|text| text_runs(snapshot.id, &text, scale))
                .unwrap_or_default();
            let role = if snapshot.id == root {
                Role::Window
            } else {
                match snapshot.semantics.role {
                    CoreRole::Group => Role::GenericContainer,
                    CoreRole::Label => Role::Label,
                    CoreRole::Button | CoreRole::MenuButton => Role::Button,
                    CoreRole::ScrollView => Role::ScrollView,
                    CoreRole::TextInput => Role::TextInput,
                    CoreRole::MultilineTextInput => Role::MultilineTextInput,
                    CoreRole::PasswordInput => Role::PasswordInput,
                    CoreRole::Checkbox if snapshot.semantics.switch => Role::Switch,
                    CoreRole::Checkbox => Role::CheckBox,
                    CoreRole::Radio => Role::RadioButton,
                    CoreRole::Slider => Role::Slider,
                    CoreRole::ComboBox => Role::ComboBox,
                    CoreRole::Menu => Role::Menu,
                    CoreRole::ListBox => Role::ListBox,
                    CoreRole::Option => Role::ListBoxOption,
                    CoreRole::MenuItem => Role::MenuItem,
                    CoreRole::Tree => Role::Tree,
                    CoreRole::TreeItem => Role::TreeItem,
                    CoreRole::Grid => Role::Grid,
                    CoreRole::Row => Role::Row,
                    CoreRole::RowGroup => Role::RowGroup,
                    CoreRole::Cell => Role::Cell,
                    CoreRole::ColumnHeader => Role::ColumnHeader,
                    CoreRole::Dialog => Role::Dialog,
                    CoreRole::TabList => Role::TabList,
                    CoreRole::Tab => Role::Tab,
                    CoreRole::TabPanel => Role::TabPanel,
                    CoreRole::Splitter => Role::Splitter,
                    CoreRole::Image => Role::Image,
                    CoreRole::SpinButton => Role::SpinButton,
                    CoreRole::Status => Role::Status,
                    CoreRole::Alert => Role::Alert,
                    other => {
                        debug_assert!(false, "no AccessKit role for {other:?}");
                        Role::GenericContainer
                    }
                }
            };
            let mut node = Node::new(role);
            let bounds = snapshot.bounds;
            node.set_bounds(Rect {
                x0: f64::from(bounds.x) * scale,
                y0: f64::from(bounds.y) * scale,
                x1: f64::from(bounds.x + bounds.width) * scale,
                y1: f64::from(bounds.y + bounds.height) * scale,
            });
            // Popups escape their owner's bounds and intermediate layout groups.
            // Only viewport/scroll containers clip the platform subtree.
            if snapshot.id == root || snapshot.scroll.is_some() || !runs.is_empty() {
                node.set_clips_children();
            }
            node.set_children(
                snapshot
                    .children
                    .iter()
                    .filter(|id| !popups.contains(id))
                    .chain(popups.iter().filter(|_| snapshot.id == root))
                    .map(|id| NodeId(id.0))
                    .chain(runs.iter().map(|(id, _)| *id))
                    .collect::<Vec<_>>(),
            );
            if let Some(selection) = selection {
                node.set_text_selection(selection);
                if !snapshot.semantics.disabled {
                    node.add_action(Action::SetTextSelection);
                }
            }
            if snapshot.id == root {
                node.set_label(title);
            } else if role == Role::Label {
                node.set_value(snapshot.semantics.label);
            } else if !snapshot.semantics.label.is_empty() {
                node.set_label(snapshot.semantics.label);
            }
            if let Some(live) = snapshot.live {
                node.set_live(match live {
                    glassmere_core::Live::Polite => accesskit::Live::Polite,
                    glassmere_core::Live::Assertive => accesskit::Live::Assertive,
                });
            }
            if snapshot.semantics.disabled {
                node.set_disabled();
            }
            if snapshot.modal {
                node.set_modal();
            }
            if let Some(description) = &snapshot.description {
                node.set_description(description.clone());
            }
            // `Axis` is the direction panes are laid out in; the separator
            // between side-by-side panes is a vertical bar.
            if let Some(axis) = snapshot.orientation {
                node.set_orientation(match axis {
                    glassmere_core::Axis::Horizontal => accesskit::Orientation::Vertical,
                    glassmere_core::Axis::Vertical => accesskit::Orientation::Horizontal,
                });
            }
            if let Some(info) = snapshot.collection {
                if matches!(role, Role::ListBox | Role::ListBoxOption) {
                    node.set_size_of_set(info.total);
                    if info.item.is_some() {
                        node.set_position_in_set(info.index + 1);
                    }
                }
                if role == Role::TreeItem {
                    node.set_level(info.level);
                }
                if let Some(columns) = info.columns {
                    node.set_column_count(columns);
                    node.set_row_count(info.total);
                }
                if let Some(column) = info.column {
                    node.set_column_index(column);
                    if role == Role::Cell {
                        node.set_row_index(info.index);
                    }
                }
                if role == Role::Row {
                    node.set_row_index(info.index);
                }
                if let Some(direction) = info.sort {
                    node.set_sort_direction(match direction {
                        glassmere_core::SortDirection::Ascending => {
                            accesskit::SortDirection::Ascending
                        }
                        glassmere_core::SortDirection::Descending => {
                            accesskit::SortDirection::Descending
                        }
                    });
                }
            }
            if let Some(value) = &snapshot.value {
                node.set_value(value.as_str());
            }
            if let Some(drag) = snapshot.drag {
                let mut actions = Vec::new();
                if drag.source {
                    actions.push(accesskit::CustomAction {
                        id: 1,
                        description: "Pick up".into(),
                    });
                }
                if drag.can_drop {
                    actions.push(accesskit::CustomAction {
                        id: 2,
                        description: "Drop here".into(),
                    });
                }
                if !actions.is_empty() {
                    node.set_custom_actions(actions);
                    node.add_action(Action::CustomAction);
                }
            }
            if let Some(checked) = snapshot.checked {
                node.set_toggled(if checked {
                    accesskit::Toggled::True
                } else {
                    accesskit::Toggled::False
                });
            }
            if let Some(selected) = snapshot.selected {
                if role == Role::RadioButton {
                    node.set_toggled(if selected {
                        accesskit::Toggled::True
                    } else {
                        accesskit::Toggled::False
                    });
                } else {
                    node.set_selected(selected);
                }
            }
            if let Some(descendant) = snapshot.active_descendant {
                node.set_active_descendant(NodeId(descendant.0));
            }
            if snapshot.expanded == Some(true) {
                node.set_controls(
                    snapshot
                        .children
                        .iter()
                        .map(|id| NodeId(id.0))
                        .collect::<Vec<_>>(),
                );
            }
            if let Some(numeric) = snapshot.numeric {
                node.set_numeric_value(numeric.value);
                node.set_min_numeric_value(numeric.min);
                node.set_max_numeric_value(numeric.max);
                node.set_numeric_value_step(numeric.step);
                node.set_numeric_value_jump(numeric.step * 10.0);
            }
            if let Some(expanded) = snapshot.expanded {
                node.set_expanded(expanded);
                if matches!(
                    snapshot.semantics.role,
                    CoreRole::ComboBox | CoreRole::MenuButton
                ) {
                    node.set_has_popup(if role == Role::ComboBox {
                        accesskit::HasPopup::Listbox
                    } else {
                        accesskit::HasPopup::Menu
                    });
                }
                if !snapshot.semantics.disabled {
                    node.add_action(if expanded {
                        Action::Collapse
                    } else {
                        Action::Expand
                    });
                }
            }
            if snapshot.semantics.focusable
                || (!snapshot.semantics.disabled
                    && snapshot.collection.is_some_and(|info| info.item.is_some()))
            {
                node.add_action(Action::Focus);
            }
            if !snapshot.semantics.disabled {
                if matches!(
                    role,
                    Role::Button
                        | Role::CheckBox
                        | Role::Switch
                        | Role::RadioButton
                        | Role::ComboBox
                        | Role::ListBoxOption
                        | Role::MenuItem
                        | Role::TreeItem
                        | Role::Row
                        | Role::ColumnHeader
                        | Role::Tab
                ) || (role == Role::Cell && snapshot.selected.is_some())
                {
                    node.add_action(Action::Click);
                }
                if matches!(
                    role,
                    Role::TextInput
                        | Role::PasswordInput
                        | Role::Slider
                        | Role::Splitter
                        | Role::SpinButton
                ) {
                    node.add_action(Action::SetValue);
                }
                if matches!(role, Role::Slider | Role::SpinButton) {
                    node.add_action(Action::Increment);
                    node.add_action(Action::Decrement);
                }
            }
            if snapshot.id != root {
                node.add_action(Action::ScrollIntoView);
            }
            if let Some(scroll) = snapshot.scroll {
                node.set_scroll_y(f64::from(scroll.offset) * scale);
                node.set_scroll_y_min(0.0);
                node.set_scroll_y_max(f64::from(scroll.maximum) * scale);
                if scroll.maximum_x > 0.0 {
                    node.set_scroll_x(f64::from(scroll.offset_x) * scale);
                    node.set_scroll_x_min(0.0);
                    node.set_scroll_x_max(f64::from(scroll.maximum_x) * scale);
                }
                node.add_action(Action::ScrollUp);
                node.add_action(Action::ScrollDown);
                if scroll.maximum_x > 0.0 {
                    node.add_action(Action::ScrollLeft);
                    node.add_action(Action::ScrollRight);
                }
                node.add_action(Action::SetScrollOffset);
            }
            std::iter::once((NodeId(snapshot.id.0), node)).chain(runs)
        })
        .collect();
    TreeUpdate {
        nodes,
        tree: Some(TreeInfo::new(NodeId(root.0))),
        tree_id: TreeId::ROOT,
        focus: NodeId(focus.0),
    }
}

pub(crate) fn action(context: &mut Context, request: ActionRequest, scale: f64) -> bool {
    if request.target_tree != TreeId::ROOT {
        return false;
    }
    let target = CoreNodeId(request.target_node.0);
    let action = match request.action {
        Action::Focus => CoreAction::Focus,
        Action::Click => CoreAction::Activate,
        Action::SetValue => match request.data {
            Some(ActionData::Value(value)) => CoreAction::SetText(value.to_string()),
            Some(ActionData::NumericValue(value)) => CoreAction::SetNumber(value),
            _ => return false,
        },
        Action::SetTextSelection => {
            let Some(ActionData::SetTextSelection(selection)) = request.data else {
                return false;
            };
            let Some(text) = context.editor_text(target) else {
                return false;
            };
            let runs = runs(target, &text);
            let (Some(anchor), Some(focus)) = (
                editor_point(&text, &runs, selection.anchor),
                editor_point(&text, &runs, selection.focus),
            ) else {
                return false;
            };
            CoreAction::SetSelection { anchor, focus }
        }
        Action::Increment => CoreAction::Increment,
        Action::Decrement => CoreAction::Decrement,
        Action::Expand => CoreAction::Expand,
        Action::Collapse => CoreAction::Collapse,
        Action::CustomAction => match request.data {
            Some(ActionData::CustomAction(1)) => CoreAction::StartDrag,
            Some(ActionData::CustomAction(2)) => CoreAction::Drop,
            _ => return false,
        },
        Action::ScrollIntoView => CoreAction::ScrollIntoView,
        Action::ScrollDown | Action::ScrollUp => {
            let Some(node) = context.node(target) else {
                return false;
            };
            let amount = match request.data {
                Some(ActionData::ScrollUnit(ScrollUnit::Item)) => 40.0,
                _ => node.bounds.height * 0.9,
            };
            CoreAction::ScrollBy(if request.action == Action::ScrollUp {
                -amount
            } else {
                amount
            })
        }
        Action::ScrollLeft | Action::ScrollRight => {
            let Some(node) = context.node(target) else {
                return false;
            };
            let amount = match request.data {
                Some(ActionData::ScrollUnit(ScrollUnit::Item)) => 40.0,
                _ => node.bounds.width * 0.9,
            };
            CoreAction::ScrollByX(if request.action == Action::ScrollLeft {
                -amount
            } else {
                amount
            })
        }
        Action::SetScrollOffset => match request.data {
            Some(ActionData::SetScrollOffset(point)) => {
                // One request carries both axes; apply the horizontal one first.
                context.action(target, CoreAction::ScrollToX((point.x / scale) as f32));
                CoreAction::ScrollTo((point.y / scale) as f32)
            }
            _ => return false,
        },
        _ => return false,
    };
    context.action(target, action)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere_core::{
        Block, BlockKind, Button, CodeEditorOptions, Date, EditorPoint, ItemId, Label, Length,
        Link, ListModel, ListState, Mark, MonospaceMeasurer, RichDocument, RichEditorOptions,
        RichOp, RichPosition, Style, TextDocument, TextEdit, TextInput, TreeItem, TreeModel,
        VirtualListOptions,
    };
    use glassmere_scene::Size;
    use std::{cell::RefCell, rc::Rc};

    fn node_in(update: &TreeUpdate, id: NodeId) -> &Node {
        &update.nodes.iter().find(|(key, _)| *key == id).unwrap().1
    }

    /// The text runs of an editor, in order.
    fn runs_in<'a>(update: &'a TreeUpdate, editor: &Node) -> Vec<(NodeId, &'a Node)> {
        editor
            .children()
            .iter()
            .map(|id| (*id, node_in(update, *id)))
            .filter(|(_, node)| node.role() == Role::TextRun)
            .collect()
    }

    fn field_view(ui: &mut glassmere_core::Ui<'_>, text: &str) {
        ui.keyed("field", |ui| ui.text_input("Field", text, |_| ()));
        ui.keyed("secret", |ui| {
            ui.text_input(TextInput::new("Secret").password(), "hunter2", |_| ())
        });
    }

    fn run_fields(context: &mut Context, text: &str) {
        context.run(Size::new(600.0, 200.0), &mut MonospaceMeasurer, |ui| {
            field_view(ui, text)
        });
    }

    #[test]
    fn a_text_input_carries_text_runs_with_caret_and_selection() {
        let mut context = Context::new();
        run_fields(&mut context, "héllo wörld");
        let field = context.find(&["field"]).unwrap();
        context.action(field, CoreAction::Focus);
        context.event(glassmere_core::Event::Text(TextEdit::Select {
            anchor: 1,
            cursor: 8,
        }));
        run_fields(&mut context, "héllo wörld");
        let update = tree(&context, "Fields", 2.0);
        let editor = node_in(&update, NodeId(field.0));
        assert_eq!(editor.role(), Role::TextInput);
        assert!(editor.supports_action(Action::SetTextSelection));
        let runs = runs_in(&update, editor);
        assert_eq!(runs.len(), 1);
        let (id, run) = runs[0];
        assert_eq!(run.value(), Some("héllo wörld"));
        // The bytes of each character: é and ö take two.
        assert_eq!(run.character_lengths(), [1, 2, 1, 1, 1, 1, 1, 2, 1, 1, 1]);
        assert_eq!(run.word_starts(), [0, 6]);
        assert_eq!(run.text_direction(), Some(TextDirection::LeftToRight));
        let positions = run.character_positions().unwrap();
        let widths = run.character_widths().unwrap();
        assert_eq!(positions[0], 0.0);
        for index in 1..positions.len() {
            assert!((positions[index] - positions[index - 1] - widths[index - 1]).abs() < 0.01);
        }
        // Bounds are in physical pixels, like the positions.
        let bounds = run.bounds().unwrap();
        let end = f64::from(positions[10] + widths[10]);
        assert!((bounds.x1 - bounds.x0 - end).abs() < 0.01);
        let selection = editor.text_selection().unwrap();
        assert_eq!(
            selection.anchor,
            TextPosition {
                node: id,
                character_index: 1
            }
        );
        assert_eq!(
            selection.focus,
            TextPosition {
                node: id,
                character_index: 7
            }
        );
    }

    #[test]
    fn the_platform_can_move_the_caret_of_a_text_input() {
        let mut context = Context::new();
        run_fields(&mut context, "héllo wörld");
        let field = context.find(&["field"]).unwrap();
        let update = tree(&context, "Fields", 1.0);
        let run = runs_in(&update, node_in(&update, NodeId(field.0)))[0].0;
        let at = |character_index| TextPosition {
            node: run,
            character_index,
        };
        let request = |anchor, focus| ActionRequest {
            action: Action::SetTextSelection,
            target_tree: TreeId::ROOT,
            target_node: NodeId(field.0),
            data: Some(ActionData::SetTextSelection(TextSelection {
                anchor,
                focus,
            })),
        };
        assert!(action(&mut context, request(at(3), at(8)), 1.0));
        run_fields(&mut context, "héllo wörld");
        // Character 3 starts at byte 4, character 8 at byte 10.
        let selection = context.node(field).unwrap().text_selection.unwrap();
        assert_eq!((selection.anchor, selection.cursor), (4, 10));
        assert_eq!(tree(&context, "Fields", 1.0).focus, NodeId(field.0));
        // A position in some other node's text is not ours to move to.
        let stranger = TextPosition {
            node: NodeId(run.0 + (1 << 24)),
            character_index: 0,
        };
        assert!(!action(&mut context, request(stranger, stranger), 1.0));
    }

    #[test]
    fn a_long_line_is_cut_into_linked_runs_the_platform_can_index() {
        let mut context = Context::new();
        let text = "a".repeat(300);
        run_fields(&mut context, &text);
        let field = context.find(&["field"]).unwrap();
        let update = tree(&context, "Fields", 1.0);
        let editor = node_in(&update, NodeId(field.0));
        let runs = runs_in(&update, editor);
        let lengths: Vec<_> = runs
            .iter()
            .map(|(_, run)| run.character_lengths().len())
            .collect();
        assert_eq!(lengths, [255, 45]);
        assert_eq!(runs[0].1.next_on_line(), Some(runs[1].0));
        assert_eq!(runs[1].1.previous_on_line(), Some(runs[0].0));
        assert_eq!(runs[0].1.previous_on_line(), None);
        assert_eq!(runs[1].1.value().map(str::len), Some(45));
        // One word, which starts in the first run only.
        assert_eq!(runs[0].1.word_starts(), [0]);
        assert!(runs[1].1.word_starts().is_empty());
        // The caret is at the end, in the second run.
        let selection = editor.text_selection().unwrap();
        assert_eq!(selection.focus.node, runs[1].0);
        assert_eq!(selection.focus.character_index, 45);
        // The second run starts where the first ends.
        let (first, second) = (runs[0].1.bounds().unwrap(), runs[1].1.bounds().unwrap());
        assert!((first.x1 - second.x0).abs() < 0.01);
        // Character 10 of the second run is character 265 of the line.
        let at = TextPosition {
            node: runs[1].0,
            character_index: 10,
        };
        let request = ActionRequest {
            action: Action::SetTextSelection,
            target_tree: TreeId::ROOT,
            target_node: NodeId(field.0),
            data: Some(ActionData::SetTextSelection(TextSelection {
                anchor: at,
                focus: at,
            })),
        };
        assert!(action(&mut context, request, 1.0));
        run_fields(&mut context, &text);
        let selection = context.node(field).unwrap().text_selection.unwrap();
        assert_eq!((selection.anchor, selection.cursor), (265, 265));
    }

    #[test]
    fn right_to_left_text_is_positioned_from_the_right_edge() {
        let mut context = Context::new();
        // Alef, bet, gimel, a space and Latin letters, which read left to right.
        run_fields(&mut context, "\u{5d0}\u{5d1}\u{5d2} abc");
        let field = context.find(&["field"]).unwrap();
        let update = tree(&context, "Fields", 1.0);
        let runs = runs_in(&update, node_in(&update, NodeId(field.0)));
        assert_eq!(runs.len(), 1);
        let run = runs[0].1;
        assert_eq!(run.text_direction(), Some(TextDirection::RightToLeft));
        assert_eq!(run.character_lengths(), [2, 2, 2, 1, 1, 1, 1]);
        let positions = run.character_positions().unwrap();
        let widths = run.character_widths().unwrap();
        let advance = widths[0];
        for (index, position) in positions[..4].iter().enumerate() {
            assert!(
                (position - advance * index as f32).abs() < 0.01,
                "{positions:?}"
            );
        }
        // The Latin run is reversed as a whole, so its first letter is the
        // furthest from the right edge.
        assert!(positions[4] > positions[5] && positions[5] > positions[6]);
        assert!((positions[4] - advance * 6.0).abs() < 0.01, "{positions:?}");
    }

    #[test]
    fn a_password_exposes_no_text_runs_or_selection() {
        let mut context = Context::new();
        run_fields(&mut context, "name");
        let secret = context.find(&["secret"]).unwrap();
        let update = tree(&context, "Fields", 1.0);
        let editor = node_in(&update, NodeId(secret.0));
        assert_eq!(editor.role(), Role::PasswordInput);
        assert!(runs_in(&update, editor).is_empty());
        assert!(editor.text_selection().is_none());
        assert!(!editor.supports_action(Action::SetTextSelection));
        assert!(!editor.value().unwrap_or_default().contains('h'));
        // Only the other field has text runs.
        let field = context.find(&["field"]).unwrap();
        let runs = update
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == Role::TextRun)
            .count();
        assert_eq!(
            runs,
            runs_in(&update, node_in(&update, NodeId(field.0))).len()
        );
    }

    #[test]
    fn a_text_area_is_multiline_with_a_run_per_line_and_the_primary_selection() {
        let mut document = TextDocument::from_text("h\u{e9}llo\nw\u{f6}rld\n\u{5d0}\u{5d1} end");
        // From the é on the first line to the r of the second.
        document.set_selection(1, 8);
        let mut context = Context::new();
        let view = |ui: &mut glassmere_core::Ui<'_>| {
            ui.keyed("notes", |ui| {
                ui.text_area(
                    &document,
                    CodeEditorOptions {
                        label: "Notes".into(),
                        style: Style::default()
                            .width(Length::Px(400.0))
                            .height(Length::Px(200.0)),
                        ..CodeEditorOptions::default()
                    },
                    |_| (),
                )
            });
        };
        context.run(Size::new(600.0, 400.0), &mut MonospaceMeasurer, view);
        let notes = context.find(&["notes"]).unwrap();
        let update = tree(&context, "Notes", 1.0);
        let editor = node_in(&update, NodeId(notes.0));
        assert_eq!(editor.role(), Role::MultilineTextInput);
        assert!(editor.supports_action(Action::SetTextSelection));
        let runs = runs_in(&update, editor);
        let values: Vec<_> = runs.iter().map(|(_, run)| run.value().unwrap()).collect();
        assert_eq!(
            values,
            ["h\u{e9}llo\n", "w\u{f6}rld\n", "\u{5d0}\u{5d1} end"]
        );
        // A line break is a character, and so is counted.
        assert_eq!(runs[0].1.character_lengths(), [1, 2, 1, 1, 1, 1]);
        assert_eq!(runs[2].1.character_lengths(), [2, 2, 1, 1, 1, 1]);
        assert_eq!(runs[2].1.text_direction(), Some(TextDirection::RightToLeft));
        // Lines are stacked.
        let tops: Vec<_> = runs
            .iter()
            .map(|(_, run)| run.bounds().unwrap().y0)
            .collect();
        assert!(tops[0] < tops[1] && tops[1] < tops[2], "{tops:?}");
        let selection = editor.text_selection().unwrap();
        assert_eq!(
            selection.anchor,
            TextPosition {
                node: runs[0].0,
                character_index: 1
            }
        );
        assert_eq!(
            selection.focus,
            TextPosition {
                node: runs[1].0,
                character_index: 2
            }
        );
    }

    /// A text area of about ten lines, whose operations go to `document`.
    fn run_long_area(context: &mut Context, document: &Rc<RefCell<TextDocument>>) {
        // The second run knows how much of the text the area shows.
        for _ in 0..2 {
            let target = Rc::clone(document);
            let document = document.borrow();
            context.run(
                Size::new(600.0, 400.0),
                &mut MonospaceMeasurer,
                |ui: &mut glassmere_core::Ui<'_>| {
                    ui.keyed("notes", |ui| {
                        ui.text_area(
                            &document,
                            CodeEditorOptions {
                                label: "Notes".into(),
                                style: Style::default()
                                    .width(Length::Px(400.0))
                                    .height(Length::Px(200.0)),
                                ..CodeEditorOptions::default()
                            },
                            move |op| target.borrow_mut().apply(op),
                        )
                    });
                },
            );
        }
    }

    #[test]
    fn a_run_keeps_its_id_while_the_window_of_a_long_text_area_scrolls() {
        let text: Vec<_> = (0..1000).map(|n| format!("line {n}")).collect();
        let document = Rc::new(RefCell::new(TextDocument::from_text(&text.join("\n"))));
        let mut context = Context::new();
        run_long_area(&mut context, &document);
        let notes = context.find(&["notes"]).unwrap();
        let id_of = |context: &Context, value: &str| {
            let update = tree(context, "Notes", 1.0);
            let editor = node_in(&update, NodeId(notes.0));
            runs_in(&update, editor)
                .into_iter()
                .find(|(_, run)| run.value() == Some(value))
                .map(|(id, _)| id)
        };
        let before = id_of(&context, "line 20\n").unwrap();
        assert!(id_of(&context, "line 0\n").is_some());

        context.event(glassmere_core::Event::PointerMoved(
            glassmere_scene::Point { x: 100.0, y: 100.0 },
        ));
        context.event(glassmere_core::Event::Scroll {
            delta_x: 0.0,
            delta_y: 14.0 * 1.4 * 10.0,
        });
        run_long_area(&mut context, &document);
        // Lines went out of the window, so the list of runs starts later, but
        // the line has the id it had.
        assert!(id_of(&context, "line 0\n").is_none());
        assert_eq!(id_of(&context, "line 20\n"), Some(before));
        // Lines with other numbers have other ids.
        assert_ne!(id_of(&context, "line 21\n"), Some(before));
    }

    /// A rich editor as wide as the window, whose operations go to
    /// `document`, declared twice so that what the first declaration made is
    /// shaped.
    fn run_notes(context: &mut Context, document: &Rc<RefCell<RichDocument>>, size: Size) {
        for _ in 0..2 {
            let target = Rc::clone(document);
            let document = document.borrow();
            context.run(
                size,
                &mut MonospaceMeasurer,
                |ui: &mut glassmere_core::Ui<'_>| {
                    ui.keyed("notes", |ui| {
                        ui.rich_editor(
                            &document,
                            RichEditorOptions {
                                label: "Doc".into(),
                                style: Style::default()
                                    .width(Length::Percent(1.0))
                                    .height(Length::Px(300.0))
                                    .padding(12.0),
                                toolbar: false,
                                ..RichEditorOptions::default()
                            },
                            move |op| target.borrow_mut().apply(op),
                        );
                    });
                },
            );
        }
    }

    /// The change of the notes numbered `step`, which is the same in every
    /// window. The window is narrow from step 3 on.
    fn change_notes(context: &mut Context, document: &Rc<RefCell<RichDocument>>, step: usize) {
        let at = |block, offset| RichPosition { block, offset };
        match step {
            0 => {
                let mut document = document.borrow_mut();
                document.set_cursor(at(100, 3), false);
                document.apply(RichOp::Insert("x".into()));
            }
            1 => {
                let mut document = document.borrow_mut();
                document.set_cursor(at(50, 2), false);
                document.apply(RichOp::Newline);
            }
            2 => {
                context.event(glassmere_core::Event::PointerMoved(
                    glassmere_scene::Point { x: 100.0, y: 100.0 },
                ));
                context.event(glassmere_core::Event::Scroll {
                    delta_x: 0.0,
                    delta_y: 140.0,
                });
            }
            3 => {}
            4 => {
                let mut document = document.borrow_mut();
                document.set_cursor(at(200, 0), false);
                document.set_cursor(at(200, 5), true);
                document.apply(RichOp::Toggle(Mark::Bold));
            }
            _ => unreachable!(),
        }
        let size = if step >= 3 { 100.0 } else { 600.0 };
        run_notes(context, document, Size::new(size, 400.0));
    }

    fn notes_document() -> Rc<RefCell<RichDocument>> {
        let blocks = (0..300)
            .map(|n| Block::new(BlockKind::Paragraph, &format!("block {n}")))
            .collect();
        Rc::new(RefCell::new(RichDocument::from_blocks(blocks)))
    }

    #[test]
    fn a_rich_editor_publishes_a_run_per_line_of_every_block_and_the_same_tree_after_changes() {
        let document = notes_document();
        let mut context = Context::new();
        run_notes(&mut context, &document, Size::new(600.0, 400.0));
        let editor = context
            .snapshots()
            .iter()
            .find(|node| {
                node.semantics.role == CoreRole::MultilineTextInput && node.semantics.label == "Doc"
            })
            .map(|node| node.id)
            .unwrap();
        let update = tree(&context, "Doc", 1.0);
        let node = node_in(&update, NodeId(editor.0));
        assert_eq!(node.role(), Role::MultilineTextInput);
        // A run for every block, in order, whatever is in view.
        let runs = runs_in(&update, node);
        assert_eq!(runs.len(), 300);
        for (block, (id, run)) in runs.iter().enumerate() {
            assert_eq!(*id, run_id(editor, block, 0, 0));
            let end = if block == 299 { "" } else { "\n" };
            assert_eq!(run.value(), Some(format!("block {block}{end}").as_str()));
        }

        // What is published after a change is what a window that was not
        // read in between publishes.
        let mut before = tree(&context, "Doc", 2.0);
        for step in 0..5 {
            change_notes(&mut context, &document, step);
            let published = tree(&context, "Doc", 2.0);
            assert!(published != before, "change {step} changed nothing");
            let replayed_document = notes_document();
            let mut replayed = Context::new();
            run_notes(&mut replayed, &replayed_document, Size::new(600.0, 400.0));
            for earlier in 0..=step {
                change_notes(&mut replayed, &replayed_document, earlier);
            }
            assert!(
                published == tree(&replayed, "Doc", 2.0),
                "the tree differs after change {step}"
            );
            before = published;
        }

        // The scale is applied when the tree is made, not kept with the text.
        let doubled = tree(&context, "Doc", 2.0);
        let single = tree(&context, "Doc", 1.0);
        assert!(doubled != single);
        assert!(doubled == tree(&context, "Doc", 2.0));
    }

    #[test]
    fn the_place_after_a_paragraph_break_is_the_start_of_the_next_paragraph() {
        let document = Rc::new(RefCell::new(TextDocument::from_text("ab\ncd")));
        let mut context = Context::new();
        run_long_area(&mut context, &document);
        let notes = context.find(&["notes"]).unwrap();
        let text = context.editor_text(notes).unwrap();
        let runs = runs(notes, &text);
        let at = |run: usize, character_index| TextPosition {
            node: runs[run].id,
            character_index,
        };
        let point = |paragraph, byte| EditorPoint { paragraph, byte };
        // "ab" and its break are three characters.
        assert_eq!(editor_point(&text, &runs, at(0, 2)), Some(point(0, 2)));
        assert_eq!(editor_point(&text, &runs, at(0, 3)), Some(point(1, 0)));
        // The last line has no break after it.
        assert_eq!(editor_point(&text, &runs, at(1, 2)), Some(point(1, 2)));
        // A run of another editor is not one of this.
        let other = TextPosition {
            node: NodeId(RUN_ID | 1),
            character_index: 0,
        };
        assert_eq!(editor_point(&text, &runs, other), None);
    }

    #[test]
    fn a_position_past_a_single_line_field_stays_inside_it() {
        let mut context = Context::new();
        run_fields(&mut context, "héllo");
        let field = context.find(&["field"]).unwrap();
        let text = context.editor_text(field).unwrap();
        let runs = runs(field, &text);
        let past = TextPosition {
            node: runs[0].id,
            character_index: 40,
        };
        let request = ActionRequest {
            action: Action::SetTextSelection,
            target_tree: TreeId::ROOT,
            target_node: NodeId(field.0),
            data: Some(ActionData::SetTextSelection(TextSelection {
                anchor: past,
                focus: past,
            })),
        };
        assert!(action(&mut context, request, 1.0));
        run_fields(&mut context, "héllo");
        let selection = context.node(field).unwrap().text_selection.unwrap();
        assert_eq!((selection.anchor, selection.cursor), (6, 6));
    }
    #[test]
    fn expanded_state_reaches_combo_boxes_and_tree_rows_with_children() {
        let item = |id, parent: Option<u64>| TreeItem {
            id: ItemId(id),
            parent: parent.map(ItemId),
            label: format!("Node {id}"),
        };
        let mut model =
            TreeModel::new(vec![item(1, None), item(2, Some(1)), item(3, None)]).unwrap();
        let state = ListState::default();
        let mut context = Context::new();
        let declare = |context: &mut Context, model: &TreeModel| {
            context.run(Size::new(500.0, 500.0), &mut MonospaceMeasurer, |ui| {
                ui.keyed("combo", |ui| {
                    ui.combo_box("Theme", 0, &["Dark", "Light"], |_| ())
                });
                ui.keyed("tree", |ui| {
                    ui.tree_view(
                        model,
                        &state,
                        VirtualListOptions {
                            height: 200.0,
                            row_height: 30.0,
                            ..Default::default()
                        },
                        |_| (),
                    )
                });
            });
        };
        declare(&mut context, &model);
        let combo = context.find(&["combo"]).unwrap();
        let parent = context.find(&["tree", "item-1"]).unwrap();
        let leaf = context.find(&["tree", "item-3"]).unwrap();
        let update = tree(&context, "Tree", 1.0);
        let expanded = |id: CoreNodeId| node_in(&update, NodeId(id.0)).is_expanded();
        assert_eq!(expanded(combo), Some(false));
        assert_eq!(expanded(parent), Some(false));
        assert!(node_in(&update, NodeId(parent.0)).supports_action(Action::Expand));
        assert_eq!(expanded(leaf), None);

        context.action(combo, CoreAction::Expand);
        model.set_expanded(ItemId(1), true);
        declare(&mut context, &model);
        declare(&mut context, &model);
        let update = tree(&context, "Tree", 1.0);
        let expanded = |id: CoreNodeId| node_in(&update, NodeId(id.0)).is_expanded();
        assert_eq!(expanded(combo), Some(true));
        assert!(node_in(&update, NodeId(combo.0)).supports_action(Action::Collapse));
        assert_eq!(expanded(parent), Some(true));
        assert_eq!(expanded(leaf), None);
    }

    #[test]
    fn a_menu_button_is_named_without_its_arrow() {
        let mut context = Context::new();
        context.run(Size::new(600.0, 800.0), &mut MonospaceMeasurer, |ui| {
            ui.keyed("menu", |ui| {
                ui.menu("Actions", &[glassmere_core::MenuItem::new("Copy")], |_| ())
            });
        });
        let update = tree(&context, "Menu", 1.0);
        let id = NodeId(context.find(&["menu"]).unwrap().0);
        let node = &update.nodes.iter().find(|(key, _)| *key == id).unwrap().1;
        assert_eq!(node.label(), Some("Actions"));
    }

    #[test]
    fn a_custom_widget_exposes_its_toggled_selected_and_expanded_state() {
        use glassmere_core::{CustomWidget, Role as CoreRole, Semantics, Style};
        let mut context = Context::new();
        let widget = |role, checked, selected, expanded| CustomWidget {
            size: Size::new(40.0, 20.0),
            semantics: Semantics {
                role,
                label: "pill".into(),
                focusable: true,
                checked,
                selected,
                expanded,
                ..Semantics::default()
            },
            ..CustomWidget::default()
        };
        let view = |ui: &mut glassmere_core::Ui<'_>| {
            ui.keyed("box", |ui| {
                ui.custom(
                    Style::default(),
                    widget(CoreRole::Checkbox, Some(true), None, None),
                    (),
                )
            });
            ui.keyed("tab", |ui| {
                ui.custom(
                    Style::default(),
                    widget(CoreRole::Tab, None, Some(true), None),
                    (),
                )
            });
            ui.keyed("menu", |ui| {
                ui.custom(
                    Style::default(),
                    widget(CoreRole::MenuButton, None, None, Some(true)),
                    (),
                )
            });
        };
        context.run(Size::new(300.0, 200.0), &mut MonospaceMeasurer, view);
        let update = tree(&context, "Custom", 1.0);
        let node = |key: &str| {
            let id = context.find(&[key]).unwrap();
            &update
                .nodes
                .iter()
                .find(|(node, _)| node.0 == id.0)
                .unwrap()
                .1
        };
        assert_eq!(node("box").toggled(), Some(accesskit::Toggled::True));
        assert_eq!(node("tab").is_selected(), Some(true));
        assert_eq!(node("menu").is_expanded(), Some(true));
    }

    #[test]
    fn controls_expose_values_actions_and_unclipped_popup_focus() {
        let mut context = Context::new();
        // The values are what the view shows; nothing in this test sends a message.
        let view = |ui: &mut glassmere_core::Ui<'_>| {
            ui.keyed("input", |ui| ui.text_input("Name", "Name", |_| ()));
            ui.keyed("check", |ui| ui.checkbox("Check", false, |_| ()));
            ui.keyed("radio", |ui| ui.radio("Radio", 0, 0, |_| ()));
            ui.keyed("slider", |ui| {
                ui.slider("Volume", 50.0, 0.0..=100.0, 5.0, |_| ())
            });
            ui.keyed("combo", |ui| {
                ui.combo_box("Theme", 0, &["Dark", "Light"], |_| ())
            });
            ui.enabled(false, |ui| {
                ui.keyed("disabled", |ui| ui.text_input("Disabled", "", |_| ()));
            });
        };
        context.run(Size::new(600.0, 800.0), &mut MonospaceMeasurer, view);
        let get = |context: &Context, key: &str| context.find(&[key]).unwrap();
        let update = tree(&context, "Controls", 1.0);
        let node = |key| {
            &update
                .nodes
                .iter()
                .find(|(id, _)| id.0 == get(&context, key).0)
                .unwrap()
                .1
        };
        assert_eq!(node("input").role(), Role::TextInput);
        assert_eq!(node("input").value(), Some("Name"));
        assert!(node("input").supports_action(Action::SetValue));
        assert!(!node("disabled").supports_action(Action::SetValue));
        assert_eq!(node("check").role(), Role::CheckBox);
        assert_eq!(node("check").toggled(), Some(accesskit::Toggled::False));
        assert_eq!(node("radio").toggled(), Some(accesskit::Toggled::True));
        assert_eq!(node("slider").numeric_value(), Some(50.0));
        assert_eq!(node("slider").numeric_value_step(), Some(5.0));
        let owner = get(&context, "combo");
        assert!(action(
            &mut context,
            ActionRequest {
                action: Action::Expand,
                target_tree: TreeId::ROOT,
                target_node: NodeId(owner.0),
                data: None
            },
            1.0
        ));
        context.run(Size::new(600.0, 800.0), &mut MonospaceMeasurer, view);
        let panel = context.find(&["combo", "$popup"]).unwrap();
        let choice = context.find(&["combo", "$popup", "0"]).unwrap();
        let update = tree(&context, "Controls", 1.0);
        let node = |id| &update.nodes.iter().find(|(key, _)| key.0 == id).unwrap().1;
        assert!(node(context.root().0).children().contains(&NodeId(panel.0)));
        assert!(!node(owner.0).children().contains(&NodeId(panel.0)));
        assert_eq!(node(owner.0).active_descendant(), Some(NodeId(choice.0)));
        assert_eq!(update.focus, NodeId(choice.0));
        assert_eq!(node(choice.0).role(), Role::ListBoxOption);
        assert_eq!(node(choice.0).is_selected(), Some(true));
    }

    #[test]
    fn progress_bars_and_spinners_are_statuses_with_a_value_only_when_it_is_known() {
        let mut context = Context::new();
        context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
            ui.keyed("known", |ui| ui.progress("Upload", Some(0.4)));
            ui.keyed("unknown", |ui| ui.progress("Sync", None));
            ui.keyed("spinner", |ui| ui.spinner("Loading"));
        });
        let update = tree(&context, "Progress", 1.0);
        let node = |key: &str| node_in(&update, NodeId(context.find(&[key]).unwrap().0));
        assert_eq!(node("known").role(), Role::Status);
        assert_eq!(node("known").label(), Some("Upload"));
        assert_eq!(node("known").numeric_value(), Some(40.0));
        assert_eq!(node("known").max_numeric_value(), Some(100.0));
        assert_eq!(node("known").value(), Some("40%"));
        assert!(!node("known").supports_action(Action::SetValue));
        assert_eq!(node("unknown").role(), Role::Status);
        assert_eq!(node("unknown").numeric_value(), None);
        assert_eq!(node("spinner").role(), Role::Status);
        assert_eq!(node("spinner").label(), Some("Loading"));
        assert_eq!(node("spinner").numeric_value(), None);
        assert_eq!(node("spinner").value(), None);
    }

    #[test]
    fn a_switch_is_announced_as_a_switch_that_reports_whether_it_is_on_and_can_be_clicked() {
        let mut context = Context::new();
        context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
            ui.keyed("off", |ui| ui.switch("Wi-Fi", false, |_| ()));
            ui.keyed("on", |ui| ui.switch("Bluetooth", true, |_| ()));
            ui.enabled(false, |ui| {
                ui.keyed("locked", |ui| ui.switch("Locked", true, |_| ()));
            });
        });
        let update = tree(&context, "Switch", 1.0);
        let node = |key: &str| node_in(&update, NodeId(context.find(&[key]).unwrap().0));
        assert_eq!(node("off").role(), Role::Switch);
        assert_eq!(node("on").role(), Role::Switch);
        assert_eq!(node("off").label(), Some("Wi-Fi"));
        assert_eq!(node("off").toggled(), Some(accesskit::Toggled::False));
        assert_eq!(node("on").toggled(), Some(accesskit::Toggled::True));
        assert!(node("off").supports_action(Action::Click));
        assert!(node("off").supports_action(Action::Focus));
        assert!(node("locked").is_disabled());
        assert!(!node("locked").supports_action(Action::Click));
    }

    #[test]
    fn a_collapsible_header_reports_and_takes_expand_and_collapse() {
        use std::cell::Cell;
        let open = Cell::new(false);
        let mut context = Context::new();
        let declare = |context: &mut Context| {
            context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
                ui.keyed("section", |ui| {
                    ui.collapsible("Advanced", open.get(), |_| (), |ui| ui.label("Inside"));
                });
            });
        };
        declare(&mut context);
        let header = context.find(&["section", "$header"]).unwrap();
        let request = |action| ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node: NodeId(header.0),
            data: None,
        };
        let update = tree(&context, "Section", 1.0);
        let node = node_in(&update, NodeId(header.0));
        assert_eq!(node.role(), Role::Button);
        assert_eq!(node.label(), Some("Advanced"));
        assert_eq!(node.is_expanded(), Some(false));
        assert!(node.supports_action(Action::Expand));
        assert!(!node.supports_action(Action::Collapse));
        assert!(node.supports_action(Action::Click));

        // The application is what opens it; the request only asks.
        assert!(action(&mut context, request(Action::Expand), 1.0));
        open.set(true);
        declare(&mut context);
        let update = tree(&context, "Section", 1.0);
        let node = node_in(&update, NodeId(header.0));
        assert_eq!(node.is_expanded(), Some(true));
        assert!(node.supports_action(Action::Collapse));
        assert!(action(&mut context, request(Action::Collapse), 1.0));
        assert!(!action(&mut context, request(Action::Expand), 1.0));
    }

    #[test]
    fn a_link_is_a_button_that_can_be_clicked_until_it_is_disabled() {
        let mut context = Context::new();
        context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
            ui.keyed("docs", |ui| ui.link("Documentation"));
            ui.keyed("locked", |ui| ui.link(Link::new("Locked").enabled(false)));
        });
        let update = tree(&context, "Links", 1.0);
        let docs = context.find(&["docs"]).unwrap();
        let node = node_in(&update, NodeId(docs.0));
        assert_eq!(node.role(), Role::Button);
        assert_eq!(node.label(), Some("Documentation"));
        assert!(node.supports_action(Action::Click));
        assert!(node.supports_action(Action::Focus));
        let locked = context.find(&["locked"]).unwrap();
        let node = node_in(&update, NodeId(locked.0));
        assert_eq!(node.role(), Role::Button);
        assert!(node.is_disabled());
        assert!(!node.supports_action(Action::Click));
    }

    #[test]
    fn a_range_slider_reports_two_sliders_that_each_report_their_own_value() {
        let mut context = Context::new();
        context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
            ui.keyed("price", |ui| {
                ui.range_slider("Price", 20.0..=80.0, 0.0..=100.0, 10.0, |_| ());
            });
        });
        let update = tree(&context, "Prices", 1.0);
        for (path, label, value, min, max) in [
            ("$minimum", "Price minimum", 20.0, 0.0, 80.0),
            ("$maximum", "Price maximum", 80.0, 20.0, 100.0),
        ] {
            let thumb = context.find(&["price", path]).unwrap();
            let node = node_in(&update, NodeId(thumb.0));
            assert_eq!(node.role(), Role::Slider);
            assert_eq!(node.label(), Some(label));
            assert_eq!(node.numeric_value(), Some(value));
            assert_eq!(node.min_numeric_value(), Some(min));
            assert_eq!(node.max_numeric_value(), Some(max));
            assert_eq!(node.numeric_value_step(), Some(10.0));
            assert!(node.supports_action(Action::Increment));
            assert!(node.supports_action(Action::Focus));
        }
    }

    #[test]
    fn a_selectable_label_is_read_as_text_and_can_take_focus() {
        let mut context = Context::new();
        context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
            ui.keyed("id", |ui| ui.label(Label::new("Order 4711").selectable()));
            ui.keyed("plain", |ui| ui.label("Order 4712"));
        });
        let update = tree(&context, "Labels", 1.0);
        let id = context.find(&["id"]).unwrap();
        let node = node_in(&update, NodeId(id.0));
        assert_eq!(node.role(), Role::Label);
        assert_eq!(node.value(), Some("Order 4711"));
        assert!(node.supports_action(Action::Focus));
        let plain = context.find(&["plain"]).unwrap();
        let node = node_in(&update, NodeId(plain.0));
        assert!(!node.supports_action(Action::Focus));
    }

    #[test]
    fn a_view_that_overflows_sideways_reports_and_takes_horizontal_scrolling() {
        let mut context = Context::new();
        context.run(Size::new(200.0, 200.0), &mut MonospaceMeasurer, |ui| {
            let sized = |width: f32, height: f32| Style {
                width: Length::Px(width),
                height: Length::Px(height),
                ..Style::default()
            };
            ui.keyed("strip", |ui| {
                ui.scroll(sized(100.0, 60.0), |ui| {
                    ui.keyed("wide", |ui| {
                        ui.button(Button::new("Wide").enabled(true).style(sized(400.0, 30.0)))
                    });
                })
            });
            ui.keyed("plain", |ui| {
                ui.scroll(sized(100.0, 60.0), |ui| {
                    ui.keyed("fits", |ui| ui.button("Fits"));
                })
            });
        });
        let strip = context.find(&["strip"]).unwrap();
        let plain = context.find(&["plain"]).unwrap();
        let update = tree(&context, "Test window", 2.0);
        let node = |id: CoreNodeId| {
            &update
                .nodes
                .iter()
                .find(|(key, _)| key.0 == id.0)
                .unwrap()
                .1
        };
        assert_eq!(node(strip).scroll_x_max(), Some(600.0));
        assert!(node(strip).supports_action(Action::ScrollRight));
        assert_eq!(node(plain).scroll_x_max(), None);
        assert!(!node(plain).supports_action(Action::ScrollRight));
        let request = |action, data| ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node: NodeId(strip.0),
            data,
        };
        let item = Some(ActionData::ScrollUnit(ScrollUnit::Item));
        assert!(action(
            &mut context,
            request(Action::ScrollRight, item.clone()),
            2.0
        ));
        assert_eq!(context.node(strip).unwrap().scroll.unwrap().offset_x, 40.0);
        assert!(action(&mut context, request(Action::ScrollLeft, item), 2.0));
        let point = ActionData::SetScrollOffset(accesskit::Point::new(100.0, 0.0));
        action(
            &mut context,
            request(Action::SetScrollOffset, Some(point)),
            2.0,
        );
        assert_eq!(context.node(strip).unwrap().scroll.unwrap().offset_x, 50.0);
    }

    #[test]
    fn maps_stable_ids_disabled_state_scaled_bounds_and_scroll_actions() {
        let mut context = Context::new();
        context.run(Size::new(200.0, 200.0), &mut MonospaceMeasurer, |ui| {
            ui.keyed("list", |ui| {
                ui.scroll(
                    Style {
                        height: Length::Px(60.0),
                        ..Style::default()
                    },
                    |ui| {
                        ui.keyed("disabled", |ui| {
                            ui.button(
                                Button::new("Disabled")
                                    .enabled(false)
                                    .style(Style::button()),
                            )
                        });
                        ui.keyed("active", |ui| ui.button("Active"));
                    },
                )
            });
        });
        let disabled = context.find(&["list", "disabled"]).unwrap();
        let active = context.find(&["list", "active"]).unwrap();
        let list = context.find(&["list"]).unwrap();
        let update = tree(&context, "Test window", 2.0);
        let node = |id: CoreNodeId| {
            &update
                .nodes
                .iter()
                .find(|(key, _)| key.0 == id.0)
                .unwrap()
                .1
        };
        assert_eq!(node(context.root()).role(), Role::Window);
        assert!(node(disabled).is_disabled());
        assert!(!node(disabled).supports_action(Action::Click));
        assert!(node(active).supports_action(Action::Click));
        assert_eq!(
            node(active).bounds().unwrap().y0,
            f64::from(context.node(active).unwrap().bounds.y) * 2.0
        );
        assert!(node(list).scroll_y_max().unwrap() > 0.0);
        assert!(action(
            &mut context,
            ActionRequest {
                action: Action::SetScrollOffset,
                target_tree: TreeId::ROOT,
                target_node: NodeId(list.0),
                data: Some(ActionData::SetScrollOffset(accesskit::Point::new(
                    0.0, 20.0
                ))),
            },
            2.0
        ));
        assert_eq!(context.node(list).unwrap().scroll.unwrap().offset, 10.0);
        assert!(action(
            &mut context,
            ActionRequest {
                action: Action::Focus,
                target_tree: TreeId::ROOT,
                target_node: NodeId(active.0),
                data: None,
            },
            2.0
        ));
        assert_eq!(tree(&context, "Test window", 2.0).focus, NodeId(active.0));
    }

    #[test]
    fn a_calendar_is_a_grid_of_named_cells_that_can_be_clicked() {
        let mut context = Context::new();
        let view = |ui: &mut glassmere_core::Ui<'_>| {
            ui.keyed("calendar", |ui| {
                ui.calendar("Departure", Date::new(2026, 9, 21), |_| ())
            });
        };
        context.run(Size::new(500.0, 500.0), &mut MonospaceMeasurer, view);
        let grid = context.find(&["calendar", "$grid"]).unwrap();
        let day = context.find(&["calendar", "$grid", "w1", "d2"]).unwrap();
        let weekday = context
            .find(&["calendar", "$grid", "$weekdays", "c2"])
            .unwrap();
        context.action(grid, CoreAction::Focus);
        context.run(Size::new(500.0, 500.0), &mut MonospaceMeasurer, view);
        let update = tree(&context, "Calendar", 1.0);
        let node = |id: CoreNodeId| node_in(&update, NodeId(id.0));
        assert_eq!(node(grid).role(), Role::Grid);
        assert_eq!(node(grid).label(), Some("Departure"));
        assert_eq!(
            (node(grid).row_count(), node(grid).column_count()),
            (Some(7), Some(7))
        );
        assert_eq!(node(weekday).role(), Role::ColumnHeader);
        assert_eq!(node(weekday).label(), Some("Wednesday"));
        assert_eq!(node(day).role(), Role::Cell);
        assert_eq!(node(day).label(), Some("2026-09-09"));
        assert_eq!(
            (node(day).row_index(), node(day).column_index()),
            (Some(2), Some(2))
        );
        assert_eq!(node(day).is_selected(), Some(false));
        assert!(node(day).supports_action(Action::Click));
        // The selected day, 21 September, is in the third week after the first.
        let selected = context.find(&["calendar", "$grid", "w3", "d0"]).unwrap();
        assert_eq!(node(selected).label(), Some("2026-09-21"));
        assert_eq!(node(selected).is_selected(), Some(true));
        // The keys act on the day the grid names as its active descendant,
        // which is where assistive technology puts the focus.
        assert_eq!(update.focus, NodeId(selected.0));
        assert_eq!(node(grid).active_descendant(), Some(NodeId(selected.0)));
        // Clicking a day is the platform choosing it.
        assert!(action(
            &mut context,
            ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: NodeId(day.0),
                data: None
            },
            1.0
        ));
    }

    #[test]
    fn an_open_date_picker_puts_the_focus_on_the_day_under_its_cursor() {
        let mut context = Context::new();
        let view = |ui: &mut glassmere_core::Ui<'_>| {
            ui.keyed("picker", |ui| {
                ui.date_picker("Departure", Date::new(2026, 9, 21), |_| ())
            });
        };
        context.run(Size::new(500.0, 500.0), &mut MonospaceMeasurer, view);
        let picker = context.find(&["picker"]).unwrap();
        context.action(picker, CoreAction::Focus);
        let update = tree(&context, "Picker", 1.0);
        let node = node_in(&update, NodeId(picker.0));
        assert_eq!(node.role(), Role::ComboBox);
        assert_eq!(node.value(), Some("2026-09-21"));
        assert_eq!(node.is_expanded(), Some(false));
        assert_eq!(update.focus, NodeId(picker.0));
        assert!(action(
            &mut context,
            ActionRequest {
                action: Action::Expand,
                target_tree: TreeId::ROOT,
                target_node: NodeId(picker.0),
                data: None
            },
            1.0
        ));
        context.run(Size::new(500.0, 500.0), &mut MonospaceMeasurer, view);
        let panel = context.find(&["picker", "$popup"]).unwrap();
        let selected = context
            .find(&["picker", "$popup", "$grid", "w3", "d0"])
            .unwrap();
        let update = tree(&context, "Picker", 1.0);
        let node = |id: CoreNodeId| node_in(&update, NodeId(id.0));
        assert_eq!(node(picker).is_expanded(), Some(true));
        assert_eq!(node(picker).active_descendant(), Some(NodeId(selected.0)));
        assert_eq!(update.focus, NodeId(selected.0));
        assert_eq!(node(selected).label(), Some("2026-09-21"));
        assert_eq!(node(selected).is_selected(), Some(true));
        // The popup is a dialog of the window, not of the field's box.
        assert_eq!(node(panel).role(), Role::Dialog);
        assert!(node(context.root()).children().contains(&NodeId(panel.0)));
    }
}
