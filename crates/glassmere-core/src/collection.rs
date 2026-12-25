//! Data models and state for virtual lists, trees and data grids. The
//! application owns the data behind [`ListModel`] and [`GridModel`] and the
//! state a view keeps between frames ([`ListState`], [`GridState`],
//! [`GridColumns`]); the views send [`GridMsg`] and declare only the rows in
//! the viewport.
use crate::collections::{HashMap, HashSet};
use crate::{CoreError, Length, Style};
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use glassmere_scene::{Color, TextAlign};

/// What a grid, list or tree view sends when the user changes it. The
/// application applies it to its [`GridState`] with [`GridState::apply`] in
/// `update`, then calls the model for what changes the data: `sort` on
/// `Sort`, `filter` on `FiltersApplied`, `set_cell` on `Edit` and
/// `set_expanded` on `Expand`.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum GridMsg {
    /// Sort the model by a column. Apply it only where `sort` returned true.
    Sort(usize, SortDirection),
    /// A column's width, in logical pixels.
    ResizeColumn(usize, f32),
    /// The display order of every model column after a move.
    MoveColumn(Vec<usize>),
    /// The filter text of a column changed. The model is not filtered until
    /// `FiltersApplied`, which comes once typing pauses.
    Filter {
        /// Model column index of the field's column.
        column: usize,
        /// What the field holds now, as typed, so it may have spaces around it.
        text: String,
    },
    /// The filter text has settled: the model filters by
    /// [`GridState::applied_filters`].
    FiltersApplied,
    /// A row was chosen.
    Select(ItemId),
    /// Enter was pressed on the selected row, or a row was double-clicked or
    /// tapped twice, after the `Select` of each click. In a grid it comes for a
    /// read-only cell only: an editable one is edited instead. Open the row, or
    /// do what it is for; nothing in the state changes.
    Activate(ItemId),
    /// The selected row is no longer in the model: removed, or filtered
    /// away. The selection is cleared, as [`GridState::apply`] does.
    Deselect,
    /// A cell was edited to `value`; `set_cell` stores it.
    Edit {
        /// The row that was edited.
        row: ItemId,
        /// Model column index of the edited cell.
        column: usize,
        /// What the user entered, in the kind the column's [`CellEditor`] produces.
        value: CellValue,
    },
    /// A tree row was opened or closed; `set_expanded` stores it.
    Expand {
        /// The tree row.
        row: ItemId,
        /// `true` if the user opened the row, `false` if the user closed it.
        open: bool,
    },
    /// A column was hidden from the header menu.
    HideColumn(usize),
    /// Every hidden column shows again.
    ShowAllColumns,
    /// Back to the column layout the application gave the [`GridState`]
    /// before the user first changed it: the model's order and widths,
    /// everything showing, unless the application arranged or froze columns.
    ResetColumns,
    /// How many leading visible columns stay in place while the rest scroll
    /// sideways; `0` unfreezes.
    FreezeColumns(usize),
}

/// Application identity. Independent of a realized widget's short-lived `NodeId`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ItemId(pub u64);

/// Random access to application-owned data. These methods should be O(1).
/// Item IDs must be unique within the model and stable across reorder/filtering.
pub trait ListModel {
    /// The number of rows.
    fn len(&self) -> usize;
    /// Whether the model has no rows.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// The identity of the row at `index`, which must be less than `len`.
    fn item_id(&self, index: usize) -> ItemId;
    /// The current position of the row with this identity, or `None` when the model has no such row.
    fn index_of(&self, id: ItemId) -> Option<usize>;
    /// The text shown for the row at `index`. It is also the row's accessible name.
    fn label(&self, index: usize) -> String;
    /// How deeply row `index` is nested, `0` for a top-level row. A list leaves every row at `0`.
    fn depth(&self, _index: usize) -> usize {
        0
    }
    /// Whether row `index` can be expanded and, if so, whether it is open now: `None` for a row without children, which is the default for every row.
    fn expanded(&self, _index: usize) -> Option<bool> {
        None
    }
    /// The identity of the parent of row `id`, or `None` for a top-level row. Rows of a flat list have no parent.
    fn parent(&self, _id: ItemId) -> Option<ItemId> {
        None
    }
    /// Opens or closes the row `id`, and returns whether anything changed. The default does nothing and returns false, as for a list that has no expandable rows.
    fn set_expanded(&mut self, _id: ItemId, _expanded: bool) -> bool {
        false
    }
    /// The rows whose height differs from
    /// [`VirtualListOptions::row_height`], one entry per row; `None`, the
    /// default, gives every row that height. Keep the index in the model and
    /// patch it where the model changes, as for [`ItemOrder`]. Lists and trees
    /// use it; a grid's rows keep the one height.
    fn row_heights(&self) -> Option<&RowHeights> {
        None
    }
    /// The picture `Ui::tree_view` draws before the text of row `index`, or
    /// `None`, the default, for none. A [`TreeModel`] gives each row the
    /// [`TreeItem::icon`] it was made with.
    fn icon(&self, _index: usize) -> Option<crate::Icon> {
        None
    }
    /// A number that differs whenever anything this model answers for row
    /// `index` does: its label, icon, depth and disclosure, and for a
    /// [`GridModel`] its cells. A counter the model raises with each change
    /// to the row will do, and so will a hash of what the row shows. It has
    /// to differ after the model is loaded again or replaced by another one
    /// in the same place too, so a counter must not start over then.
    ///
    /// With `Some`, [`Ui::virtual_list`](crate::Ui::virtual_list),
    /// [`Ui::tree_view`](crate::Ui::tree_view) and
    /// [`Ui::data_grid`](crate::Ui::data_grid) keep a row they already show
    /// for as long as the number stays the same, and ask the model about it
    /// again only when it moves. Selection, the grid's cell cursor, editing,
    /// the columns and the theme are the widget's own and are followed either
    /// way. A row whose number stays when its content changes keeps showing
    /// the old content. A model at another address is another model, whose
    /// rows are all declared. `None`, the default, declares every row on
    /// every frame. [`TreeModel`] answers with a hash of the row.
    fn row_revision(&self, _index: usize) -> Option<u64> {
        None
    }
}

/// Heights of the rows that are not [`VirtualListOptions::row_height`],
/// indexed by prefix sums so that a row's offset and the row at an offset
/// cost O(log n) however many rows there are. Keep one in a model and return
/// it from [`ListModel::row_heights`]: [`set`](Self::set) patches a row in
/// O(log n), and [`new`](Self::new) rebuilds it in O(n) after rows are
/// inserted, removed or reordered.
#[derive(Clone, Debug, Default)]
pub struct RowHeights {
    rows: Vec<Option<f32>>,
    /// A Fenwick tree over `rows`, one-based: for the span each node covers,
    /// the sum of the heights set and how many are set.
    spans: Vec<(f64, u32)>,
}

