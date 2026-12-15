//! Input for text fields and selectable text: edits, the pointer's selection, keys,
//! number steps and the reveal button of a password field.

use super::*;
use crate::TextMove;
use crate::editor::{paragraph_around, word_around};
use alloc::string::String;
use alloc::vec::Vec;
use glassmere_scene::Affinity;

/// What a text field holds between declarations.
#[doc(hidden)]
#[derive(Clone, Debug)]
pub struct FieldState {
    pub text: String,
    /// The text is the user's typing rather than what the field wrote itself.
    pub draft: bool,
    pub number: Option<NumericValue>,
    pub focused: bool,
    /// A password field showing its text.
    pub revealed: bool,
}

impl Context {
    /// Drops the composition of every editor but `keep`, and of `keep` too
    /// when it can no longer take a commit. Only the nodes that hold an
    /// editor, a text area's state or a rich editor's are visited, which is
    /// every node that has a composition or a caret affinity to drop.
    pub(super) fn cancel_compositions_except(&mut self, keep: Option<NodeId>) {
        if self.touch.may_pan {
            return;
        }
        #[cfg(test)]
        self.check_editable_census();
        let mut changed = Vec::new();
        let nodes = &mut self.nodes;
        self.census.editable.retain(|id| {
            let Some(node) = nodes.get_mut(id) else {
                return false;
            };
            let read_only = matches!(
                node.control,
                Control::TextArea {
                    read_only: true,
                    ..
                } | Control::RichEditor {
                    read_only: true,
                    ..
                }
            );
            if Some(*id) != keep || !node.enabled || read_only {
                let mut cancelled = node
                    .editor
                    .as_mut()
                    .is_some_and(|editor| editor.cancel_composition());
                cancelled |= node.area.as_mut().is_some_and(|area| area.drop_preedit());
                cancelled |= node
                    .rich_editor
                    .as_mut()
                    .is_some_and(|rich| rich.drop_preedit());
                if cancelled {
                    changed.push(*id);
                }
            }
            node.editor.is_some() || node.area.is_some() || node.rich_editor.is_some()
        });
        // What a composition showed is gone from the text that was shaped.
        self.census.editors_due |= !changed.is_empty();
        for id in changed {
            self.invalidate_paint(id);
        }
    }

    /// The editor of `id`, to change: the frame that follows prepares the
    /// editors again.
    pub(super) fn editor_mut(&mut self, id: NodeId) -> Option<&mut Editor> {
        let editor = self.nodes.get_mut(&id)?.editor.as_deref_mut()?;
        self.census.editors_due = true;
        Some(editor)
    }

    /// In a test build, every node that holds an editor, a text area's state
    /// or a rich editor's is in the set that `cancel_compositions_except`
    /// visits: the scan that had to visit every node would have found it.
    #[cfg(test)]
    fn check_editable_census(&self) {
        for (id, node) in &self.nodes {
            assert!(
                !(node.editor.is_some() || node.area.is_some() || node.rich_editor.is_some())
                    || self.census.editable.contains(id),
                "node {id:?} holds an editor and is not in the editable census"
            );
        }
    }

    pub(super) fn edit(&mut self, id: NodeId, edit: TextEdit) -> bool {
        let Some(node) = self.nodes.get_mut(&id).filter(|node| node.enabled) else {
            return false;
        };
        // Selected and copied, never edited.
        if node.read_only()
            && !matches!(
                edit,
                TextEdit::Move { .. } | TextEdit::Select { .. } | TextEdit::SelectAll
            )
        {
            return false;
        }
        let Some(editor) = &mut node.editor else {
            return false;
        };
        self.census.editors_due = true;
        editor.visual = self.config.caret_movement == crate::CaretMovement::Visual;
        let old_text = editor.text.clone();
        if !editor.apply(edit) {
            return false;
        }
        if old_text != editor.text {
            let text = editor.text.clone();
            // Typing offers suggestions; nothing is highlighted, so Enter
            // still submits what was typed.
            let suggests = matches!(
                node.control,
                Control::TextInput {
                    suggestions: Some(_),
                    ..
                }
            );
            self.queue_update(id, ControlUpdate::Text(text));
            if suggests {
                self.overlays.popup_parents.clear();
                self.overlays.popup = Some(PopupState {
                    owner: id,
                    highlighted: usize::MAX,
                    reveal_highlight: false,
                    anchor: None,
                    return_focus: None,
                });
            }
        }
        self.pending |= Dirty::ACCESSIBILITY;
        self.invalidate_paint(id);
        true
    }

