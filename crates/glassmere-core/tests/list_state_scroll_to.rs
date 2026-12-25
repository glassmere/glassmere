//! Pins `ListState::scroll_to` and `ListState::scroll_offset`: a collection
//! starts at the offset the application set before its first declaration,
//! moves to it on the declaration after each later call, and leaves the
//! user's scrolling alone otherwise. Also pins that the same holds for the
//! rows of a grid and a tree.

mod support;

use glassmere_core::app::Action as Message;
use glassmere_core::{
    Action, GridColumn, GridModel, GridState, ItemId, Length, ListModel, ListState, SortDirection,
    Style, Ui, VirtualListOptions,
};
use glassmere_scene::Size;
use support::Driven;

const ROOT: Size = Size::new(500.0, 500.0);

struct Rows {
    count: usize,
    list: ListState,
    grid: GridState,
    columns: Vec<GridColumn>,
}
impl ListModel for Rows {
    fn len(&self) -> usize {
        self.count
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        ((id.0 as usize) < self.count).then_some(id.0 as usize)
    }
    fn label(&self, index: usize) -> String {
        format!("Row {index}")
    }
}
impl GridModel for Rows {
    fn columns(&self) -> &[GridColumn] {
        &self.columns
    }
    fn cell(&self, row: usize, column: usize) -> String {
        format!("{row} / {column}")
    }
    fn sort(&mut self, _: usize, _: SortDirection) -> bool {
        false
    }
}

fn rows(count: usize) -> Rows {
    Rows {
        count,
        list: ListState::default(),
        grid: GridState::default(),
        columns: vec![GridColumn {
            label: "ID".into(),
            width: 120.0,
            sortable: false,
            editor: None,
            filterable: false,
        }],
    }
}

fn options() -> VirtualListOptions {
    VirtualListOptions {
        height: 300.0,
        row_height: 30.0,
        ..Default::default()
    }
}

fn list_view(state: &Rows, ui: &mut Ui<'_, Message<Rows>>) {
    ui.keyed("list", |ui| {
        ui.virtual_list(state, &state.list, options(), |_| {
            support::act(|_: &mut Rows| {})
        });
    });
}

fn grid_view(state: &Rows, ui: &mut Ui<'_, Message<Rows>>) {
    ui.keyed("grid", |ui| {
        ui.data_grid(state, &state.grid, options(), |_| {
            support::act(|_: &mut Rows| {})
        });
    });
}

fn offset(driven: &Driven<Rows>, path: &[&str]) -> f32 {
    let node = driven.context.find(path).unwrap();
    driven.context.node(node).unwrap().scroll.unwrap().offset
}

/// Before any call the state reports `0.0`; after `scroll_to` it reports the
/// offset given, a NaN as `0.0`, and the user scrolling does not change it.
#[test]
fn scroll_offset_reports_the_last_scroll_to() {
    let mut state = ListState::default();
    assert_eq!(state.scroll_offset(), 0.0);
    state.scroll_to(120.0);
    assert_eq!(state.scroll_offset(), 120.0);
    state.scroll_to(f32::NAN);
    assert_eq!(state.scroll_offset(), 0.0);
    state.select(Some(ItemId(3)));
    state.reveal(ItemId(4));
    assert_eq!(state.scroll_offset(), 0.0);

    let mut driven = Driven::new(ROOT, rows(1000), list_view);
    driven.state_mut().list.scroll_to(600.0);
    driven.frame();
    let owner = driven.context.find(&["list"]).unwrap();
    driven.context.action(owner, Action::ScrollTo(900.0));
    driven.frame();
    assert_eq!(offset(&driven, &["list"]), 900.0);
    assert_eq!(driven.state().list.scroll_offset(), 600.0);
}

/// A list declared for the first time shows the offset set before.
#[test]
fn a_list_starts_at_the_offset_it_was_given() {
    let mut state = rows(1000);
    state.list.scroll_to(900.0);
    let driven = Driven::new(ROOT, state, list_view);
    assert_eq!(offset(&driven, &["list"]), 900.0);
    assert!(driven.context.find(&["list", "item-30"]).is_some());
    assert!(driven.context.find(&["list", "item-0"]).is_none());
}

/// A call after the first declaration moves the list on the next one, also to
/// an offset it was scrolled away from or is already at, and nothing moves it
/// back while the application makes no call.
#[test]
fn scroll_to_moves_a_list_that_is_showing() {
    let mut driven = Driven::new(ROOT, rows(1000), list_view);
    assert_eq!(offset(&driven, &["list"]), 0.0);
    driven.state_mut().list.scroll_to(300.0);
    driven.frame();
    assert_eq!(offset(&driven, &["list"]), 300.0);
    assert!(driven.context.find(&["list", "item-10"]).is_some());

    // The user scrolls; further frames leave that alone.
    let owner = driven.context.find(&["list"]).unwrap();
    driven.context.action(owner, Action::ScrollTo(1500.0));
    driven.frame();
    driven.frame();
    assert_eq!(offset(&driven, &["list"]), 1500.0);

    // The same offset again is a new request.
    driven.state_mut().list.scroll_to(300.0);
    driven.frame();
    assert_eq!(offset(&driven, &["list"]), 300.0);

    // Limited to what the rows allow: 1000 rows of 30 in a height of 300.
    driven.state_mut().list.scroll_to(1.0e9);
    driven.frame();
    assert_eq!(offset(&driven, &["list"]), 29_700.0);
    driven.state_mut().list.scroll_to(-50.0);
    driven.frame();
    assert_eq!(offset(&driven, &["list"]), 0.0);
}

