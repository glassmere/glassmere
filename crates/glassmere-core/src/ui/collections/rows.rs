//! The rows every collection declares: which of them are realized at a
//! scroll offset, where they stand, and their declaration.

use super::*;
// Needed where `core` lacks the method (the MSRV); unused where `core` has it.
#[cfg(not(feature = "std"))]
#[allow(
    unused_imports,
    reason = "newer compilers have these float methods in `core`; older ones, down to the MSRV, need the trait"
)]
use crate::float::FloatExt as _;
use crate::{
    Axis, Length, ListModel, ListState, RowHeights, VirtualListOptions,
    collection::{CollectionInput, CollectionKind, ListAnchor},
};
use alloc::borrow::ToOwned;

impl<Msg: 'static> Ui<'_, Msg> {
    /// Declares the rows of a collection. The caller gives the collection its
    /// handler right after, with `set_handler(rows_handler(..))`, since that
    /// applies to the element declared last.
    ///
    /// `seen` answers, for an item and whether it is selected, with a hash of
    /// everything `row` reads for it apart from the model, the index and the
    /// selection, or with `None` when that cannot be told, as for a closure
    /// of the application's. A row with a hash, of a model that gives it a
    /// [revision](ListModel::row_revision), is not declared again while
    /// neither moves.
    #[expect(clippy::too_many_arguments, reason = "one declaration, three callers")]
    pub(super) fn rows<M: ListModel>(
        &mut self,
        key: WidgetKey,
        model: &M,
        state: &ListState,
        mut options: VirtualListOptions,
        kind: CollectionKind,
        show: Option<crate::ItemId>,
        seen: impl Fn(crate::ItemId, bool) -> Option<u64>,
        row: impl FnMut(&mut Ui<'_, Msg>, &M, usize, bool),
    ) -> Nav {
        let heights = model.row_heights().filter(|_| kind != CollectionKind::Grid);
        if heights.is_some_and(|heights| heights.len() != model.len()) {
            self.misuse("row heights need one entry per row of the model".to_owned());
            return Nav::default();
        }
        let geometry = Geometry {
            fixed: options.row_height,
            heights,
        };
        if let Err(message) = options.check(geometry.extent(model.len())) {
            self.misuse(message.to_owned());
            return Nav::default();
        }
        self.context.note_scroll_read();
        let owner = self.context.child(self.parent, &key, Kind::Collection);
        // A list that fills its parent does not know how tall it is until
        // layout has run: it shows rows for the whole window, which is enough
        // for any height it can be given, and takes what it was laid out at
        // for everything that depends on the true height.
        let realize_height = if options.fill {
            let laid_out = owner
                .and_then(|id| self.context.read_viewport(id, Axis::Vertical))
                .filter(|height| height.is_finite() && *height > 0.0);
            let window = self.context.size().height;
            options.height = laid_out.unwrap_or(options.height);
            window.max(options.height)
        } else {
            options.height
        };
        let mut native = owner
            .and_then(|id| self.context.node(id))
            .and_then(|node| node.scroll.map(|scroll| scroll.offset))
            .unwrap_or(state.scroll_offset());
        // The top row stays in place when the model reorders, unless the user
        // scrolled since the last declaration. A list at the top stays at the
        // top, so that a reversed sort or a newest-first feed shows its start.
        if let Some(owner) = owner
            && native > 0.0
            && let Some(anchor) = self.context.list_anchor(owner)
            && anchor.offset == native
            && let Some(index) = model.index_of(anchor.item)
        {
            native = geometry.top(index) + anchor.within;
        }
        let top = (geometry.extent(model.len()) - f64::from(options.height)).max(0.0) as f32;
        let mut offset = native.clamp(0.0, top);
        // A row the user or the application just moved to, or asked to
        // reveal, is scrolled into view once; so is an offset it asked for
        // with `ListState::scroll_to`, and the row `show` asks for.
        // The first declaration has no node to remember the request for: it is
        // noted below for the one that is made.
        let target = state.reveal_target();
        if owner.is_none_or(|owner| self.context.reveal_selection(owner, target)) {
            if let Some(target) = state.scroll_target() {
                offset = target.clamp(0.0, top);
            } else if let Some(index) = target.0.and_then(|id| model.index_of(id)) {
                offset = geometry
                    .revealed(index, offset, options.height)
                    .clamp(0.0, top);
            }
        }
        if let Some(index) = show.and_then(|id| model.index_of(id)) {
            offset = geometry
                .revealed(index, offset, options.height)
                .clamp(0.0, top);
        }
        // A selection the model no longer has is for the application to
        // drop: the next batch sends it, once per lost id.
        let lost = state.selected().filter(|&id| model.index_of(id).is_none());
        if let Some(owner) = owner {
            self.note_top_row(owner, model, geometry, offset);
            if self.context.report_lost_selection(owner, lost) {
                self.context
                    .queue_grid_input(owner, CollectionInput::Deselect);
                self.request_redraw();
            }
        } else if lost.is_some() {
            // A list that has just appeared has no node to report through:
            // the next declaration does.
            self.await_layout();
        }
        let pages = geometry.pages(model, state.selected(), options.height);
        let nav = Nav::new(model, state.selected(), &options, pages);
        let window = Window {
            selected: state.selected(),
            offset,
            realized: geometry.realized(
                model.len(),
                offset,
                &VirtualListOptions {
                    height: realize_height,
                    ..options.clone()
                },
            ),
            geometry,
            pages,
        };
        // One that fills its parent has yet to learn its height: it scrolls to
        // the row again in a frame of its own, before the user can scroll.
        let again = options.fill && target.0.is_some();
        self.rows_body(key, model, window, options, kind, seen, row);
        if owner.is_none() {
            if again {
                self.await_layout();
            } else if let Some(seq) = self.declared().map(|element| element.seq) {
                self.context.note_reveal(seq, target);
            }
        }
        nav
    }

    /// Notes the row that `offset` puts at the top, for the next declaration.
    fn note_top_row<M: ListModel>(
        &self,
        owner: NodeId,
        model: &M,
        geometry: Geometry<'_>,
        offset: f32,
    ) {
        let first = geometry.row_at(offset);
        let last = self.context.list_anchor(owner);
        let anchor = (first < model.len()).then(|| {
            let item = model.item_id(first);
            let had = |last: ListAnchor| model.index_of(last.item).is_some();
            ListAnchor {
                item,
                within: offset - geometry.top(first),
                offset,
                pushed: self.context.diagnostics_enabled()
                    && last.is_some_and(|last| last.item != item && had(last)),
            }
        });
        self.context.set_list_anchor(owner, anchor);
    }

    /// The rows of a collection, as `window` shows them.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "one declaration: its steps share the window's locals"
    )]
    fn rows_body<M: ListModel>(
        &mut self,
        key: WidgetKey,
        model: &M,
        window: Window<'_>,
        options: VirtualListOptions,
        kind: CollectionKind,
        seen: impl Fn(crate::ItemId, bool) -> Option<u64>,
        mut row: impl FnMut(&mut Ui<'_, Msg>, &M, usize, bool),
    ) {
        // Which rows there are follows the scroll, which no `Ui::memo` state
        // names.
        self.host.outside += 1;
        let count = model.len();
        let selected = window.selected;
        let theme = self.context.theme();
        let (selection, even_row, odd_row) = (theme.selection, theme.row, theme.row_alternate);
        // The bar of a selected row is painted from the row's own style, which
        // takes the colour, and a kept row is compared by it too.
        let accent = options.style.accent_color;
        let mut style = Style {
            height: Length::Px(options.height),
            gap: 0.0,
            padding: 0.0,
            ..options.style.clone()
        };
        if options.fill {
            // Whatever the parent leaves, however many rows there are.
            style.height = Length::Px(0.0);
            style.min_height = Length::Px(0.0);
            style.grow = 1.0;
            style.shrink = 1.0;
        }
        self.group(key, Kind::Collection, style, |ui| {
            ui.spacer_at(
                "$before",
                Style {
                    height: Length::Px(window.geometry.top(window.realized.start)),
                    gap: 0.0,
                    ..Style::default()
                },
            );
            for index in window.realized.clone() {
                let item = model.item_id(index);
                let is_selected = selected == Some(item);
                let key = WidgetKey::named(ui.context.name_of(format_args!("item-{}", item.0)));
                let height = window.geometry.height(index);
                // Everything the row is declared from, or zero when the
                // model or the caller cannot say. The colours are the
                // theme's, and a new theme forgets every row's hash. Which
                // model it is is where it is: two can give one identity and
                // one revision for rows that differ. The text style a row
                // inherits is the one declared above it.
                let seen = seen(item, is_selected);
                let hash = match (model.row_revision(index), seen) {
                    (Some(revision), Some(seen)) => {
                        use core::hash::{Hash, Hasher};
                        let mut hasher = crate::collections::StableHasher::new();
                        (revision, seen, index, count, is_selected, ui.enabled).hash(&mut hasher);
                        accent
                            .map(|Color(r, g, b, a)| [r, g, b, a])
                            .hash(&mut hasher);
                        (core::ptr::from_ref(model).cast::<()>(), kind as u8).hash(&mut hasher);
                        ui.text.hash(&mut hasher);
                        height.to_bits().hash(&mut hasher);
                        // Never the zero that stands for no hash.
                        hasher.finish() | 1
                    }
                    _ => 0,
                };
                // Input waiting inside the row has to reach the widget that
                // owns it, as in `Ui::memo`.
                if hash != 0
                    && let Some(id) = ui.context.child(ui.parent, &key, Kind::CollectionRow)
                    && ui.context.row_hash(id) == hash
                    && !ui.context.awaits_declaration(id)
                {
                    ui.push(Element {
                        control: Control::Memo(hash),
                        ..Element::new(key, Kind::CollectionRow)
                    });
                    ui.context.count_skipped();
                    continue;
                }
                ui.group(
                    key,
                    Kind::CollectionRow,
                    Style {
                        width: Length::Percent(1.0),
                        height: Length::Px(height),
                        gap: 0.0,
                        accent_color: accent,
                        background: Some(if is_selected {
                            selection
                        } else if index % 2 == 0 {
                            even_row
                        } else {
                            odd_row
                        }),
                        ..Style::default()
                    },
                    |ui| {
                        if kind == CollectionKind::Tree {
                            ui.row_at(
                                "$indent",
                                Style {
                                    width: Length::Percent(1.0),
                                    gap: 0.0,
                                    ..Style::default()
                                },
                                |ui| {
                                    let indent = (model.depth(index).min(100) * 18) as f32;
                                    // A row the library builds (`seen` says
                                    // what it reads) is one node, as wide as
                                    // the row, and read from the left it
                                    // stands in by its margin where a spacer
                                    // would put it: a node less to make,
                                    // place and remove for each row. A row of
                                    // the application's keeps the spacer, so
                                    // that its nodes are found where they were.
                                    let margin =
                                        seen.is_some() && ui.text & 1 == 0 && ui.context.placing();
                                    if !margin {
                                        ui.spacer_at(
                                            "$space",
                                            Style {
                                                width: Length::Px(indent),
                                                ..Style::default()
                                            },
                                        );
                                    }
                                    row(ui, model, index, is_selected);
                                    if margin {
                                        debug_assert_eq!(ui.elements.len(), 1);
                                        if let Some(node) = ui.elements.last_mut() {
                                            node.style.margin.left = indent;
                                        }
                                    }
                                },
                            );
                        } else {
                            row(ui, model, index, is_selected);
                        }
                    },
                );
                ui.set_control(Control::CollectionRow {
                    label: model.label(index),
                    item,
                    index,
                    total: count,
                    selected: is_selected,
                    kind,
                    depth: model.depth(index),
                    expanded: model.expanded(index),
                });
                if hash != 0
                    && let Some(seq) = ui.declared().map(|element| element.seq)
                {
                    ui.context.note_row(seq, hash);
                }
            }
            ui.spacer_at(
                "$after",
                Style {
                    height: Length::Px(window.geometry.below(count, window.realized.end)),
                    gap: 0.0,
                    ..Style::default()
                },
            );
        });
        self.set_control(Control::Collection {
            label: self.name_or(options.label, "glassmere-list-items"),
            kind,
            count,
            row_height: options.row_height,
            pages: window.pages,
            offset: window.offset,
            selected,
        });
    }
}

