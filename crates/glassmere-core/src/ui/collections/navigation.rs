//! Keyboard navigation of a collection's rows without the model: the rows
//! around the selection, and the handler that turns input into `GridMsg`s.

use super::*;
// Needed where `core` lacks the method (the MSRV); unused where `core` has it.
#[cfg(not(feature = "std"))]
#[allow(
    unused_imports,
    reason = "newer compilers have these float methods in `core`; older ones, down to the MSRV, need the trait"
)]
use crate::float::FloatExt as _;
use crate::{GridMsg, ListModel, VirtualListOptions, collection::CollectionInput};
use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::vec::Vec;

/// What a collection's rows need to turn keys into messages without the
/// model: the rows around the selection, and the first and the last.
#[derive(Default)]
pub(super) struct Nav {
    len: usize,
    current: Option<usize>,
    /// Index of `entries[0]`.
    base: usize,
    entries: Vec<NavEntry>,
    first: Option<crate::ItemId>,
    last: Option<crate::ItemId>,
}

struct NavEntry {
    id: crate::ItemId,
    expanded: Option<bool>,
    parent: Option<crate::ItemId>,
}

impl Nav {
    /// A page either side of the selection is enough for any key.
    pub(super) fn new(
        model: &impl ListModel,
        selected: Option<crate::ItemId>,
        options: &VirtualListOptions,
        pages: Option<(usize, usize)>,
    ) -> Self {
        let len = model.len();
        let current = selected.and_then(|id| model.index_of(id));
        let page = pages.map_or(
            ((options.height / options.row_height).ceil() as usize).saturating_add(1),
            |(up, down)| up.max(down).saturating_add(1),
        );
        let centre = current.unwrap_or(0);
        let base = centre.saturating_sub(page).min(len);
        let end = centre.saturating_add(page.saturating_add(1)).min(len);
        Self {
            len,
            current,
            base,
            entries: (base..end)
                .map(|index| {
                    let id = model.item_id(index);
                    NavEntry {
                        id,
                        expanded: model.expanded(index),
                        parent: model.parent(id),
                    }
                })
                .collect(),
            first: (len > 0).then(|| model.item_id(0)),
            last: len.checked_sub(1).map(|index| model.item_id(index)),
        }
    }

    fn entry(&self, index: usize) -> Option<&NavEntry> {
        self.entries.get(index.checked_sub(self.base)?)
    }

    /// The row at `index`, or the nearest one known.
    fn id_at(&self, index: usize) -> Option<crate::ItemId> {
        if index == 0 {
            return self.first;
        }
        if index + 1 == self.len {
            return self.last;
        }
        let known = self.base..self.base + self.entries.len();
        self.entry(index.clamp(known.start, known.end.checked_sub(1)?))
            .map(|entry| entry.id)
    }

    fn position(&self, id: crate::ItemId) -> Option<usize> {
        let at = self.entries.iter().position(|entry| entry.id == id)?;
        Some(self.base + at)
    }
}

/// The handler of a collection's rows: selection, disclosure, the keys that
/// move them, the filter delay and a committed edit, each input sent as its
/// own message in the order it arrived.
pub(super) fn rows_handler<M: 'static>(
    on: Rc<dyn Fn(GridMsg) -> M>,
    nav: Nav,
) -> crate::app::Handler<M> {
    crate::app::Handler::Each(Box::new(move |update, out| {
        let ControlUpdate::Collection(inputs) = update else {
            return;
        };
        let mut current = nav.current;
        let select = |index: usize, current: &mut Option<usize>, out: &mut Vec<M>| {
            if let Some(id) = nav.id_at(index) {
                *current = Some(index);
                out.push(on(GridMsg::Select(id)));
            }
        };
        for input in inputs {
            match input {
                CollectionInput::Select(row) => {
                    current = nav.position(row).or(current);
                    out.push(on(GridMsg::Select(row)));
                }
                CollectionInput::Move(delta) if nav.len > 0 => {
                    let last = nav.len - 1;
                    let target = current.map_or(if delta < 0 { last } else { 0 }, |index| {
                        index.saturating_add_signed(delta).min(last)
                    });
                    select(target, &mut current, out);
                }
                CollectionInput::First if nav.len > 0 => select(0, &mut current, out),
                CollectionInput::Last if nav.len > 0 => select(nav.len - 1, &mut current, out),
                CollectionInput::Toggle => {
                    if let Some(entry) = current.and_then(|index| nav.entry(index))
                        && let Some(open) = entry.expanded
                    {
                        let row = entry.id;
                        out.push(on(GridMsg::Select(row)));
                        out.push(on(GridMsg::Expand { row, open: !open }));
                    }
                }
                CollectionInput::SetExpanded { item, open } => {
                    current = nav.position(item).or(current);
                    out.push(on(GridMsg::Select(item)));
                    out.push(on(GridMsg::Expand { row: item, open }));
                }
                CollectionInput::Expand(expand) => {
                    let Some(index) = current else { continue };
                    let Some(entry) = nav.entry(index) else {
                        continue;
                    };
                    match (expand, entry.expanded) {
                        (true, Some(false)) => out.push(on(GridMsg::Expand {
                            row: entry.id,
                            open: true,
                        })),
                        (true, Some(true)) if index + 1 < nav.len => {
                            select(index + 1, &mut current, out);
                        }
                        (false, Some(true)) => out.push(on(GridMsg::Expand {
                            row: entry.id,
                            open: false,
                        })),
                        (false, _) => {
                            if let Some(parent) = entry.parent {
                                current = nav.position(parent);
                                out.push(on(GridMsg::Select(parent)));
                            }
                        }
                        _ => {}
                    }
                }
                CollectionInput::Activate => {
                    if let Some(entry) = current.and_then(|index| nav.entry(index)) {
                        out.push(on(GridMsg::Activate(entry.id)));
                    }
                }
                CollectionInput::Activated(row) | CollectionInput::DoubleClick(row) => {
                    out.push(on(GridMsg::Activate(row)));
                }
                CollectionInput::Deselect => out.push(on(GridMsg::Deselect)),
                CollectionInput::FiltersDue => out.push(on(GridMsg::FiltersApplied)),
                CollectionInput::EditValue {
                    item,
                    column,
                    value,
                } => out.push(on(GridMsg::Edit {
                    row: item,
                    column,
                    value,
                })),
                _ => {}
            }
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TreeItem, TreeModel};

    // A height that check() accepts but no row count could match: the window
    // around the selection is then every row, not the one row a wrapped sum
    // left.
    #[test]
    fn an_unbounded_height_keeps_the_rows_around_the_selection() {
        let items = (1..=5).map(|id| TreeItem::new(crate::ItemId(id), "row"));
        let model = TreeModel::new(items.collect()).unwrap();
        let options = VirtualListOptions {
            height: f32::MAX,
            row_height: 1.0,
            ..VirtualListOptions::default()
        };
        for pages in [None, Some((usize::MAX, 0))] {
            let nav = Nav::new(&model, Some(model.item_id(1)), &options, pages);
            assert_eq!(nav.id_at(2), Some(model.item_id(2)));
        }
    }
}