/// The latest request wins: a `reveal` after a `scroll_to` scrolls to the row.
#[test]
fn the_latest_request_wins() {
    let mut driven = Driven::new(ROOT, rows(1000), list_view);
    driven.state_mut().list.scroll_to(3000.0);
    driven.state_mut().list.reveal(ItemId(5));
    driven.frame();
    assert_eq!(offset(&driven, &["list"]), 0.0);
    driven.state_mut().list.reveal(ItemId(500));
    driven.state_mut().list.scroll_to(600.0);
    driven.frame();
    assert_eq!(offset(&driven, &["list"]), 600.0);
}

/// The rows of a grid are a list state too.
#[test]
fn a_grid_follows_scroll_to_of_its_rows() {
    let mut state = rows(1000);
    state.grid.rows.scroll_to(900.0);
    let mut driven = Driven::new(ROOT, state, grid_view);
    assert_eq!(offset(&driven, &["grid", "$rows"]), 900.0);
    driven.state_mut().grid.rows.scroll_to(60.0);
    driven.frame();
    assert_eq!(offset(&driven, &["grid", "$rows"]), 60.0);
}

struct Nodes {
    list: ListState,
}
struct Flat(usize);
impl ListModel for Flat {
    fn len(&self) -> usize {
        self.0
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        ((id.0 as usize) < self.0).then_some(id.0 as usize)
    }
    fn label(&self, index: usize) -> String {
        format!("Node {index}")
    }
}
/// The rows of a tree are a list state too.
#[test]
fn a_tree_follows_scroll_to_of_its_rows() {
    let view = |state: &Nodes, ui: &mut Ui<'_, Message<Nodes>>| {
        ui.keyed("tree", |ui| {
            ui.tree_view(&Flat(1000), &state.list, options(), |_| {
                support::act(|_: &mut Nodes| {})
            });
        });
    };
    let mut list = ListState::default();
    list.scroll_to(900.0);
    let mut driven = Driven::new(ROOT, Nodes { list }, view);
    let node = driven.context.find(&["tree"]).unwrap();
    assert_eq!(
        driven.context.node(node).unwrap().scroll.unwrap().offset,
        900.0
    );
    driven.state_mut().list.scroll_to(60.0);
    driven.frame();
    assert_eq!(
        driven.context.node(node).unwrap().scroll.unwrap().offset,
        60.0
    );
}

/// A selection the application starts with is in view in the first frame, and
/// is not a request that the user's first scroll is undone by.
#[test]
fn a_selection_from_the_start_is_in_view_at_once_and_the_first_scroll_stays() {
    type View = fn(&Rows, &mut Ui<'_, Message<Rows>>);
    for (view, path) in [
        (list_view as View, &["list"][..]),
        (grid_view, &["grid", "$rows"]),
    ] {
        for (selected, first) in [(0, 0.0), (500, 501.0 * 30.0 - 300.0)] {
            let mut state = rows(1000);
            state.list.select(Some(ItemId(selected)));
            state.grid.rows.select(Some(ItemId(selected)));
            let mut driven = Driven::new(ROOT, state, view);
            let start = offset(&driven, path);
            let rows = driven.context.find(path).unwrap();
            if path.len() == 1 {
                assert_eq!(start, first, "{path:?} {selected}");
            } else {
                // The grid rows are shorter than the list, by the header.
                let height = driven.context.node(rows).unwrap().bounds.height;
                let row = selected as f32 * 30.0;
                assert!(
                    start <= row && row + 30.0 <= start + height,
                    "row {selected} is out of rows {height} high at {start}"
                );
            }
            driven.context.action(rows, Action::ScrollTo(6000.0));
            driven.frame();
            assert_eq!(offset(&driven, path), 6000.0, "{path:?} {selected}");
            // A request made after that is honoured.
            driven.state_mut().list.select(Some(ItemId(3)));
            driven.state_mut().grid.rows.select(Some(ItemId(3)));
            driven.frame();
            assert_eq!(offset(&driven, path), 90.0, "{path:?} {selected}");
        }
    }
}

/// So is one in a list that fills its parent, taller or shorter than the
/// height it assumes, once it knows its own: in the frame it asks for, not at
/// the user's first scroll.
#[test]
fn a_filling_list_settles_on_its_selection_before_the_user_scrolls() {
    for (height, selected) in [(450.0, 0), (450.0, 500), (150.0, 0), (150.0, 500)] {
        let mut state = rows(1000);
        state.list.select(Some(ItemId(selected)));
        let mut driven = Driven::new(ROOT, state, move |state: &Rows, ui| {
            let page = Style::default().height(Length::Px(height));
            ui.keyed("page", |ui| {
                ui.column(page, |ui| {
                    ui.keyed("list", |ui| {
                        ui.virtual_list(state, &state.list, options().filling(), |_| {
                            support::act(|_: &mut Rows| {})
                        });
                    });
                });
            });
        });
        driven.frame();
        let path = ["page", "list"];
        let list = driven.context.find(&path).unwrap();
        assert_eq!(driven.context.node(list).unwrap().bounds.height, height);
        let (top, row) = (offset(&driven, &path), selected as f32 * 30.0);
        assert!(
            top <= row && row + 30.0 <= top + height,
            "row {selected} is out of a list {height} high at {top}"
        );
        driven.context.action(list, Action::ScrollTo(6000.0));
        driven.frame();
        assert_eq!(offset(&driven, &path), 6000.0, "{height} {selected}");
    }
}
