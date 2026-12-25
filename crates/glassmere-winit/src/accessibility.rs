//! The bridge to AccessKit: `tree` turns a window's nodes into the tree
//! assistive technology reads, and `action` carries what it asks for back
//! into the `Context`. The text of an editor is published as extra run
//! nodes, one or more per line, so that the platform can read and set its
//! selection.
use accesskit::{
    Action, ActionData, ActionRequest, Node, NodeId, Rect, Role, ScrollUnit, TextDirection,
    TextPosition, TextSelection, TreeId, TreeInfo, TreeUpdate,
};
use glassmere_core::{
    Action as CoreAction, Context, EditorCharacter, EditorLine, EditorPoint, EditorText,
    NodeId as CoreNodeId, NodeSnapshot, Role as CoreRole,
};
use std::ops::Range;

/// Text runs take ids no node of the tree has: the top bit and a hash of the
/// editor they belong to, the paragraph, the wrapped line of the paragraph and
/// the piece of the line. They name text, not a place in the list, so a line
/// keeps its id when others scroll out of the declared window or are inserted
/// around it. Two runs share an id only by a collision of the hash, and a run
/// that repeats the one before it is left out.
const RUN_ID: u64 = 1 << 63;

/// The platform tree indexes the characters and word starts of a run in a
/// byte, so a longer line is cut into several runs.
const RUN_CHARACTERS: usize = 255;

/// A stretch of the characters of one line of an editor.
struct Run {
    id: NodeId,
    line: usize,
    characters: Range<usize>,
}

