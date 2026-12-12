//! Pins that `Ui::data_grid` applies the same check to `VirtualListOptions::height`
//! as `virtual_list` and `tree_view`: it must be finite and positive, and a
//! grid whose height is only a small positive number still declares. A
//! misuse panics in a build with debug assertions and is reported as a
//! diagnostic in a release build; the message says which check refused.

use glassmere_core::{
    Context, DiagnosticKind, GridColumn, GridModel, GridMsg, GridState, ItemId, ListModel,
    MonospaceMeasurer, SortDirection, Ui, VirtualListOptions,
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

/// What the check says about the options, or `None` if they were shown.
fn misuse(kind: Kind, options: VirtualListOptions) -> Option<String> {
    let state = GridState::default();
    let mut context = Context::new();
    let run = catch_unwind(AssertUnwindSafe(|| {
        context.run(
            Size::new(400.0, 300.0),
            &mut MonospaceMeasurer,
            |ui: &mut Ui<'_, ()>| match kind {
                Kind::List => ui.virtual_list(&Table, &state.rows, options, |_: GridMsg| ()),
                Kind::Tree => ui.tree_view(&Table, &state.rows, options, |_: GridMsg| ()),
                Kind::Grid => ui.data_grid(&Table, &state, options, |_: GridMsg| ()),
            },
        );
    }));
    if let Err(payload) = run {
        // A panic of any other kind has no message of ours.
        return Some(
            payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| {
                    payload
                        .downcast_ref::<&str>()
                        .map(|text| (*text).to_owned())
                })
                .unwrap_or_default(),
        );
    }
    context
        .diagnostics()
        .iter()
        .find(|entry| entry.kind == DiagnosticKind::Misuse)
        .map(|entry| entry.message.clone())
}

/// Whether the options were refused, with the message of the height check.
fn is_misuse(kind: Kind, options: VirtualListOptions) -> bool {
    match misuse(kind, options) {
        Some(message) => {
            assert!(
                message.contains("virtual lists require finite positive height"),
                "refused for another reason: {message}"
            );
            true
        }
        None => false,
    }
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
    let overscan = misuse(Kind::Grid, options(32.0, 129)).unwrap();
    assert!(overscan.contains("overscan must be bounded"), "{overscan}");
    assert_eq!(misuse(Kind::Grid, options(1.0, 128)), None);
}
