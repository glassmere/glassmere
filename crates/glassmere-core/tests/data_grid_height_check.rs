//! Pins that `Ui::data_grid` applies the same check to `VirtualListOptions::height`
//! as `virtual_list` and `tree_view`: it must be finite and positive, and a
//! grid whose height is only a small positive number still declares. A
//! misuse panics in a build with debug assertions, so these tests run there.
#![cfg(debug_assertions)]

use glassmere_core::{
    Context, GridColumn, GridModel, GridMsg, GridState, ItemId, ListModel, MonospaceMeasurer,
    SortDirection, Ui, VirtualListOptions,
};
use glassmere_scene::Size;
use std::panic::{AssertUnwindSafe, catch_unwind};

struct Table;
impl ListModel for Table {
    fn len(&self) -> usize {
        4
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        ((id.0 as usize) < 4).then_some(id.0 as usize)
    }
    fn label(&self, index: usize) -> String {
        format!("Row {index}")
    }
}
impl GridModel for Table {
    fn columns(&self) -> &[GridColumn] {
        static COLUMNS: std::sync::OnceLock<Vec<GridColumn>> = std::sync::OnceLock::new();
        COLUMNS.get_or_init(|| vec![GridColumn::new("a", 100.0)])
    }
    fn cell(&self, row: usize, column: usize) -> String {
        format!("{row}:{column}")
    }
    fn sort(&mut self, _: usize, _: SortDirection) -> bool {
        false
    }
}

enum Kind {
    List,
    Tree,
    Grid,
}

fn is_misuse(kind: Kind, options: VirtualListOptions) -> bool {
    let state = GridState::default();
    let mut context = Context::new();
    catch_unwind(AssertUnwindSafe(|| {
        context.run(
            Size::new(400.0, 300.0),
            &mut MonospaceMeasurer,
            |ui: &mut Ui<'_, ()>| match kind {
                Kind::List => ui.virtual_list(&Table, &state.rows, options, |_: GridMsg| ()),
                Kind::Tree => ui.tree_view(&Table, &state.rows, options, |_: GridMsg| ()),
                Kind::Grid => ui.data_grid(&Table, &state, options, |_: GridMsg| ()),
            },
        );
    }))
    .is_err()
}

fn with_height(height: f32, fill: bool) -> VirtualListOptions {
    VirtualListOptions {
        height,
        fill,
        ..VirtualListOptions::default()
    }
}

/// A zero, negative, NaN or infinite height is a misuse for a list, a tree and
/// a grid, filling or not: the assumed height of a filling collection is
/// checked as well.
#[test]
fn every_collection_rejects_a_height_that_is_not_finite_and_positive() {
    for height in [0.0, -5.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for fill in [false, true] {
            assert!(
                is_misuse(Kind::List, with_height(height, fill)),
                "list {height} {fill}"
            );
            assert!(
                is_misuse(Kind::Tree, with_height(height, fill)),
                "tree {height} {fill}"
            );
            assert!(
                is_misuse(Kind::Grid, with_height(height, fill)),
                "grid {height} {fill}"
            );
        }
    }
}

/// A small positive height is fine for a grid, which is then as tall as its
/// header and a body of at least one pixel, and so is a filling grid.
#[test]
fn a_grid_accepts_any_finite_positive_height() {
    for height in [0.5, 1.0, 20.0, 32.0, 320.0] {
        for fill in [false, true] {
            assert!(
                !is_misuse(Kind::Grid, with_height(height, fill)),
                "grid {height} {fill}"
            );
        }
    }
}

/// The row height and the overscan keep being checked once, before the grid
/// declares anything.
#[test]
fn a_grid_still_rejects_a_bad_row_height_or_overscan() {
    let options = |row_height, overscan| VirtualListOptions {
        row_height,
        overscan,
        ..VirtualListOptions::default()
    };
    assert!(is_misuse(Kind::Grid, options(0.5, 2)));
    assert!(is_misuse(Kind::Grid, options(f32::NAN, 2)));
    assert!(is_misuse(Kind::Grid, options(32.0, 129)));
    assert!(!is_misuse(Kind::Grid, options(1.0, 128)));
}