impl RowHeights {
    /// One entry per row: `Some(height)` where the row is not the fixed
    /// height. A height under 1, or not finite, counts as `None`.
    pub fn new(rows: impl IntoIterator<Item = Option<f32>>) -> Self {
        let rows: Vec<_> = rows.into_iter().map(Self::valid).collect();
        let mut spans = vec![(0.0, 0); rows.len() + 1];
        for (at, row) in (1..).zip(&rows) {
            if let Some(height) = row {
                spans[at].0 += f64::from(*height);
                spans[at].1 += 1;
            }
            let parent = at + (at & at.wrapping_neg());
            if parent < spans.len() {
                let (sum, count) = spans[at];
                spans[parent].0 += sum;
                spans[parent].1 += count;
            }
        }
        Self { rows, spans }
    }

    /// The number of rows this index covers. For a list or tree it must equal the model's `len`, or the collection reports a misuse.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether the index covers no rows.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The height of row `index`, or `None` for the fixed height.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<f32> {
        self.rows.get(index).copied().flatten()
    }

    /// Patches row `index`, with the limits of [`new`](Self::new). Panics if
    /// `index` is not a row.
    pub fn set(&mut self, index: usize, height: Option<f32>) {
        let height = Self::valid(height);
        let was = core::mem::replace(&mut self.rows[index], height);
        let sum = height.map_or(0.0, f64::from) - was.map_or(0.0, f64::from);
        let count = i32::from(height.is_some()) - i32::from(was.is_some());
        let mut at = index + 1;
        while at < self.spans.len() {
            self.spans[at].0 += sum;
            self.spans[at].1 = self.spans[at].1.wrapping_add_signed(count);
            at += at & at.wrapping_neg();
        }
    }

    fn valid(height: Option<f32>) -> Option<f32> {
        height.filter(|height| height.is_finite() && *height >= 1.0)
    }

    /// Where row `index` starts, with the rows not set `fixed` high; the
    /// total height for `index` at or past the end.
    pub(crate) fn top(&self, index: usize, fixed: f32) -> f64 {
        let index = index.min(self.rows.len());
        let (mut sum, mut count, mut at) = (0.0, 0, index);
        while at > 0 {
            sum += self.spans[at].0;
            count += self.spans[at].1;
            at &= at - 1;
        }
        sum + (index - count as usize) as f64 * f64::from(fixed)
    }

    /// The row that `offset` falls in, or the number of rows when it is past
    /// them.
    pub(crate) fn row_at(&self, offset: f64, fixed: f32) -> usize {
        let len = self.rows.len();
        let (mut row, mut above) = (0, 0.0);
        let mut step = len.checked_ilog2().map_or(0, |bits| 1 << bits);
        while step > 0 {
            let next = row + step;
            if next <= len {
                let (sum, count) = self.spans[next];
                let span = sum + (step - count as usize) as f64 * f64::from(fixed);
                if above + span <= offset {
                    row = next;
                    above += span;
                }
            }
            step >>= 1;
        }
        row
    }
}

/// An indexed order for existing application data. Rebuild only on model changes.
#[derive(Clone, Debug, Default)]
pub struct ItemOrder {
    ids: Vec<ItemId>,
    indices: HashMap<ItemId, usize>,
}

impl ItemOrder {
    /// Builds the order from `ids`, first to last. Fails with [`ModelError::Duplicate`] when an identity occurs twice.
    ///
    /// # Errors
    ///
    /// Returns [`ModelError::Duplicate`] when an identity occurs twice.
    pub fn new(ids: impl IntoIterator<Item = ItemId>) -> Result<Self, ModelError> {
        let ids: Vec<_> = ids.into_iter().collect();
        let mut indices = HashMap::with_capacity(ids.len());
        for (index, id) in ids.iter().copied().enumerate() {
            if indices.insert(id, index).is_some() {
                return Err(ModelError::Duplicate(id));
            }
        }
        Ok(Self { ids, indices })
    }
    /// The identities in order.
    #[must_use]
    pub fn ids(&self) -> &[ItemId] {
        &self.ids
    }
    /// The position of `id` in the order, or `None` when it is not in it.
    #[must_use]
    pub fn index_of(&self, id: ItemId) -> Option<usize> {
        self.indices.get(&id).copied()
    }
}

/// Why a collection model's structure was rejected when it was built.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ModelError {
    /// Two items have this identity.
    Duplicate(ItemId),
    /// An item names this identity as its parent, and no item has it.
    MissingParent(ItemId),
    /// The parents of the items form a loop; this identity is on it.
    Cycle(ItemId),
}
impl core::fmt::Display for ModelError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("invalid collection model: ")?;
        match self {
            Self::Duplicate(id) => write!(f, "two items have the identity {}", id.0),
            Self::MissingParent(id) => {
                write!(f, "an item names the parent {}, and no item has it", id.0)
            }
            Self::Cycle(id) => write!(f, "the parents of the items form a loop through {}", id.0),
        }
    }
}
impl core::error::Error for ModelError {}

/// How a list, tree or grid is named and sized. `height` must be finite and
/// positive, `row_height` finite and at least 1, and `overscan` at most 128;
/// otherwise the collection reports a misuse instead of declaring rows. So does
/// content more than a billion logical pixels taller than `height`. A grid
/// applies the same limits, before it declares anything. A grid whose `height`
/// is smaller than its header, filter and footer rows is not a misuse: its
/// body is then 1 logical pixel high.
#[derive(Clone, Debug)]
#[must_use]
pub struct VirtualListOptions {
    /// The accessible name of the collection, as an assistive technology announces it. Empty (the default) is the built-in name, `Items` in English, which a message catalog translates.
    pub label: String,
    /// The height of the collection in logical pixels. With `fill` set, it is only the height assumed until the collection has been laid out, and it is checked all the same.
    pub height: f32,
    /// The height of a row in logical pixels, for every row the model does not give another height. A grid uses it for its header, filter, body and footer rows.
    pub row_height: f32,
    /// How many rows are declared beyond each edge of the visible range, so that scrolling a little does not reveal rows that are not there yet.
    pub overscan: usize,
    /// Width, colors and text styling. Height, padding and gap are managed by the list.
    pub style: Style,
    /// Fill the room the parent leaves instead of being `height` tall: the
    /// list grows and shrinks with its parent, as a flex child with `grow` 1
    /// and a minimum height of 0 does, and `height` is only what it assumes
    /// until it has been laid out once. The parent needs a height of its own
    /// (a fixed one, or a window-filling column), as the list no longer gives
    /// it one. The list declares as many rows as the window can show, so
    /// resizing it never leaves a gap, and uses the height it was laid out
    /// at for scrolling to a row and for Page Up and Page Down.
    pub fill: bool,
}
impl Default for VirtualListOptions {
    fn default() -> Self {
        Self {
            label: String::new(),
            height: 320.0,
            row_height: 32.0,
            overscan: 2,
            style: Style {
                width: Length::Percent(1.0),
                ..Style::default()
            },
            fill: false,
        }
    }
}