    pub(super) fn editor_pointer(&mut self, id: NodeId, position: Point, extend: bool) -> bool {
        let node = &self.nodes[&id];
        let Some(editor) = &node.editor else {
            return false;
        };
        // A label's text is where it is drawn; a field's is its scrolled content box.
        let origin = if node.read_only() {
            let text = self.text_place(node).0;
            Point {
                x: text.x,
                y: text.y,
            }
        } else {
            Point {
                x: node.bounds.x + node.style.inset() - editor.scroll_x + editor.align_x,
                y: node.bounds.y + node.style.inset(),
            }
        };
        let local = Point {
            x: position.x - origin.x,
            y: position.y - origin.y,
        };
        let (cursor, affinity) = editor.geometry.hit_affinity(local);
        let cursor = editor.display_offset(cursor);
        // A word or paragraph taken by a double or triple press stays selected
        // while the pointer moves; the selection grows from it by character.
        let taken = self
            .input
            .taken_range
            .as_ref()
            .filter(|(taken, _)| extend && *taken == id)
            .map(|(_, range)| range.clone());
        let (anchor, cursor, affinity) = match taken {
            Some(range) if cursor < range.start => (range.end, cursor, affinity),
            Some(range) if cursor > range.end => (range.start, cursor, affinity),
            Some(range) => (range.start, range.end, Affinity::Upstream),
            None if extend => (editor.selection.anchor, cursor, affinity),
            None => (cursor, cursor, affinity),
        };
        let changed = self.edit(id, TextEdit::Select { anchor, cursor });
        // The caret shows on the side of the character that was clicked.
        if let Some(editor) = self.editor_mut(id)
            && editor.affinity != affinity
        {
            editor.affinity = affinity;
            self.invalidate_paint(id);
            return true;
        }
        changed
    }

    /// A double click (a word) or a triple click (a paragraph) in a selectable
    /// label or a text field. A password field gives no word boundaries away,
    /// so either takes all of it.
    pub(super) fn select_around(&mut self, id: NodeId, position: Point, paragraph: bool) {
        // The press places the caret where the pointer is, on the side of the
        // character it hit.
        self.editor_pointer(id, position, false);
        let Some(editor) = self.nodes.get(&id).and_then(|node| node.editor.as_ref()) else {
            return;
        };
        let (at, hit) = (editor.selection.cursor, editor.affinity);
        let range = if paragraph || editor.masked {
            paragraph_around(&editor.text, at)
        } else {
            word_around(&editor.text, at, hit == Affinity::Upstream)
        };
        self.edit(
            id,
            TextEdit::Select {
                anchor: range.start,
                cursor: range.end,
            },
        );
        // Kept while the press is held, for the drag that may follow.
        self.input.taken_range = Some((id, range));
        // The end of a word that ends a wrapped line stays on that line, so
        // Home, End and Shift + Up and Down start from where the word is. The
        // range is empty only in text of nothing but line breaks, which has no
        // character for the caret to be on a side of.
        if let Some(editor) = self.editor_mut(id) {
            editor.affinity = Affinity::Upstream;
        }
    }

    /// Shift + Up or Down in a selectable label: the end of the selection one
    /// line on. False when there is no line there, so that the key goes on to
    /// scroll the view as before.
    fn select_by_line(&mut self, id: NodeId, down: bool) -> bool {
        let Some(editor) = self.editor_mut(id) else {
            return false;
        };
        if !editor.move_vertically(down, true) {
            return false;
        }
        self.pending |= Dirty::ACCESSIBILITY;
        self.invalidate_paint(id);
        true
    }

    /// A text field's current text, its declared number and whether it has focus.
    pub(crate) fn field_state(&self, id: NodeId) -> Option<FieldState> {
        let node = self.nodes.get(&id)?;
        let Control::TextInput {
            value,
            number,
            draft,
            ..
        } = &node.control
        else {
            return None;
        };
        let editor = node.editor.as_ref()?;
        let (text, revealed) = (editor.text.clone(), editor.revealed);
        Some(FieldState {
            revealed,
            // Typed since the field last declared its text, or still being typed.
            draft: *draft || text != *value,
            text,
            number: *number,
            focused: self.focus.current == Some(id),
        })
    }

