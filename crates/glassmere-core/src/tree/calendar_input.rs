//! What the keys do to a date picker: its popup holds a calendar, whose
//! keys the field forwards while the popup is open, so that the keyboard
//! stays with the field. The calendar itself is in `widgets/calendar.rs`.

use super::*;

impl Context {
    /// The calendar in the popup of the date picker `field`, while it is open.
    pub(super) fn date_picker_grid(&self, field: NodeId) -> Option<NodeId> {
        self.popup_of(field)?;
        let panel = self
            .nodes
            .get(&field)?
            .children
            .iter()
            .copied()
            .find(|child| self.nodes[child].kind == Kind::Popup)?;
        self.nodes
            .get(&panel)?
            .children_by_key
            .get(&WidgetKey::named("$grid"))
            .copied()
    }

    /// The day the keys of the open date picker `field` act on.
    pub(super) fn date_picker_cursor(&self, field: NodeId) -> Option<NodeId> {
        self.widget_active_descendant(self.date_picker_grid(field)?)
    }

    /// A key pressed while the popup of the date picker `field` is open.
    /// `None` for one that is not the popup's.
    pub(super) fn date_picker_key(&mut self, field: NodeId, key: Key) -> Option<bool> {
        match key {
            Key::Escape => Some(self.close_popup()),
            Key::Tab => {
                self.close_popup();
                None
            }
            _ => {
                let grid = self.date_picker_grid(field)?;
                self.widget_key(grid, key)
            }
        }
    }

    /// Alt+Down opens the calendar of the focused date picker.
    pub(super) fn date_picker_shortcut(&mut self, shortcut: &crate::Shortcut) -> bool {
        let alt_down = crate::Shortcut {
            key: crate::ShortcutKey::Named(Key::ArrowDown),
            control: false,
            alt: true,
            shift: false,
            super_key: false,
        };
        let Some(field) = self
            .focus
            .current
            .filter(|id| matches!(self.nodes[id].control, Control::DatePicker { .. }))
        else {
            return false;
        };
        *shortcut == alt_down && self.popup_of(field).is_none() && self.open_popup_at(field, None)
    }
}