/// What a list or tree keeps between frames: the selected row, a pending
/// request to scroll a row into view or to a scroll offset, and the scroll
/// offset the application last asked for. A grid keeps one as
/// [`GridState::rows`].
#[derive(Clone, Debug, Default)]
pub struct ListState {
    selected: Option<ItemId>,
    reveal: Option<ItemId>,
    /// Counts every `select`, `reveal` and `scroll_to`, so a message-form
    /// list scrolls each time it is asked to, not only when the row or the
    /// offset changes.
    reveals: u32,
    /// The offset of the latest `scroll_to`, or `0.0`.
    pub(crate) offset: f32,
    /// Whether the latest request is a `scroll_to` rather than a row to reveal.
    scrolling: bool,
}
impl ListState {
    /// The identity of the selected row, or `None`.
    #[must_use]
    pub fn selected(&self) -> Option<ItemId> {
        self.selected
    }
    /// Selects the row `id`, or clears the selection with `None`, and scrolls the row into view.
    pub fn select(&mut self, id: Option<ItemId>) {
        self.selected = id;
        self.reveal = id;
        self.scrolling = false;
        self.reveals = self.reveals.wrapping_add(1);
    }
    /// Scrolls the row `id` into view without selecting it.
    pub fn reveal(&mut self, id: ItemId) {
        self.reveal = Some(id);
        self.scrolling = false;
        self.reveals = self.reveals.wrapping_add(1);
    }
    /// Scrolls the collection to `offset` pixels from its top, limited to what
    /// its rows allow. The collection shows this offset when it is first
    /// declared, and again on the declaration after each call. A later call
    /// to [`select`](Self::select) or [`reveal`](Self::reveal) before the
    /// next declaration replaces this request, and the other way round. A
    /// NaN is taken as `0.0`; a negative offset shows the top.
    pub fn scroll_to(&mut self, offset: f32) {
        self.offset = if offset.is_nan() { 0.0 } else { offset };
        self.scrolling = true;
        self.reveals = self.reveals.wrapping_add(1);
    }
    /// Selects `id` as the `request`th request to scroll to a row: the state
    /// of a list whose owner keeps no `ListState`.
    pub(crate) fn select_as(&mut self, id: Option<ItemId>, request: u32) {
        self.select(id);
        self.reveals = request;
    }
    /// What a message-form list scrolls into view, and which request it is.
    pub(crate) fn reveal_target(&self) -> (Option<ItemId>, u32) {
        (self.reveal, self.reveals)
    }
    /// The offset to scroll to when the latest request is a `scroll_to`.
    pub(crate) fn scroll_target(&self) -> Option<f32> {
        self.scrolling.then_some(self.offset)
    }
    /// The offset given to the latest [`scroll_to`](Self::scroll_to), or `0.0`
    /// when there has been none. It is what a collection starts from when it is
    /// first declared. It does not follow scrolling by the user or the
    /// scrolling that [`select`](Self::select) and [`reveal`](Self::reveal) cause.
    #[must_use]
    pub fn scroll_offset(&self) -> f32 {
        self.offset
    }
}

/// Where a message-form list's top row was, to keep it there when the model
/// reorders: the row, how far into it the list was scrolled, and the offset
/// the declaration showed, which tells whether the user scrolled since.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ListAnchor {
    pub item: ItemId,
    pub within: f32,
    pub offset: f32,
    /// Whether another row was the top one before and is still in the model.
    /// Asked for the diagnostics only, and false without them.
    pub pushed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CollectionKind {
    List,
    Tree,
    Grid,
}

/// What the kernel queues for a list, tree or grid from pointer and keyboard
/// input, for its next declaration to turn into selection changes and messages.
#[derive(Clone, Debug)]
pub(crate) enum CollectionInput {
    Select(ItemId),
    Move(isize),
    First,
    Last,
    Activate,
    /// The selected row, activated: what `Activate` becomes when a grid has
    /// seen that its cell is not editable.
    Activated(ItemId),
    /// This row was clicked twice.
    DoubleClick(ItemId),
    /// The selection is not in the model any more.
    Deselect,
    Expand(bool),
    /// Trees: open the selected row, or close it.
    Toggle,
    /// Grids: a press landed on this cell of this row.
    Cell {
        item: ItemId,
        position: usize,
    },
    /// Grids: move the current cell sideways by display positions.
    Column(isize),
    /// Grids: F2 or Space on the current cell.
    Edit,
    /// Grids: text typed while the grid itself has focus.
    Type(String),
    /// Grids: Enter, Tab or Escape while an editor in a cell has focus.
    EditKey {
        key: crate::Key,
        shift: bool,
    },
    /// Grids: scroll the unfrozen columns by physical pixels, right positive.
    ScrollX(f32),
    /// Trees: the disclosure of this row was pressed, to `open`.
    SetExpanded {
        item: ItemId,
        open: bool,
    },
    /// Grids: the filter delay has passed; the filters are to be applied.
    FiltersDue,
    /// Grids: an edit ended with this value, to be stored by the model.
    EditValue {
        item: ItemId,
        column: usize,
        value: CellValue,
    },
}

impl CollectionInput {
    /// Inputs the grid handles itself; the list below it never sees them.
    pub(crate) fn for_grid(&self) -> bool {
        matches!(
            self,
            Self::Cell { .. }
                | Self::Column(_)
                | Self::Edit
                | Self::Type(_)
                | Self::EditKey { .. }
                | Self::ScrollX(_)
        )
    }
}

impl VirtualListOptions {
    /// Fills the room its parent leaves; see [`VirtualListOptions::fill`].
    pub fn filling(mut self) -> Self {
        self.fill = true;
        self
    }

    /// Why rows `extent` high in all cannot be shown with these options, if
    /// they cannot.
    pub(crate) fn check(&self, extent: f64) -> Result<(), &'static str> {
        if !(self.height.is_finite()
            && self.height > 0.0
            && self.row_height.is_finite()
            && self.row_height >= 1.0)
        {
            return Err("virtual lists require finite positive height and row height >= 1");
        }
        if self.overscan > 128 {
            return Err("virtual list overscan must be bounded (<= 128)");
        }
        if extent - f64::from(self.height) > 1_000_000_000.0 {
            return Err("virtual content exceeds supported logical extent");
        }
        Ok(())
    }
}