/// The finalizer of `SplitMix64`, which spreads every bit of `value` over the
/// result.
fn mix(value: u64) -> u64 {
    let value = (value ^ value >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let value = (value ^ value >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ value >> 31
}

fn run_id(owner: CoreNodeId, paragraph: usize, wrap: usize, piece: usize) -> NodeId {
    let id = [paragraph, wrap, piece]
        .into_iter()
        .fold(mix(owner.0), |id, part| mix(id ^ part as u64));
    NodeId(RUN_ID | id)
}

/// The runs of an editor's declared lines, in order: each line cut into
/// pieces of at most `RUN_CHARACTERS`, without those whose id repeats the
/// one before.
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
    let index = run
        .characters
        .start
        .saturating_add(position.character_index)
        .min(entry.characters.len());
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

/// Where a run and each of its characters are, and which way they read.
fn place_run(node: &mut Node, entry: &EditorLine, characters: &[EditorCharacter], scale: f64) {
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
            .map(|c| (f64::from(c.position - first) * scale) as f32)
            .collect::<Vec<_>>(),
    );
    node.set_character_widths(
        characters
            .iter()
            .map(|c| (f64::from(c.width) * scale) as f32)
            .collect::<Vec<_>>(),
    );
    node.set_text_direction(if entry.rtl {
        TextDirection::RightToLeft
    } else {
        TextDirection::LeftToRight
    });
}

/// The text run nodes of an editor and the selection in them.
fn text_runs(
    owner: CoreNodeId,
    text: &EditorText,
    scale: f64,
) -> (Vec<(NodeId, Node)>, Option<TextSelection>) {
    let runs = runs(owner, text);
    // Of the line the runs are in: the byte each of its characters starts at,
    // and the end, and the characters that start a word. Worked out once a
    // line, as a long line has many runs.
    let (mut line, mut starts, mut words) = (usize::MAX, Vec::new(), Vec::new());
    let nodes = runs
        .iter()
        .enumerate()
        .map(|(index, run)| {
            let entry = &text.lines[run.line];
            let characters = &entry.characters[run.characters.clone()];
            if line != run.line {
                line = run.line;
                starts.clear();
                let mut at = 0;
                for character in &entry.characters {
                    starts.push(at);
                    at += character.len;
                }
                starts.push(at);
                words = entry
                    .word_starts
                    .iter()
                    .filter_map(|start| starts.binary_search(start).ok())
                    .collect();
            }
            let bytes = starts[run.characters.start]..starts[run.characters.end];
            let mut node = Node::new(Role::TextRun);
            node.set_value(&entry.text[bytes.clone()]);
            node.set_character_lengths(
                characters
                    .iter()
                    .map(|character| character.len as u8)
                    .collect::<Vec<_>>(),
            );
            place_run(&mut node, entry, characters, scale);
            let first_word = words.partition_point(|word| *word < run.characters.start);
            node.set_word_starts(
                words[first_word..]
                    .iter()
                    .take_while(|word| run.characters.contains(word))
                    .map(|word| (word - run.characters.start) as u8)
                    .collect::<Vec<_>>(),
            );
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

/// The whole accessibility tree of a window as it is now, with bounds in
/// physical pixels (`scale` times the logical ones) and the focus on the
/// highlighted row of an open menu, else on the focused node or its active
/// descendant.
pub(crate) fn tree(context: &Context, title: &str, scale: f64) -> TreeUpdate {
    let root = context.root();
    let snapshots = context.snapshots();
    let popups: Vec<_> = snapshots
        .iter()
        .filter(|node| node.is_popup)
        .map(|node| node.id)
        .collect();
    // The owner of a context menu has the row, but takes no focus itself.
    let menu_row = snapshots
        .iter()
        .filter_map(|node| node.active_descendant)
        .find(|row| {
            let panel = context.node(*row).and_then(|row| row.parent);
            panel.is_some_and(|panel| popups.contains(&panel))
        });
    let focus = menu_row
        .or_else(|| {
            let id = context.focused()?;
            context.node(id)?.active_descendant.or(Some(id))
        })
        // The platform library panics at a focus it has no node for. A widget
        // put inside a button is not reported, and in a release build it can
        // have the focus all the same.
        .filter(|focus| snapshots.iter().any(|node| node.id == *focus))
        .unwrap_or(root);
    let nodes = snapshots
        .into_iter()
        .flat_map(|mut snapshot| {
            let (runs, selection) = context
                .editor_text(snapshot.id)
                .map(|text| text_runs(snapshot.id, &text, scale))
                .unwrap_or_default();
            let role = platform_role(&snapshot, root);
            let mut node = Node::new(role);
            let bounds = snapshot.bounds;
            node.set_bounds(Rect {
                x0: f64::from(bounds.x) * scale,
                y0: f64::from(bounds.y) * scale,
                x1: f64::from(bounds.x + bounds.width) * scale,
                y1: f64::from(bounds.y + bounds.height) * scale,
            });
            // Popups escape their owner's bounds and intermediate layout groups.
            // Only viewport/scroll containers clip the platform subtree; a tab
            // strip scrolls its tabs too.
            if snapshot.id == root
                || snapshot.scroll.is_some()
                || snapshot.semantics.role == CoreRole::TabList
                || !runs.is_empty()
            {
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
                node.set_value(std::mem::take(&mut snapshot.semantics.label));
            } else if !snapshot.semantics.label.is_empty() {
                node.set_label(std::mem::take(&mut snapshot.semantics.label));
            }
            set_flags(&mut node, &snapshot);
            set_collection(&mut node, &snapshot, role, context);
            set_state(&mut node, &snapshot, role, context);
            set_actions(&mut node, &snapshot, role, root);
            set_scroll(&mut node, &snapshot, scale);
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

/// The role the platform gives a node: the window for the root.
fn platform_role(snapshot: &NodeSnapshot, root: CoreNodeId) -> Role {
    if snapshot.id == root {
        Role::Window
    } else {
        match snapshot.semantics.role {
            CoreRole::Group => Role::GenericContainer,
            // An empty text is a place kept free, not something to read.
            CoreRole::Label if snapshot.semantics.label.is_empty() => Role::GenericContainer,
            CoreRole::Label => Role::Label,
            CoreRole::Button | CoreRole::MenuButton => Role::Button,
            CoreRole::Link => Role::Link,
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
            // A check item is announced as one, with its state.
            CoreRole::MenuItem if snapshot.checked.is_some() => Role::MenuItemCheckBox,
            CoreRole::MenuItem => Role::MenuItem,
            CoreRole::Tree => Role::Tree,
            CoreRole::TreeItem => Role::TreeItem,
            CoreRole::Grid => Role::Grid,
            CoreRole::Row => Role::Row,
            CoreRole::RowGroup => Role::RowGroup,
            // UI Automation tells that a cell is selected only of a grid's.
            CoreRole::Cell if snapshot.selected.is_some() => Role::GridCell,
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
            CoreRole::Toolbar => Role::Toolbar,
            CoreRole::StatusBar => Role::Status,
            CoreRole::ProgressBar => Role::ProgressIndicator,
            other => {
                debug_assert!(false, "no AccessKit role for {other:?}");
                Role::GenericContainer
            }
        }
    }
}

/// What a node announces and what it is: live region, disabled, read-only,
/// keyboard shortcut, busy, placeholder, modal, description, invalid, required
/// and orientation.
fn set_flags(node: &mut Node, snapshot: &NodeSnapshot) {
    if let Some(live) = snapshot.live {
        node.set_live(match live {
            glassmere_core::Live::Polite => accesskit::Live::Polite,
            glassmere_core::Live::Assertive => accesskit::Live::Assertive,
        });
    }
    if snapshot.semantics.disabled {
        node.set_disabled();
    }
    // A disabled field cannot be typed into: AT-SPI calls a text field
    // editable unless it is read-only.
    if snapshot.semantics.read_only
        || (snapshot.semantics.disabled
            && matches!(
                node.role(),
                Role::TextInput | Role::MultilineTextInput | Role::PasswordInput | Role::SpinButton
            ))
    {
        node.set_read_only();
    }
    if let Some(shortcut) = &snapshot.shortcut {
        node.set_keyboard_shortcut(shortcut.clone());
    }
    if snapshot.semantics.busy {
        node.set_busy();
    }
    if !snapshot.semantics.placeholder.is_empty() {
        node.set_placeholder(snapshot.semantics.placeholder.clone());
    }
    if snapshot.modal {
        node.set_modal();
    }
    // A button that shows an icon is often named by its tooltip, which is not
    // to be read twice.
    if let Some(description) = &snapshot.description
        && node.label() != Some(description.as_str())
    {
        node.set_description(description.clone());
    }
    if snapshot.invalid {
        node.set_invalid(accesskit::Invalid::True);
    }
    if snapshot.required {
        node.set_required();
    }
    // `Axis` is the direction panes are laid out in; the separator
    // between side-by-side panes is a vertical bar.
    if let Some(axis) = snapshot.orientation {
        node.set_orientation(match axis {
            glassmere_core::Axis::Horizontal => accesskit::Orientation::Vertical,
            glassmere_core::Axis::Vertical => accesskit::Orientation::Horizontal,
        });
    }
}

/// The position of a node in the list, menu, tree or grid it belongs to.
/// AccessKit counts positions and levels from zero, and reads the number of
/// items from the node that holds them.
fn set_collection(node: &mut Node, snapshot: &NodeSnapshot, role: Role, context: &Context) {
    if matches!(role, Role::ListBox | Role::Menu | Role::TabList) {
        // A menu and a strip of tabs do not know it themselves.
        let of_item = |id: &CoreNodeId| context.node(*id)?.collection;
        let info = snapshot.collection;
        if let Some(info) = info.or_else(|| snapshot.children.iter().find_map(of_item)) {
            node.set_size_of_set(info.total);
        }
    }
    if let Some(info) = snapshot.collection {
        if matches!(
            role,
            Role::ListBoxOption | Role::MenuItem | Role::MenuItemCheckBox | Role::Tab
        ) {
            node.set_position_in_set(info.index);
        }
        if role == Role::TreeItem {
            node.set_level(info.level.saturating_sub(1));
        }
        if let Some(columns) = info.columns {
            node.set_column_count(columns);
            node.set_row_count(info.total);
        }
        if let Some(column) = info.column {
            node.set_column_index(column);
            if matches!(role, Role::Cell | Role::GridCell) {
                node.set_row_index(info.index);
            }
        }
        if role == Role::Row {
            node.set_row_index(info.index);
        }
        if let Some(direction) = info.sort {
            node.set_sort_direction(match direction {
                glassmere_core::SortDirection::Ascending => accesskit::SortDirection::Ascending,
                glassmere_core::SortDirection::Descending => accesskit::SortDirection::Descending,
            });
        }
    }
}

/// What a node holds and its state: value, drag, checked, selected, active
/// descendant, controlled children, numeric value and expansion.
fn set_state(node: &mut Node, snapshot: &NodeSnapshot, role: Role, context: &Context) {
    if let Some(value) = &snapshot.value {
        node.set_value(value.as_str());
    }
    if let Some(drag) = snapshot.drag {
        let mut actions = Vec::new();
        if drag.source {
            actions.push(accesskit::CustomAction {
                id: 1,
                description: context.tr("glassmere-drag-pick-up", &[]),
            });
        }
        if drag.can_drop {
            actions.push(accesskit::CustomAction {
                id: 2,
                description: context.tr("glassmere-drag-drop-here", &[]),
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
        // A button is pressed, not selected: no platform tells the latter.
        if matches!(role, Role::RadioButton | Role::Button) {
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
}

/// The actions a node takes, by its role and whether it is disabled.
fn set_actions(node: &mut Node, snapshot: &NodeSnapshot, role: Role, root: CoreNodeId) {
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
                | Role::Link
                | Role::CheckBox
                | Role::Switch
                | Role::RadioButton
                | Role::ComboBox
                | Role::ListBoxOption
                | Role::MenuItem
                | Role::MenuItemCheckBox
                | Role::TreeItem
                | Role::Row
                | Role::ColumnHeader
                | Role::Tab
                | Role::GridCell
        ) {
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
}

/// The scroll offsets and extents of a node, in physical pixels, and the
/// actions that move them.
fn set_scroll(node: &mut Node, snapshot: &NodeSnapshot, scale: f64) {
    if let Some(scroll) = snapshot.scroll {
        node.set_scroll_y(f64::from(scroll.offset) * scale);
        node.set_scroll_y_min(0.0);
        node.set_scroll_y_max(f64::from(scroll.maximum) * scale);
        if scroll.maximum_x > 0.0 {
            node.set_scroll_x(f64::from(scroll.offset_x) * scale);
            node.set_scroll_x_min(0.0);
            node.set_scroll_x_max(f64::from(scroll.maximum_x) * scale);
        }
        // A disabled node still scrolls, so these are published for it too.
        node.add_action(Action::ScrollUp);
        node.add_action(Action::ScrollDown);
        if scroll.maximum_x > 0.0 {
            node.add_action(Action::ScrollLeft);
            node.add_action(Action::ScrollRight);
        }
        node.add_action(Action::SetScrollOffset);
    }
}

/// Carries out what assistive technology asked of a node. False when the
/// request is not one the window understands or the node did not take it.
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
                // One request carries both axes, and either may be the only
                // one that moves.
                let x = CoreAction::ScrollToX((point.x / scale) as f32);
                let sideways = context.action(target, x);
                let y = CoreAction::ScrollTo((point.y / scale) as f32);
                return context.action(target, y) || sideways;
            }
            _ => return false,
        },
        _ => return false,
    };
    context.action(target, action)
}

#[cfg(test)]
mod tests;