/// What a rows declaration shows: the selected row, the scroll offset, the
/// rows realized, where rows stand and how far a page key moves.
struct Window<'a> {
    selected: Option<crate::ItemId>,
    offset: f32,
    realized: core::ops::Range<usize>,
    geometry: Geometry<'a>,
    pages: Option<(usize, usize)>,
}

/// The rows a list of one row height shows at `offset`, with its overscan.
pub(crate) fn realized_rows(
    len: usize,
    offset: f32,
    options: &VirtualListOptions,
) -> core::ops::Range<usize> {
    let first = (offset / options.row_height).floor() as usize;
    let start = first.saturating_sub(options.overscan).min(len);
    let end = (((offset + options.height) / options.row_height).ceil() as usize)
        .saturating_add(options.overscan)
        .min(len);
    start..end
}

/// Where a declaration's rows stand: all `fixed` high, or as the model's
/// heights say. Without heights the arithmetic is that of one row height.
#[derive(Clone, Copy)]
struct Geometry<'a> {
    fixed: f32,
    heights: Option<&'a RowHeights>,
}

impl Geometry<'_> {
    fn height(&self, index: usize) -> f32 {
        self.heights
            .and_then(|heights| heights.get(index))
            .unwrap_or(self.fixed)
    }

    /// Where row `index` starts.
    fn top(&self, index: usize) -> f32 {
        match self.heights {
            Some(heights) => heights.top(index, self.fixed) as f32,
            None => index as f32 * self.fixed,
        }
    }

    /// The offset nearest to `offset` that shows row `index` in a view
    /// `height` high, from its start when it is taller than that.
    fn revealed(&self, index: usize, offset: f32, height: f32) -> f32 {
        let first = self.top(index);
        let last = first + self.height(index);
        offset.max(last - height).min(first)
    }

    /// The height of `len` rows.
    fn extent(&self, len: usize) -> f64 {
        match self.heights {
            Some(heights) => heights.top(len, self.fixed),
            None => len as f64 * f64::from(self.fixed),
        }
    }

    /// The height of the rows from `end` to the last of `len`.
    fn below(&self, len: usize, end: usize) -> f32 {
        match self.heights {
            Some(heights) => (heights.top(len, self.fixed) - heights.top(end, self.fixed)) as f32,
            None => (len - end) as f32 * self.fixed,
        }
    }

    /// The row `offset` falls in.
    fn row_at(&self, offset: f32) -> usize {
        match self.heights {
            Some(heights) => heights.row_at(f64::from(offset), self.fixed),
            None => (offset / self.fixed).floor() as usize,
        }
    }

    /// One past the last row that starts before `offset`.
    fn rows_before(&self, offset: f32) -> usize {
        match self.heights {
            Some(heights) => {
                let row = heights.row_at(f64::from(offset), self.fixed);
                row + usize::from(heights.top(row, self.fixed) < f64::from(offset))
            }
            None => (offset / self.fixed).ceil() as usize,
        }
    }

    /// The rows a list shows at `offset`, with its overscan.
    fn realized(
        &self,
        len: usize,
        offset: f32,
        options: &VirtualListOptions,
    ) -> core::ops::Range<usize> {
        let start = self
            .row_at(offset)
            .saturating_sub(options.overscan)
            .min(len);
        let end = self
            .rows_before(offset + options.height)
            .saturating_add(options.overscan)
            .min(len);
        start..end
    }

    /// How many rows Page Up and Page Down move from the selected row, when
    /// rows differ in height: to the row a view's height away.
    fn pages(
        &self,
        model: &impl ListModel,
        selected: Option<crate::ItemId>,
        viewport: f32,
    ) -> Option<(usize, usize)> {
        self.heights?;
        let from = selected.and_then(|id| model.index_of(id)).unwrap_or(0);
        let top = self.top(from);
        let up = from.saturating_sub(self.row_at(top - viewport));
        let down = self.row_at(top + viewport).saturating_sub(from);
        Some((up.max(1), down.max(1)))
    }
}