/// One row of a [`TreeModel`]: its identity, the row it hangs under and the text it shows.
///
/// Build one with [`TreeItem::new`] and [`TreeItem::parent`], or as a literal
/// that ends with `..TreeItem::default()`, so that a later release can add a
/// field without breaking it.
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct TreeItem {
    /// The identity of the row. It must be unique in the tree.
    pub id: ItemId,
    /// The row this one is nested under, or `None` for a top-level row. The parent must be an item of the same tree.
    pub parent: Option<ItemId>,
    /// The text shown for the row.
    pub label: String,
    /// The picture before the text, such as a file's or a folder's.
    /// `None` unless set.
    pub icon: Option<crate::Icon>,
}

impl TreeItem {
    /// A top-level row with the identity `id` and the text `label`.
    pub fn new(id: ItemId, label: impl Into<String>) -> Self {
        Self {
            id,
            parent: None,
            label: label.into(),
            icon: None,
        }
    }

    /// Sets the picture before the row's text.
    pub fn icon(mut self, icon: crate::Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Nests the row under `parent`, which must be an item of the same tree.
    ///
    /// ```
    /// use glassmere_core::{ItemId, TreeItem, TreeModel};
    ///
    /// let tree = TreeModel::new(vec![
    ///     TreeItem::new(ItemId(1), "src"),
    ///     TreeItem::new(ItemId(2), "main.rs").parent(ItemId(1)),
    /// ])
    /// .unwrap();
    /// assert_eq!(tree.item(ItemId(2)).unwrap().parent, Some(ItemId(1)));
    /// ```
    pub fn parent(mut self, parent: ItemId) -> Self {
        self.parent = Some(parent);
        self
    }
}

/// Indexed forest. Structural input is validated once, and the items are kept
/// depth first, an order that opening and closing does not change: the visible
/// rows are the items of it whose ancestors are all open. Opening or closing an
/// item works out only the rows under it. Widget declarations still visit only
/// the viewport range.
pub struct TreeModel {
    /// Every item, depth first, siblings in the order they were given.
    nodes: Vec<TreeNode>,
    /// Where each item is in `nodes`.
    places: HashMap<ItemId, usize>,
    /// Where each visible row is in `nodes`, first row to last, so ascending.
    // A toggle moves the rows after it, 8 bytes each, which is the
    // one cost left that grows with the tree. A Fenwick tree of visible
    // counts over `nodes` has no such move and makes every row lookup
    // O(log n).
    rows: Vec<usize>,
    /// Heights given with `set_row_height`, by item.
    heights: HashMap<ItemId, f32>,
    /// `heights` along the visible order; empty while `heights` is.
    row_heights: RowHeights,
}

struct TreeNode {
    item: TreeItem,
    depth: usize,
    /// How many items are under this one, at any depth. They follow it.
    descendants: usize,
    expanded: bool,
}

/// The items of `nodes` from `at` to before `end` that are not under a closed
/// one of them: the rows that an open item shows under it.
fn rows_in(nodes: &[TreeNode], mut at: usize, end: usize) -> impl Iterator<Item = usize> {
    core::iter::from_fn(move || {
        (at < end).then(|| {
            let node = &nodes[at];
            let here = at;
            at += if node.expanded {
                1
            } else {
                node.descendants + 1
            };
            here
        })
    })
}

impl core::fmt::Debug for TreeModel {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("TreeModel")
            .field("items", &self.nodes.len())
            .finish_non_exhaustive()
    }
}
impl TreeModel {
    /// Builds a tree from `items`, in any order; siblings keep the order they have in `items`. Every row starts closed, so only top-level rows are visible. Fails with [`ModelError`] when an identity is used twice, a parent is missing from the items, or the parents form a cycle.
    ///
    /// # Errors
    ///
    /// Returns a [`ModelError`] when an identity is used twice, a parent is
    /// missing from the items, or the parents form a cycle.
    pub fn new(items: Vec<TreeItem>) -> Result<Self, ModelError> {
        let mut map = HashMap::with_capacity(items.len());
        let mut children: HashMap<_, Vec<_>> = HashMap::new();
        for item in items {
            let id = item.id;
            children.entry(item.parent).or_default().push(id);
            if map.insert(id, item).is_some() {
                return Err(ModelError::Duplicate(id));
            }
        }
        for item in map.values() {
            if let Some(parent) = item.parent
                && !map.contains_key(&parent)
            {
                return Err(ModelError::MissingParent(parent));
            }
        }
        let mut done = HashSet::new();
        for id in map.keys().copied() {
            let mut chain = HashSet::new();
            let mut next = Some(id);
            while let Some(id) = next {
                if done.contains(&id) {
                    break;
                }
                if !chain.insert(id) {
                    return Err(ModelError::Cycle(id));
                }
                next = map[&id].parent;
            }
            done.extend(chain);
        }
        let under = |parent| children.get(&parent).into_iter().flatten().rev();
        let mut stack: Vec<_> = under(None).map(|id| (*id, 0)).collect();
        let mut nodes = Vec::with_capacity(map.len());
        let mut places = HashMap::with_capacity(map.len());
        while let Some((id, depth)) = stack.pop() {
            places.insert(id, nodes.len());
            nodes.extend(map.remove(&id).map(|item| TreeNode {
                item,
                depth,
                descendants: 0,
                expanded: false,
            }));
            stack.extend(under(Some(id)).map(|id| (*id, depth + 1)));
        }
        // An item comes before what is under it, so from the end each one is
        // complete by the time it is added to its parent.
        for at in (0..nodes.len()).rev() {
            if let Some(parent) = nodes[at].item.parent {
                nodes[places[&parent]].descendants += nodes[at].descendants + 1;
            }
        }
        Ok(Self {
            rows: rows_in(&nodes, 0, nodes.len()).collect(),
            nodes,
            places,
            heights: HashMap::new(),
            row_heights: RowHeights::default(),
        })
    }
    /// Marks `id` open or closed and leaves the rows as they were. Returns
    /// where the item is in `nodes` if that changed it.
    fn mark(&mut self, id: ItemId, expanded: bool) -> Option<usize> {
        let at = *self.places.get(&id)?;
        let node = &mut self.nodes[at];
        (node.descendants > 0 && node.expanded != expanded).then(|| {
            node.expanded = expanded;
            at
        })
    }
    /// The item that is row `index`. Panics if `index` is not a row.
    fn row(&self, index: usize) -> &TreeNode {
        &self.nodes[self.rows[index]]
    }
    fn index_heights(&mut self) {
        self.row_heights = RowHeights::new(
            self.rows
                .iter()
                .map(|at| self.heights.get(&self.nodes[*at].item.id).copied()),
        );
    }
    /// The item with this identity, whether or not it is visible now.
    #[must_use]
    pub fn item(&self, id: ItemId) -> Option<&TreeItem> {
        self.places.get(&id).map(|at| &self.nodes[*at].item)
    }
    /// Opens the items in `ids` that have children, and works the visible rows
    /// out once. Restoring k saved open rows with [`ListModel::set_expanded`]
    /// does it k times. Ids the tree does not have, and items without
    /// children, are ignored. Returns whether any row opened.
    pub fn expand_many(&mut self, ids: impl IntoIterator<Item = ItemId>) -> bool {
        let mut changed = false;
        for id in ids {
            changed |= self.mark(id, true).is_some();
        }
        if changed {
            self.rows.clear();
            self.rows.extend(rows_in(&self.nodes, 0, self.nodes.len()));
            if !self.heights.is_empty() {
                self.index_heights();
            }
        }
        changed
    }
    /// Gives an item a height other than [`VirtualListOptions::row_height`],
    /// or `None` to give it back. Heights follow their items as the tree
    /// expands and collapses. Ignored for an id the tree does not have.
    pub fn set_row_height(&mut self, id: ItemId, height: Option<f32>) {
        if !self.places.contains_key(&id) {
            return;
        }
        match height {
            Some(height) => self.heights.insert(id, height),
            None => self.heights.remove(&id),
        };
        if self.heights.is_empty() {
            self.row_heights = RowHeights::default();
        } else if self.row_heights.len() != self.rows.len() {
            self.index_heights();
        } else if let Some(index) = self.index_of(id) {
            self.row_heights.set(index, height);
        }
    }
}
impl ListModel for TreeModel {
    fn len(&self) -> usize {
        self.rows.len()
    }
    fn item_id(&self, index: usize) -> ItemId {
        self.row(index).item.id
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        self.rows.binary_search(self.places.get(&id)?).ok()
    }
    fn label(&self, index: usize) -> String {
        self.row(index).item.label.clone()
    }
    fn icon(&self, index: usize) -> Option<crate::Icon> {
        self.row(index).item.icon.clone()
    }
    fn depth(&self, index: usize) -> usize {
        self.row(index).depth
    }
    fn expanded(&self, index: usize) -> Option<bool> {
        let node = self.row(index);
        (node.descendants > 0).then_some(node.expanded)
    }
    fn parent(&self, id: ItemId) -> Option<ItemId> {
        self.item(id).and_then(|item| item.parent)
    }
    fn set_expanded(&mut self, id: ItemId, expanded: bool) -> bool {
        let Some(at) = self.mark(id, expanded) else {
            return false;
        };
        // An item under a closed one is not a row, and then no row changes.
        if let Ok(row) = self.rows.binary_search(&at) {
            let (under, end) = (row + 1, at + 1 + self.nodes[at].descendants);
            if expanded {
                self.rows
                    .splice(under..under, rows_in(&self.nodes, at + 1, end));
            } else {
                let shown = self.rows[under..].partition_point(|place| *place < end);
                self.rows.drain(under..under + shown);
            }
            if !self.heights.is_empty() {
                self.index_heights();
            }
        }
        true
    }
    fn row_heights(&self) -> Option<&RowHeights> {
        (!self.heights.is_empty()).then_some(&self.row_heights)
    }
    /// A hash of what the row shows, so a tree built again from the same
    /// items keeps its rows too.
    fn row_revision(&self, index: usize) -> Option<u64> {
        use core::hash::{Hash, Hasher};
        let node = self.row(index);
        let mut hasher = crate::collections::StableHasher::new();
        (&node.item.label, node.depth, self.expanded(index)).hash(&mut hasher);
        if let Some(icon) = &node.item.icon {
            let tint = match icon.tint_mode() {
                crate::ImageTint::None => (0, [0; 4]),
                crate::ImageTint::Foreground => (1, [0; 4]),
                crate::ImageTint::Color(color) => (2, [color.0, color.1, color.2, color.3]),
            };
            (icon.image().id(), icon.image().is_smooth(), tint).hash(&mut hasher);
        }
        Some(hasher.finish())
    }
}