    /// Queues steps for a number field; several between two frames add up.
    pub(super) fn step_number(&mut self, id: NodeId, steps: f64) -> bool {
        let numeric = self.nodes.get(&id).is_some_and(|node| {
            node.enabled
                && matches!(
                    node.control,
                    Control::TextInput {
                        number: Some(_),
                        ..
                    }
                )
        });
        if !numeric {
            return false;
        }
        let queued = match self.dispatch.updates.get(&id) {
            Some(ControlUpdate::Number(queued)) => *queued,
            _ => 0.0,
        };
        self.queue_update(id, ControlUpdate::Number(queued + steps));
        true
    }

    /// The password field beside the reveal button `id`, or the number field
    /// beside the stepper `id`.
    pub(super) fn reveal_field(&self, id: NodeId) -> Option<NodeId> {
        let node = self.nodes.get(&id)?;
        if !matches!(node.control, Control::Reveal { .. } | Control::Stepper) {
            return None;
        }
        self.nodes
            .get(&node.parent?)?
            .children_by_key
            .get(&WidgetKey::named("$field"))
            .copied()
    }

    /// Shows or hides the text of the password field beside the reveal
    /// button `id`. The button has no handler, so its click makes the view
    /// stale and the next declaration names the button for what it now does.
    pub(super) fn toggle_reveal(&mut self, id: NodeId) {
        let Some(field) = self.reveal_field(id) else {
            return;
        };
        if let Some(editor) = self.editor_mut(field) {
            editor.revealed = !editor.revealed;
            editor.masked = !editor.revealed;
            self.invalidate_paint(field);
        }
    }

