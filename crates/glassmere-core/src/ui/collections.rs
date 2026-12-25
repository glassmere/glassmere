//! The collection builders on `Ui`. The list and tree builders are here; the
//! rest is in the child modules:
//!
//! - `grid`: the data grid builder.
//! - `rows`: the rows a collection declares, and their geometry.
//! - `navigation`: keyboard navigation and the rows' handler.
//! - `editing`: cell editing in a data grid.
//! - `columns`: column order, the column plan and a line of cells.

use super::*;
use super::{DragSourceBuilder, DropTargetBuilder};
// Needed where `core` lacks the method (the MSRV); unused where `core` has it.
#[cfg(not(feature = "std"))]
#[allow(
    unused_imports,
    reason = "newer compilers have these float methods in `core`; older ones, down to the MSRV, need the trait"
)]
use crate::float::FloatExt as _;
use crate::{
    GridMsg, Length, ListModel, ListState, VirtualListOptions, collection::CollectionKind,
};
use alloc::format;
use alloc::rc::Rc;

mod columns;
mod editing;
mod grid;
mod navigation;
mod rows;

use columns::*;
use editing::*;
pub(crate) use grid::is_grid_cell;
use navigation::*;
pub(crate) use rows::realized_rows;

impl<Msg: 'static> Ui<'_, Msg> {
    /// A list whose selection is sent as [`GridMsg::Select`], Enter or a double
    /// click on a row as [`GridMsg::Activate`], and a selection the model lost as
    /// [`GridMsg::Deselect`]. The list keeps no state of its own that its view
    /// changes.
    ///
    /// # Panics
    ///
    /// In a debug build, if `options` is out of range as
    /// [`VirtualListOptions`] says, or the model's [`ListModel::row_heights`]
    /// has not one entry per row. A release build leaves the list out and
    /// reports a [`DiagnosticKind::Misuse`](crate::DiagnosticKind::Misuse)
    /// diagnostic.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_core::{GridMsg, ItemId, ListState, TreeItem, TreeModel, VirtualListOptions};
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # #[derive(Clone)]
    /// # enum Msg { Rows(GridMsg) }
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| ui.map(|_: Msg| (), |ui| {
    /// let model = TreeModel::new(vec![
    ///     TreeItem::new(ItemId(1), "Inbox"),
    ///     TreeItem::new(ItemId(2), "Sent"),
    /// ]).unwrap();
    /// let state = ListState::default();
    /// ui.virtual_list(&model, &state, VirtualListOptions::default(), Msg::Rows);
    /// # }));
    /// ```
    #[track_caller]
    pub fn virtual_list(
        &mut self,
        model: &impl ListModel,
        state: &ListState,
        options: VirtualListOptions,
        on: impl Fn(GridMsg) -> Msg + 'static,
    ) {
        let key = self.next_key();
        // The row reads nothing but the model, so one the model says is
        // unchanged can be kept.
        let (kind, seen) = (CollectionKind::List, Some(0));
        self.collection(
            key,
            model,
            state,
            options,
            on,
            kind,
            seen,
            |ui, model, index, _| {
                ui.label_at(
                    "label",
                    model.label(index),
                    Style {
                        width: Length::Percent(1.0),
                        padding: 6.0,
                        ..Style::default()
                    },
                );
            },
        );
    }

    /// [`virtual_list`](Self::virtual_list) with the content of a row
    /// declared by `row`, from the model, the row's index and whether it is
    /// selected. The row's key is up to the closure.
    ///
    /// # Panics
    ///
    /// As [`virtual_list`](Self::virtual_list) does.
    #[track_caller]
    pub fn virtual_list_with<M: ListModel>(
        &mut self,
        model: &M,
        state: &ListState,
        options: VirtualListOptions,
        on: impl Fn(GridMsg) -> Msg + 'static,
        row: impl FnMut(&mut Ui<'_, Msg>, &M, usize, bool),
    ) {
        let key = self.next_key();
        // ponytail: a closure of the application's can read anything, so its
        // rows are declared every frame; `Ui::memo` inside it is what skips.
        self.collection(
            key,
            model,
            state,
            options,
            on,
            CollectionKind::List,
            None,
            row,
        );
    }

    /// The rows of a command palette: the commands at `matches`, indices
    /// into its commands in order, as a list that declares only the rows in
    /// view and shows `highlighted` as its selected row. `row` declares the
    /// content of one, from the command's index and whether it is
    /// highlighted. `search` is another number for each search, whose first
    /// match is scrolled to even if it was the highlighted one. The list takes no input of its own: the query field keeps
    /// the keyboard, and the widget in a row the pointer.
    pub(super) fn command_rows(
        &mut self,
        matches: &[usize],
        (highlighted, search): (Option<usize>, u32),
        mut options: VirtualListOptions,
        mut row: impl FnMut(&mut Ui<'_, Msg>, usize, bool),
    ) {
        let mut state = ListState::default();
        let selected = highlighted.map(|command| crate::ItemId(command as u64));
        state.select_as(selected, search);
        options.style.focusable = false;
        self.rows(
            WidgetKey::named("matches"),
            &Matches(matches),
            &state,
            options,
            CollectionKind::List,
            None,
            |_, _| None,
            |ui, model, index, highlighted| row(ui, model.0[index], highlighted),
        );
    }

    /// A list or a tree: its rows, then its handler. `seen` is what `row`
    /// reads apart from the model, as [`Ui::rows`] takes it for each row.
    #[expect(clippy::too_many_arguments, reason = "one declaration, four callers")]
    fn collection<M: ListModel>(
        &mut self,
        key: WidgetKey,
        model: &M,
        state: &ListState,
        options: VirtualListOptions,
        on: impl Fn(GridMsg) -> Msg + 'static,
        kind: CollectionKind,
        seen: Option<u64>,
        row: impl FnMut(&mut Ui<'_, Msg>, &M, usize, bool),
    ) {
        let on: Rc<dyn Fn(GridMsg) -> Msg> = Rc::new(on);
        let nav = self.rows(key, model, state, options, kind, None, |_, _| seen, row);
        self.set_handler(rows_handler(on, nav));
    }

    /// A tree whose selection and disclosure, by pointer or keyboard, are sent
    /// as [`GridMsg::Select`] and [`GridMsg::Expand`], with the activation and
    /// the lost selection of [`virtual_list`](Self::virtual_list).
    ///
    /// # Panics
    ///
    /// As [`virtual_list`](Self::virtual_list) does.
    #[track_caller]
    pub fn tree_view(
        &mut self,
        model: &impl ListModel,
        state: &ListState,
        options: VirtualListOptions,
        on: impl Fn(GridMsg) -> Msg + 'static,
    ) {
        let key = self.next_key();
        // Besides the model the row reads the window's direction, and a
        // change of that forgets every row's hash.
        let (kind, seen) = (CollectionKind::Tree, Some(0));
        self.collection(
            key,
            model,
            state,
            options,
            on,
            kind,
            seen,
            |ui, model, index, _| {
                // A file has no mark, so one at the top level starts where a
                // folder's mark does rather than under a folder's name.
                let prefix = match model.expanded(index) {
                    Some(true) => Some("▾"),
                    Some(false) => Some(super::controls::forward_mark(ui.context.direction())),
                    None => None,
                };
                let Some(icon) = model.icon(index) else {
                    let label = model.label(index);
                    ui.label_at(
                        "label",
                        match prefix {
                            Some(prefix) => format!("{prefix}  {label}"),
                            None => label,
                        },
                        Style {
                            width: Length::Percent(1.0),
                            padding: 6.0,
                            ..Style::default()
                        },
                    );
                    return;
                };
                // The mark, the picture, then the text, which still names the
                // row: the picture is left out of the accessibility tree.
                ui.row_at(
                    "$icon-row",
                    Style {
                        width: Length::Percent(1.0),
                        gap: 0.0,
                        align_items: crate::Align::Center,
                        ..Style::default()
                    },
                    |ui| {
                        if let Some(prefix) = prefix {
                            ui.label_at(
                                "mark",
                                format!("{prefix}  "),
                                Style {
                                    padding: 6.0,
                                    ..Style::default()
                                },
                            );
                        } else {
                            // The mark's padding: the picture starts where a
                            // folder's mark is drawn.
                            ui.spacer_at(
                                "mark",
                                Style {
                                    width: Length::Px(6.0),
                                    ..Style::default()
                                },
                            );
                        }
                        ui.image(
                            icon.image(),
                            crate::ImageOptions::default()
                                .tint(icon.tint_mode())
                                .style(Style {
                                    width: Length::Px(crate::ui::ICON),
                                    height: Length::Px(crate::ui::ICON),
                                    shrink: 0.0,
                                    ..Style::default()
                                }),
                        );
                        ui.label_at(
                            "label",
                            model.label(index),
                            Style {
                                grow: 1.0,
                                padding: 6.0,
                                ..Style::default()
                            },
                        );
                    },
                );
            },
        );
    }

    /// [`tree_view`](Self::tree_view) with the content of a row
    /// declared by `row`, after the indent; the disclosure mark is the
    /// closure's to draw.
    ///
    /// # Panics
    ///
    /// As [`virtual_list`](Self::virtual_list) does.
    #[track_caller]
    pub fn tree_view_with<M: ListModel>(
        &mut self,
        model: &M,
        state: &ListState,
        options: VirtualListOptions,
        on: impl Fn(GridMsg) -> Msg + 'static,
        row: impl FnMut(&mut Ui<'_, Msg>, &M, usize, bool),
    ) {
        let key = self.next_key();
        self.collection(
            key,
            model,
            state,
            options,
            on,
            CollectionKind::Tree,
            None,
            row,
        );
    }
}

/// The commands a palette shows, by their indices. A row is the command, so
/// that what typing filters out leaves the others where they were.
struct Matches<'a>(&'a [usize]);

impl ListModel for Matches<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn item_id(&self, index: usize) -> crate::ItemId {
        crate::ItemId(self.0[index] as u64)
    }

    fn index_of(&self, id: crate::ItemId) -> Option<usize> {
        let command = usize::try_from(id.0).ok()?;
        self.0.binary_search(&command).ok()
    }

    // The button in the row is named; two nodes of one name are one too many.
    fn label(&self, _index: usize) -> alloc::string::String {
        alloc::string::String::new()
    }
}