/// The order a column is sorted in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDirection {
    /// The header shows an up arrow for it, and sends it for a click on a column that is not sorted ascending. What order it means for the rows is up to the model's `sort`.
    Ascending,
    /// The header shows a down arrow for it, and sends it for a click on a column sorted ascending. What order it means for the rows is up to the model's `sort`.
    Descending,
}
/// What a cell holds, as its editor sees it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum CellValue {
    /// A string, for [`CellEditor::Text`] columns and for any column whose [`GridModel::value`] is not overridden.
    Text(String),
    /// A number, for columns edited with [`CellEditor::Number`].
    Number(f64),
    /// A true or false value, for columns edited with [`CellEditor::Bool`].
    Bool(bool),
    /// An index into the column's choices.
    Choice(usize),
}

/// How the cells of a column are edited in place.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum CellEditor {
    /// A text field; the value is a [`CellValue::Text`].
    Text,
    /// Typed as text; committing parses, clamps and snaps it like a number
    /// input. Boxed because the options carry a whole style; see `number`.
    Number(Box<crate::NumberOptions>),
    /// No editor opens: editing toggles the value.
    Bool,
    /// A pick from this list of choices; the value is a [`CellValue::Choice`] holding the index of the one picked.
    Choice(Vec<String>),
}

impl CellEditor {
    /// A number editor with these options, as [`CellEditor::Number`] holds them.
    #[must_use]
    pub fn number(options: crate::NumberOptions) -> Self {
        Self::Number(Box::new(options))
    }
}

/// How one body cell of a data grid looks, from [`GridModel::cell_style`]. A
/// field left `None` is what the grid draws without it.
///
/// ```
/// use glassmere_core::{CellStyle, TextAlign};
/// use glassmere_scene::Color;
///
/// let loss = CellStyle::default().foreground(Color::rgb(220, 38, 38)).align(TextAlign::End);
/// assert_eq!(loss.align, Some(TextAlign::End));
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct CellStyle {
    /// The colour of the text. A colour below 4.5:1 on what the cell is drawn
    /// on, which on a selected row is the selection's fill, is moved toward
    /// white or black just far enough to be read, as the code editor does for
    /// its syntax colours. `None` is the theme's text colour.
    pub foreground: Option<Color>,
    /// The fill of the cell, over the row's. A translucent one lets the row's
    /// fill show through. On a selected row it is moved half way to the
    /// selection's fill, and on the current cell half way to the cell cursor's,
    /// so that both still show; the accent bar of a selected row is drawn over
    /// it. `None` leaves the row's fill.
    pub background: Option<Color>,
    /// Where the text sits in the cell, instead of the column's
    /// [`GridModel::column_align`], for this cell only.
    pub align: Option<TextAlign>,
}