    /// A key for the focused control that has an editor: a text field or
    /// selectable text.
    pub(super) fn editor_key(&mut self, id: NodeId, key: Key, shift: bool) -> Option<bool> {
        let node = &self.nodes[&id];
        let read_only = node.read_only();
        let composing = node
            .editor
            .as_ref()
            .is_some_and(|editor| editor.composing());
        let steps = match key {
            Key::ArrowUp => 1.0,
            Key::ArrowDown => -1.0,
            Key::PageUp => 10.0,
            Key::PageDown => -10.0,
            _ => 0.0,
        };
        if steps != 0.0 && self.step_number(id, steps) {
            return Some(true);
        }
        // Down reopens the suggestions of an autocomplete field.
        if key == Key::ArrowDown && self.open_popup(id) {
            return Some(true);
        }
        // A label draws no caret, so Up and Down alone have nothing
        // to move and keep scrolling. With Shift they extend the
        // selection by a line, and where they cannot (the first or
        // last line, a label of one line) they scroll as they did.
        if read_only && shift && matches!(key, Key::ArrowUp | Key::ArrowDown) {
            return self
                .select_by_line(id, key == Key::ArrowDown)
                .then_some(true);
        }
        let edit = match key {
            Key::ArrowLeft => TextEdit::Move {
                direction: TextMove::Left,
                select: shift,
                word: false,
            },
            Key::ArrowRight => TextEdit::Move {
                direction: TextMove::Right,
                select: shift,
                word: false,
            },
            Key::Home => TextEdit::Move {
                direction: TextMove::Start,
                select: shift,
                word: false,
            },
            Key::End => TextEdit::Move {
                direction: TextMove::End,
                select: shift,
                word: false,
            },
            Key::Backspace if !read_only => TextEdit::Backspace { word: false },
            Key::Delete if !read_only => TextEdit::Delete { word: false },
            // Otherwise a dialog or popup around the field takes it.
            Key::Escape if composing => TextEdit::CancelComposition,
            Key::Enter if !read_only => {
                self.queue_submit(id);
                return Some(true);
            }
            _ => return None,
        };
        Some(self.edit(id, edit))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MonospaceMeasurer;
    use glassmere_scene::{Affinity, Size};

    fn declare(context: &mut Context) {
        context.run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
            for key in ["a", "b", "c", "d"] {
                ui.keyed(key, |ui| {
                    ui.text_input("Name", "text", |_| ());
                });
            }
        });
    }

    fn painted(context: &Context, id: NodeId) -> bool {
        context.nodes[&id].paint_cache.is_some()
    }

    fn editor(context: &mut Context, id: NodeId) -> &mut Editor {
        context.editor_mut(id).unwrap()
    }

    fn preedit(editor: &mut Editor) {
        editor.apply(TextEdit::Preedit {
            text: "\u{306b}".into(),
            selection: None,
        });
    }

    #[test]
    fn the_sweep_cancels_the_other_fields_and_repaints_those_that_changed() {
        let mut context = Context::new();
        declare(&mut context);
        let [a, b, c, d] = ["a", "b", "c", "d"].map(|key| context.find(&[key]).unwrap());
        context.focus.current = Some(b);
        declare(&mut context);
        for id in [a, b, c, d] {
            assert!(painted(&context, id));
        }

        // A composes; B, the focused field, composes and sits at a boundary;
        // C only sits at one; D has nothing to lose.
        preedit(editor(&mut context, a));
        preedit(editor(&mut context, b));
        editor(&mut context, b).affinity = Affinity::Upstream;
        editor(&mut context, c).affinity = Affinity::Upstream;
        context.cancel_compositions_except(Some(b));

        assert!(!editor(&mut context, a).composing());
        assert_eq!(editor(&mut context, a).affinity, Affinity::Downstream);
        assert_eq!(editor(&mut context, c).affinity, Affinity::Downstream);
        assert!(!painted(&context, a) && !painted(&context, c));
        assert!(editor(&mut context, b).composing());
        assert_eq!(editor(&mut context, b).affinity, Affinity::Upstream);
        assert!(painted(&context, b) && painted(&context, d));

        // Nothing is left to cancel, so nothing is painted again.
        declare(&mut context);
        for id in [a, b, c, d] {
            assert!(painted(&context, id));
        }
        context.cancel_compositions_except(Some(b));
        for id in [a, b, c, d] {
            assert!(painted(&context, id));
        }
        assert!(editor(&mut context, b).composing());

        // With no field kept, the focused one goes too.
        context.cancel_compositions_except(None);
        assert!(!editor(&mut context, b).composing());
        assert_eq!(editor(&mut context, b).affinity, Affinity::Downstream);
        assert!(!painted(&context, b));
        assert!(painted(&context, a) && painted(&context, c) && painted(&context, d));
    }

    #[test]
    fn a_press_on_nothing_takes_the_focus_and_the_composition_with_it() {
        let mut context = Context::new();
        declare(&mut context);
        let a = context.find(&["a"]).unwrap();
        context.focus_control(a);
        preedit(editor(&mut context, a));

        assert!(context.event(Event::pointer_down()));
        assert_eq!(context.focus.current, None);
        assert!(!editor(&mut context, a).composing());
    }

    #[test]
    fn the_window_losing_the_focus_cancels_every_composition() {
        let mut context = Context::new();
        declare(&mut context);
        let [a, b] = ["a", "b"].map(|key| context.find(&[key]).unwrap());
        // No field has the focus, so nothing moves it away.
        context.focus.current = None;
        preedit(editor(&mut context, a));
        preedit(editor(&mut context, b));

        context.event(Event::FocusLost);
        assert!(!editor(&mut context, a).composing());
        assert!(!editor(&mut context, b).composing());
    }

    #[test]
    fn a_field_turns_tabs_and_line_breaks_into_spaces_and_drops_other_control_characters() {
        for (value, held) in [
            ("", ""),
            ("plain", "plain"),
            ("a\tb\r\nc\u{7}d", "a b  cd"),
            ("x\u{85}y\u{7f}", "xy"),
            ("é£©¡ end", "é£©¡ end"),
        ] {
            let mut context = Context::new();
            context.run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
                ui.keyed("field", |ui| {
                    ui.text_input("Field", value, |_| ());
                });
            });
            let id = context.find(&["field"]).unwrap();
            let Control::TextInput {
                value: declared, ..
            } = &context.nodes[&id].control
            else {
                panic!("not a text field");
            };
            assert_eq!(declared, held);
            let state = context.field_state(id).unwrap();
            assert_eq!(state.text, held);
            assert!(!state.draft, "{value:?} reads as typed");
        }
    }
}
