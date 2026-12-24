//! A command palette's highlight: Up and Down in its query field move it
//! over the matches, and Enter picks the highlighted one, while the field
//! keeps the keyboard. The application keeps none of it.

use super::*;
use alloc::string::String;
use alloc::vec::Vec;

/// What a palette keeps between declarations.
#[derive(Default)]
pub(super) struct Palette {
    /// The query the highlight is for: another one starts it over.
    query: String,
    /// The commands that can be picked, as indices into the application's, in
    /// order.
    enabled: Vec<usize>,
    /// The highlighted command.
    at: Option<usize>,
    /// How often the highlight has started over.
    searches: u32,
}

impl Context {
    /// The command the palette `name` highlights as it is declared, from the
    /// commands that can be picked: the one it had, unless the palette has
    /// just opened, the query changed or the command can no longer be
    /// picked, else the first. With it is the number of the search it is for.
    pub(crate) fn highlight_command(
        &self,
        name: &str,
        opened: bool,
        query: &str,
        enabled: Vec<usize>,
    ) -> (Option<usize>, u32) {
        let first = enabled.first().copied();
        let mut palettes = self.collections.palettes.borrow_mut();
        let palette = palettes.entry(name.into()).or_default();
        let kept = !opened
            && palette.query == query
            && palette
                .at
                .is_some_and(|at| enabled.binary_search(&at).is_ok());
        if palette.query != query {
            query.clone_into(&mut palette.query);
        }
        if !kept {
            palette.at = first;
            palette.searches = palette.searches.wrapping_add(1);
        }
        palette.enabled = enabled;
        (palette.at, palette.searches)
    }

    /// The palette `name` is closed: it keeps nothing.
    pub(crate) fn forget_palette(&self, name: &str) {
        self.collections.palettes.borrow_mut().remove(name);
    }

    /// The name of the palette whose query field is `field`.
    fn palette_of(&self, field: NodeId) -> Option<&str> {
        let node = self
            .nodes
            .get(&field)
            .filter(|node| node.kind == Kind::TextInput)?;
        // The field is in the dialog's panel, which is in the dialog.
        let dialog = self.nodes.get(&self.nodes.get(&node.parent?)?.parent?)?;
        match &dialog.key {
            WidgetKey::Named(name) if dialog.kind == Kind::Dialog => name.strip_prefix("$dialog:"),
            _ => None,
        }
    }

    /// Whether `field` is the query field of a palette.
    pub(super) fn palette_query(&self, field: NodeId) -> bool {
        let palettes = self.collections.palettes.borrow();
        !palettes.is_empty()
            && (self.palette_of(field)).is_some_and(|name| palettes.contains_key(name))
    }

    /// Up, Down and Enter while the query field of a palette has the keyboard.
    /// Up and Down go to the previous and the next command that can be
    /// picked, round at the ends; Enter picks the highlighted one. The other
    /// keys are the field's.
    pub(super) fn palette_key(&mut self, key: Key, modifiers: Modifiers) -> Option<bool> {
        let id = self
            .focus
            .current
            .filter(|_| modifiers == Modifiers::default())?;
        if self.collections.palettes.get_mut().is_empty() {
            return None;
        }
        let name = self.palette_of(id)?.to_owned();
        let palette = self.collections.palettes.get_mut().get_mut(&name)?;
        if self.nodes.get(&id)?.editor.as_ref()?.composing() {
            return None;
        }
        match key {
            Key::ArrowUp | Key::ArrowDown => {
                let last = palette.enabled.len().checked_sub(1)?;
                let now = palette
                    .at
                    .and_then(|at| palette.enabled.binary_search(&at).ok());
                let to = match (key, now) {
                    (Key::ArrowDown, Some(now)) if now < last => now + 1,
                    (Key::ArrowDown, _) => 0,
                    (_, Some(now)) => now.checked_sub(1).unwrap_or(last),
                    (_, None) => last,
                };
                palette.at = Some(palette.enabled[to]);
                Some(true)
            }
            Key::Enter => {
                let at = palette.at?;
                self.queue_update(id, ControlUpdate::Choice(at));
                Some(true)
            }
            _ => None,
        }
    }

    /// The button of the row that the palette whose query field is `field`
    /// highlights, which is what the field reports as its active descendant.
    pub(super) fn palette_active_descendant(&self, field: NodeId) -> Option<NodeId> {
        let at = self
            .collections
            .palettes
            .borrow()
            .get(self.palette_of(field)?)?
            .at?;
        let nodes = &self.nodes;
        let panel = &nodes[&nodes[&field].parent?];
        let list = panel.child_by_key(nodes, &WidgetKey::named("matches"))?;
        let row = nodes[list].children.iter().find(|row| {
            matches!(nodes[*row].control, Control::CollectionRow { item, .. } if item.0 == at as u64)
        })?;
        nodes[row].children.first().copied()
    }
}