impl CellStyle {
    /// Sets the colour of the text.
    #[must_use]
    pub fn foreground(mut self, color: Color) -> Self {
        self.foreground = Some(color);
        self
    }

    /// Sets the fill of the cell.
    #[must_use]
    pub fn background(mut self, color: Color) -> Self {
        self.background = Some(color);
        self
    }

    /// Sets where the text sits in the cell.
    #[must_use]
    pub fn align(mut self, align: TextAlign) -> Self {
        self.align = Some(align);
        self
    }
}

/// Describes one column of a [`GridModel`].
#[derive(Clone, Debug)]
#[must_use]
pub struct GridColumn {
    /// The text of the column's header.
    pub label: String,
    /// The default width of the column, in logical pixels. A grid reports a misuse for a width that is not finite and positive. A width the user chose, kept in [`GridColumns`], takes its place, and either is limited to [`GridColumns::MIN_WIDTH`] through [`GridColumns::MAX_WIDTH`].
    pub width: f32,
    /// Whether the header offers sorting by this column, which sends [`GridMsg::Sort`].
    pub sortable: bool,
    /// `None` makes the column read-only.
    pub editor: Option<CellEditor>,
    /// Shows a filter field under the header; see `GridModel::filter`.
    pub filterable: bool,
}

impl GridColumn {
    /// A read-only, unsortable column.
    pub fn new(label: impl Into<String>, width: f32) -> Self {
        Self {
            label: label.into(),
            width,
            sortable: false,
            editor: None,
            filterable: false,
        }
    }

    /// Sets whether the column shows a filter field under the header. What the field filters is up to [`GridModel::filter`].
    pub fn filterable(mut self, filterable: bool) -> Self {
        self.filterable = filterable;
        self
    }

    /// Sets whether the header sorts by this column.
    pub fn sortable(mut self, sortable: bool) -> Self {
        self.sortable = sortable;
        self
    }

    /// Makes the column editable in place, with this editor.
    pub fn editor(mut self, editor: CellEditor) -> Self {
        self.editor = Some(editor);
        self
    }
}

/// The data a grid shows. Its mutating methods are called by the application
/// from `update`, as it applies a [`GridMsg`]; a grid's `view` never calls them.
pub trait GridModel: ListModel {
    /// The columns, in model order. Their number is what the model column indices of [`GridModel::cell`], [`GridMsg`] and [`GridColumns`] range over.
    fn columns(&self) -> &[GridColumn];
    /// The text shown in the cell of model row `row` and model column `column`, both counted from zero.
    fn cell(&self, row: usize, column: usize) -> String;
    /// Called from `update` on [`GridMsg::Sort`]. Return true after actually
    /// changing the application-owned order.
    fn sort(&mut self, column: usize, direction: SortDirection) -> bool;
    /// What an editor starts from. Editable number, bool and choice columns
    /// override this; text columns edit their displayed text.
    fn value(&self, row: usize, column: usize) -> CellValue {
        CellValue::Text(self.cell(row, column))
    }
    /// Called from `update` on [`GridMsg::Edit`]. Report an error to
    /// [`GridState::refuse_edit`], which keeps the editor open and shows it to
    /// the user, so say what is wrong with the value.
    ///
    /// # Errors
    ///
    /// Returns a [`CoreError::Cell`] with the text to show beside the editor
    /// when the value is rejected. The default rejects every edit.
    fn set_cell(&mut self, row: usize, column: usize, value: CellValue) -> Result<(), CoreError> {
        let _ = (row, column, value);
        Err(CoreError::Cell("This grid is read-only.".into()))
    }
    /// Narrows the rows to the ones matching every `(column, text)` pair; an
    /// empty slice shows everything again. The model filters its own data, as
    /// it sorts it, so this works for indexes and remote sources, and item
    /// identities stay stable. Texts arrive trimmed and never empty. Return
    /// true after actually changing the rows. `text_matches` is the usual test.
    /// Called from `update` on [`GridMsg::FiltersApplied`], with
    /// [`GridState::applied_filters`].
    fn filter(&mut self, filters: &[(usize, &str)]) -> bool {
        let _ = filters;
        false
    }
    /// Pinned rows under the body, for totals: the text of each row's cells,
    /// by model column; a missing cell is empty. They stay in view while the
    /// body scrolls, follow the frozen columns and the sideways scroll, and
    /// sit outside the model: they are not sorted, filtered, selected, edited
    /// or copied, and count after the model's rows for assistive technology.
    /// Read at every declaration of the grid, so compute what is costly once.
    fn footer(&self) -> Vec<Vec<String>> {
        Vec::new()
    }
    /// Where the text of model column `column` sits in its cells: in the
    /// header, the body and the footer alike, so that a number column lines
    /// up with its heading and its totals. `End` is the right edge in a
    /// left-to-right window and the left in a right-to-left one. The default,
    /// `TextAlign::Start`, leaves the text where the grid's surroundings put it
    /// (the start edge, unless a style above the grid sets `text_align`). A
    /// sorted header of an `End` column shows its arrow before the label, so
    /// the label stays where it was. Read at every declaration of the grid;
    /// the header and every row kept by [`ListModel::row_revision`] are
    /// declared again when it changes.
    fn column_align(&self, column: usize) -> TextAlign {
        let _ = column;
        TextAlign::Start
    }
    /// How the body cell of model row `row` and model column `column` looks,
    /// beyond what [`column_align`](Self::column_align) says: its text colour,
    /// its fill and, for this cell alone, its alignment. Called for each cell
    /// the grid declares, as [`cell`](Self::cell) is, so the colours follow the
    /// data through sorting and filtering; the default is free.
    ///
    /// A model that answers [`ListModel::row_revision`] has to change the
    /// revision of a row when what this returns for it changes, as it does for
    /// what `cell` returns: a row that keeps its revision is not asked again
    /// and keeps the style it had. Rows are asked only while they are declared
    /// and are not styled while their cell is being edited.
    fn cell_style(&self, row: usize, column: usize) -> CellStyle {
        let _ = (row, column);
        CellStyle::default()
    }
}

/// Whether `cell` contains `filter`, ignoring case: the usual test for
/// `GridModel::filter`.
#[must_use]
pub fn text_matches(cell: &str, filter: &str) -> bool {
    // `to_lowercase` makes a capital sigma that ends a word another letter,
    // and what is typed often ends inside a word of the cell.
    let fold = |text: &str| text.to_lowercase().replace('ς', "σ");
    fold(cell).contains(&fold(filter))
}

/// How long the filter fields wait after the last keystroke before the model
/// filters, so that typing a word filters once.
pub const FILTER_DELAY: core::time::Duration = core::time::Duration::from_millis(200);

/// The filters of a grid: `(model column, text)` pairs, trimmed and non-empty.
pub(crate) type Filters = Vec<(usize, String)>;

/// What a declaration of a message-form grid reports about its filters.
#[derive(Clone, Debug)]
pub(crate) enum FilterNote {
    /// The model has the filters the view wants.
    Applied,
    /// Typed filters, sent once typing pauses.
    Waiting(Filters),
    /// Filters set from code, sent by this declaration.
    Sent(Filters),
}

/// A grid's filter delay, kept by the kernel: the filters it waits on, when
/// they are due, and whether `FiltersApplied` has been queued for them.
#[derive(Clone, Debug)]
pub(crate) struct FilterTimer {
    pub due: core::time::Duration,
    pub filters: Filters,
    pub fired: bool,
}
/// What a grid keeps between frames, which the application holds and changes with [`GridState::apply`]: the row selection, the sort, the column layout and the filter texts. The grid keeps the current cell and the sideways scroll itself, in its node.
#[derive(Clone, Debug, Default)]
pub struct GridState {
    /// The selection of the rows and their scroll offset; see [`ListState`].
    pub rows: ListState,
    /// The column and direction last applied from [`GridMsg::Sort`], which the header shows as the sort indicator. It does not sort anything by itself; the model's `sort` does.
    pub sort: Option<(usize, SortDirection)>,
    /// What the user did to the columns.
    pub columns: GridColumns,
    /// Text of the filter fields by model column. Changing it from code
    /// filters at the next declaration, without the typing delay.
    pub filters: alloc::collections::BTreeMap<usize, String>,
    /// What the model was last asked to filter by.
    pub(crate) applied_filters: Vec<(usize, String)>,
    /// The last refused edit, and how many there have been, so that the
    /// grid answers each once.
    pub(crate) refusal: Option<(ItemId, usize, String)>,
    pub(crate) refusals: u64,
    /// The columns as the application set them up, before the first message
    /// that changed them: what `ResetColumns` goes back to.
    pub(crate) initial_columns: Option<GridColumns>,
}

/// What the kernel keeps for a grid declared with `data_grid`: the state
/// its view would otherwise change in the application's `GridState`.
#[derive(Default)]
pub(crate) struct GridNode {
    /// Model column of the current cell; its row is the selected row.
    pub cursor: usize,
    /// How far the unfrozen columns are scrolled, from the start side.
    pub scroll_x: f32,
    /// What only a grid understands, waiting for the next declaration.
    pub inbox: Vec<CollectionInput>,
    pub edit: Option<NodeEdit>,
    /// The editor's row was not declared when the editor was to take the
    /// keyboard: the next declaration gives it.
    pub focus_editor: bool,
    /// The next declaration gives the keyboard back to the rows.
    pub refocus: bool,
    /// The edit ended after its editor was declared, which the next
    /// declaration takes away.
    pub closing: bool,
    /// The selected row as the last declaration showed it.
    pub shown: Option<ItemId>,
    /// Whether the editor of the current cell takes text.
    pub takes_text: bool,
    /// How many refused edits of the state this grid has answered.
    pub refusals_seen: u64,
}

/// A cell being edited in place, in a [`GridNode`].
pub(crate) struct NodeEdit {
    pub item: ItemId,
    pub column: usize,
    /// Draft of a text or number editor.
    pub text: String,
    /// Draft of a choice editor.
    pub choice: usize,
    pub error: Option<String>,
    /// The editor has had keyboard focus, so losing it means leaving the cell.
    pub focused: bool,
    /// What the drafts started from: committing them unchanged sends nothing.
    pub start_text: String,
    pub start_choice: usize,
    /// The cell's value when the edit began. A committed edit stays open
    /// until the model's value differs from it.
    pub original: CellValue,
    /// Set once the value was sent: what to do when the model has taken it.
    pub waiting: Option<After>,
}

/// What follows an edit that ended.
#[derive(Clone, Copy, Debug)]
pub(crate) enum After {
    Nothing,
    /// Enter: the selection moves by this many rows.
    Row(isize),
    /// Tab: the cursor moves by this many columns.
    Column(isize),
    /// A choice was picked: the keyboard goes back to the rows.
    Refocus,
}

impl GridState {
    /// Applies a message the grid sent. The application calls the model's
    /// method for it as well (see [`GridMsg`]).
    pub fn apply(&mut self, message: &GridMsg) {
        if matches!(
            message,
            GridMsg::ResizeColumn(..)
                | GridMsg::MoveColumn(_)
                | GridMsg::HideColumn(_)
                | GridMsg::ShowAllColumns
                | GridMsg::ResetColumns
                | GridMsg::FreezeColumns(_)
        ) && self.initial_columns.is_none()
        {
            self.initial_columns = Some(self.columns.clone());
        }
        match message {
            GridMsg::Sort(column, direction) => self.sort = Some((*column, *direction)),
            GridMsg::ResizeColumn(column, width) => self.columns.set_width(*column, *width),
            GridMsg::MoveColumn(order) => self.columns.order.clone_from(order),
            GridMsg::Filter { column, text } => {
                self.filters.insert(*column, text.clone());
            }
            GridMsg::FiltersApplied => self.applied_filters = self.wanted_filters(),
            GridMsg::Select(id) => self.rows.select(Some(*id)),
            GridMsg::Deselect => self.rows.select(None),
            GridMsg::HideColumn(column) => {
                self.columns.hidden.insert(*column);
            }
            GridMsg::ShowAllColumns => self.columns.show_all(),
            GridMsg::ResetColumns => {
                if let Some(initial) = &self.initial_columns {
                    self.columns.clone_from(initial);
                }
            }
            GridMsg::FreezeColumns(count) => self.columns.frozen = *count,
            // The application's model call is all these change.
            GridMsg::Edit { .. } | GridMsg::Expand { .. } | GridMsg::Activate(_) => {}
        }
    }

    /// Reports that the model refused the value of `GridMsg::Edit` for this
    /// cell: call it from `update` when `set_cell` returned an error. The
    /// grid keeps the editor open, shows `message` and lets Enter try again.
    pub fn refuse_edit(&mut self, row: ItemId, column: usize, message: impl Into<String>) {
        self.refusals += 1;
        self.refusal = Some((row, column, message.into()));
    }

    /// The filters the model should have: trimmed, and without empty texts.
    pub(crate) fn wanted_filters(&self) -> Vec<(usize, String)> {
        self.filters
            .iter()
            .map(|(column, text)| (*column, text.trim().to_owned()))
            .filter(|(_, text)| !text.is_empty())
            .collect()
    }

    /// The filters last applied by `FiltersApplied`, as the `(column, text)`
    /// pairs `GridModel::filter` takes.
    #[must_use]
    pub fn applied_filters(&self) -> &[(usize, String)] {
        &self.applied_filters
    }
}

/// A grid's column layout as the user arranged it: the model describes the
/// data and its default widths, this holds the order, the widths and what is
/// hidden. It is plain data, so it can be kept with the rest of a workspace,
/// and two grids over one model can differ.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GridColumns {
    /// Model column indices in display order. Columns of the model that are
    /// missing here follow in model order; indices the model no longer has
    /// are ignored.
    pub order: Vec<usize>,
    /// Widths the user chose, by model column index.
    pub widths: alloc::collections::BTreeMap<usize, f32>,
    /// Hidden model column indices.
    pub hidden: alloc::collections::BTreeSet<usize>,
    /// How many of the leading visible columns stay in place while the rest
    /// scroll sideways.
    pub frozen: usize,
}

impl GridColumns {
    /// The narrowest a column can be, in logical pixels.
    pub const MIN_WIDTH: f32 = 40.0;
    /// The widest a column can be, in logical pixels.
    pub const MAX_WIDTH: f32 = 2000.0;

    /// All `count` model columns in display order, hidden ones included.
    #[must_use]
    pub fn arranged(&self, count: usize) -> Vec<usize> {
        let mut taken = vec![false; count];
        self.order
            .iter()
            .copied()
            .chain(0..count)
            .filter(|&column| column < count && !core::mem::replace(&mut taken[column], true))
            .collect()
    }

    /// The columns on screen, in display order. Never empty for a model with
    /// columns: hiding the last one is refused by `hide`, and a state that
    /// hides everything anyway shows the first.
    #[must_use]
    pub fn visible(&self, count: usize) -> Vec<usize> {
        let arranged = self.arranged(count);
        let visible: Vec<usize> = arranged
            .iter()
            .copied()
            .filter(|column| !self.hidden.contains(column))
            .collect();
        if visible.is_empty() {
            arranged.into_iter().take(1).collect()
        } else {
            visible
        }
    }

    /// The width of model column `column` in logical pixels: the width the user set, or `default` when there is none, limited to [`MIN_WIDTH`](Self::MIN_WIDTH) through [`MAX_WIDTH`](Self::MAX_WIDTH).
    #[must_use]
    pub fn width(&self, column: usize, default: f32) -> f32 {
        self.widths
            .get(&column)
            .copied()
            // A layout read back from storage can hold what `set_width` refuses.
            .filter(|width| !width.is_nan())
            .unwrap_or(default)
            .clamp(Self::MIN_WIDTH, Self::MAX_WIDTH)
    }

    /// Sets the width of model column `column`, limited to [`MIN_WIDTH`](Self::MIN_WIDTH) through [`MAX_WIDTH`](Self::MAX_WIDTH). A width that is not finite is ignored.
    pub fn set_width(&mut self, column: usize, width: f32) {
        if width.is_finite() {
            self.widths
                .insert(column, width.clamp(Self::MIN_WIDTH, Self::MAX_WIDTH));
        }
    }

    /// Moves `column` so that it stands where `before` stands now; `None`
    /// moves it to the end.
    pub fn move_before(&mut self, count: usize, column: usize, before: Option<usize>) {
        let mut arranged = self.arranged(count);
        if column >= count || before == Some(column) {
            return;
        }
        arranged.retain(|other| *other != column);
        let at = before
            .and_then(|before| arranged.iter().position(|other| *other == before))
            .unwrap_or(arranged.len());
        arranged.insert(at, column);
        self.order = arranged;
    }

    /// Moves `column` past its visible neighbour: `-1` toward the start,
    /// `1` toward the end. Returns whether it moved.
    pub fn shift(&mut self, count: usize, column: usize, by: isize) -> bool {
        let visible = self.visible(count);
        let Some(at) = visible.iter().position(|other| *other == column) else {
            return false;
        };
        let Some(target) = at
            .checked_add_signed(by)
            .filter(|target| *target < visible.len())
        else {
            return false;
        };
        // Toward the end the column lands after its neighbour, which is
        // before the neighbour's own successor.
        let before = if by < 0 {
            Some(visible[target])
        } else {
            visible.get(target + 1).copied()
        };
        self.move_before(count, column, before);
        true
    }

    /// Hides a column unless it is the last one showing.
    pub fn hide(&mut self, count: usize, column: usize) -> bool {
        let visible = self.visible(count);
        if visible.len() < 2 || !visible.contains(&column) {
            return false;
        }
        self.hidden.insert(column)
    }

    /// Shows every hidden column again.
    pub fn show_all(&mut self) {
        self.hidden.clear();
    }

    /// Back to the model's order and widths, with everything showing.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::RowHeights;

    /// What `RowHeights` answers, found by walking the rows.
    fn check(heights: &RowHeights, fixed: f32) {
        let mut top = 0.0;
        for index in 0..heights.len() {
            assert_eq!(heights.top(index, fixed), top, "top of row {index}");
            let height = f64::from(heights.get(index).unwrap_or(fixed));
            for offset in [top, top + height / 2.0, top + height - 0.25] {
                assert_eq!(heights.row_at(offset, fixed), index, "row at {offset}");
            }
            top += height;
        }
        assert_eq!(heights.top(heights.len(), fixed), top);
        assert_eq!(heights.top(heights.len() + 5, fixed), top);
        assert_eq!(heights.row_at(top, fixed), heights.len());
        assert_eq!(heights.row_at(top + 1000.0, fixed), heights.len());
        assert_eq!(heights.row_at(-1.0, fixed), 0);
    }

    #[test]
    fn prefix_sums_match_a_walk_after_building_and_patching() {
        for len in [0, 1, 2, 3, 7, 8, 9, 100, 129] {
            let mut heights = RowHeights::new((0..len).map(|row| match row % 5 {
                1 => Some(48.0),
                3 => Some(17.5),
                _ => None,
            }));
            for fixed in [1.0, 30.0, 32.5] {
                check(&heights, fixed);
            }
            for row in (0..len).step_by(3) {
                heights.set(row, if row % 2 == 0 { Some(64.0) } else { None });
                check(&heights, 30.0);
            }
        }
    }

    #[test]
    fn invalid_heights_count_as_unset() {
        let heights = RowHeights::new([Some(0.5), Some(f32::NAN), Some(f32::INFINITY), Some(2.0)]);
        assert_eq!(
            [0, 1, 2, 3].map(|row| heights.get(row)),
            [None, None, None, Some(2.0)]
        );
        assert_eq!(heights.top(4, 10.0), 32.0);
    }
}
