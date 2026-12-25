//! Rows a model gives a revision are kept while it stays, and show exactly
//! what rows declared on every frame show: each test drives two windows
//! through the same steps, one whose model gives revisions and one whose
//! model does not, and compares what they draw and report after every step.

mod support;

use glassmere_core::app::Action as Message;
use glassmere_core::{
    Action, Align, CellEditor, CellValue, CoreError, Direction, Event, GridColumn, GridModel,
    GridMsg, GridState, ItemId, Key, Label, Length, ListModel, ListState, MessageArg, Messages,
    Modifiers, PopoverOptions, SortDirection, Style, TextEdit, Theme, TreeItem, TreeModel, Ui,
    VirtualListOptions,
};
use glassmere_scene::{Color, Size};
use std::cell::Cell;
use support::{Driven, act, center};

const ROOT: Size = Size::new(700.0, 500.0);

struct People {
    columns: Vec<GridColumn>,
    /// Each row's name and how many times it changed.
    rows: Vec<(String, u64)>,
    revised: bool,
    /// How many cells and labels the widgets asked for.
    asked: Cell<usize>,
}

impl ListModel for People {
    fn len(&self) -> usize {
        self.rows.len()
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        Some(id.0 as usize).filter(|index| *index < self.rows.len())
    }
    fn label(&self, index: usize) -> String {
        self.asked.set(self.asked.get() + 1);
        self.rows[index].0.clone()
    }
    fn row_revision(&self, index: usize) -> Option<u64> {
        self.revised.then(|| self.rows[index].1)
    }
}

impl GridModel for People {
    fn columns(&self) -> &[GridColumn] {
        &self.columns
    }
    fn cell(&self, row: usize, column: usize) -> String {
        self.asked.set(self.asked.get() + 1);
        match column {
            0 => self.rows[row].0.clone(),
            _ => format!("{row}:{column}"),
        }
    }
    fn sort(&mut self, _: usize, _: SortDirection) -> bool {
        false
    }
    fn value(&self, row: usize, column: usize) -> CellValue {
        CellValue::Text(self.cell(row, column))
    }
    fn set_cell(&mut self, row: usize, column: usize, value: CellValue) -> Result<(), CoreError> {
        match (column, value) {
            (0, CellValue::Text(name)) => {
                self.rows[row] = (name, self.rows[row].1 + 1);
                Ok(())
            }
            _ => Err(CoreError::Cell("only the name is stored".into())),
        }
    }
}

struct Table {
    model: People,
    grid: GridState,
    list: ListState,
    tree: TreeModel,
    enabled: bool,
    ink: Option<Color>,
    accent: Option<Color>,
}

fn table(revised: bool) -> Table {
    Table {
        model: People {
            // Wider than the window, so that the columns scroll sideways.
            columns: (0..8)
                .map(|column| {
                    GridColumn::new(format!("C{column}"), 150.0)
                        .editor(CellEditor::Text)
                        .sortable(column != 3)
                })
                .collect(),
            rows: (0..1000).map(|row| (format!("Person {row}"), 0)).collect(),
            revised,
            asked: Cell::new(0),
        },
        grid: GridState::default(),
        list: ListState::default(),
        tree: TreeModel::new(
            (0..400u64)
                .map(|id| {
                    let item = TreeItem::new(ItemId(id), format!("Node {id}"));
                    if id % 4 == 0 {
                        item
                    } else {
                        item.parent(ItemId(id - id % 4))
                    }
                })
                .collect(),
        )
        .unwrap(),
        enabled: true,
        ink: None,
        accent: None,
    }
}

fn options() -> VirtualListOptions {
    VirtualListOptions {
        height: 300.0,
        row_height: 30.0,
        // Narrower than the grid's columns, so that they scroll sideways.
        style: Style::default().width(Length::Px(600.0)),
        ..Default::default()
    }
}

/// `options()` with the accent colour the state gives the list.
fn options_of(state: &Table) -> VirtualListOptions {
    let options = options();
    VirtualListOptions {
        style: Style {
            accent_color: state.accent,
            ..options.style.clone()
        },
        ..options
    }
}

fn grid_msg(message: GridMsg) -> Message<Table> {
    act(move |s: &mut Table| {
        s.grid.apply(&message);
        if let GridMsg::Edit { row, column, value } = &message
            && let Some(index) = s.model.index_of(*row)
        {
            s.model.set_cell(index, *column, value.clone()).unwrap();
        }
    })
}

fn list_msg(message: GridMsg) -> Message<Table> {
    act(move |s: &mut Table| match &message {
        GridMsg::Select(id) => s.list.select(Some(*id)),
        GridMsg::Expand { row, open } => {
            s.tree.set_expanded(*row, *open);
        }
        _ => {}
    })
}

/// The collection under test, in a column whose text colour the state sets
/// and which the state can disable.
fn framed(
    state: &Table,
    ui: &mut Ui<'_, Message<Table>>,
    content: impl FnOnce(&mut Ui<'_, Message<Table>>),
) {
    // Off the whole pixels, so that a sum of two places is not exact.
    let style = Style {
        foreground: state.ink,
        padding: 3.3,
        ..Style::default()
    };
    ui.keyed("frame", |ui| {
        ui.column(style, |ui| ui.enabled(state.enabled, content));
    });
}

fn grid_view(state: &Table, ui: &mut Ui<'_, Message<Table>>) {
    framed(state, ui, |ui| {
        ui.keyed("grid", |ui| {
            ui.data_grid(&state.model, &state.grid, options_of(state), grid_msg);
        });
    });
}

/// The grid in a popover, whose content inherits its text style from the
/// anchor and the panel, not from what is around the call.
fn popover_view(state: &Table, ui: &mut Ui<'_, Message<Table>>) {
    let style = Style {
        foreground: state.ink,
        ..Style::default()
    };
    ui.row(style, |ui| {
        ui.button("anchor");
    });
    let options_of_popover = PopoverOptions::default();
    ui.popover(
        true,
        options_of_popover,
        |_| act(|_: &mut Table| {}),
        |ui| {
            ui.keyed("grid", |ui| {
                ui.data_grid(&state.model, &state.grid, options_of(state), grid_msg);
            });
        },
    );
}

/// The grid with a handler that holds a value. What it holds may differ on
/// the next frame, so the header, whose handlers hold it, is declared on
/// every frame.
fn held_grid(state: &Table, ui: &mut Ui<'_, Message<Table>>) {
    let held = state.enabled;
    ui.data_grid(
        &state.model,
        &state.grid,
        options_of(state),
        move |message| {
            std::hint::black_box(held);
            grid_msg(message)
        },
    );
}

/// Every text of the framework, as its key in capitals.
struct Shouted;

impl Messages for Shouted {
    fn locale(&self) -> &str {
        "en"
    }
    fn text(&self, key: &str, _: &[(&str, MessageArg)]) -> Option<String> {
        Some(key.to_uppercase())
    }
}

fn list_view(state: &Table, ui: &mut Ui<'_, Message<Table>>) {
    framed(state, ui, |ui| {
        ui.keyed("list", |ui| {
            ui.virtual_list(&state.model, &state.list, options_of(state), list_msg);
        });
    });
}

fn tree_view(state: &Table, ui: &mut Ui<'_, Message<Table>>) {
    framed(state, ui, |ui| {
        ui.keyed("tree", |ui| {
            if state.model.revised {
                ui.tree_view(&state.tree, &state.list, options_of(state), list_msg);
            } else {
                ui.tree_view(
                    &Unrevised(&state.tree),
                    &state.list,
                    options_of(state),
                    list_msg,
                );
            }
        });
    });
}

/// A `TreeModel` without the revisions it gives its rows.
struct Unrevised<'a>(&'a TreeModel);

impl ListModel for Unrevised<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }
    fn item_id(&self, index: usize) -> ItemId {
        self.0.item_id(index)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        self.0.index_of(id)
    }
    fn label(&self, index: usize) -> String {
        self.0.label(index)
    }
    fn depth(&self, index: usize) -> usize {
        self.0.depth(index)
    }
    fn expanded(&self, index: usize) -> Option<bool> {
        self.0.expanded(index)
    }
    fn parent(&self, id: ItemId) -> Option<ItemId> {
        self.0.parent(id)
    }
}

/// The same application three times: `kept` with a model that gives
/// revisions, `plain` with one that does not, and `fresh`, which is `kept`
/// with every node painted again on every frame, so that a row that moved
/// with its paint is held to what painting it there gives.
struct Pair {
    kept: Driven<Table>,
    plain: Driven<Table>,
    fresh: Driven<Table>,
}

impl Pair {
    /// In a box, as a model that moves is another model to its rows.
    fn new(view: fn(&Table, &mut Ui<'_, Message<Table>>)) -> Box<Self> {
        let mut pair = Box::new(Self {
            kept: Driven::new(ROOT, table(true), view),
            plain: Driven::new(ROOT, table(false), view),
            fresh: Driven::new(ROOT, table(true), view),
        });
        pair.same("at first");
        // A grid knows how wide it is from its second frame on, and the
        // rows are declared from the models where the box holds them.
        pair.step("laid out", |d| {
            d.state_mut();
        });
        pair
    }

    /// Does `change` to both, declares both, and holds them to one picture
    /// and one accessibility tree. Returns how many rows `kept` left alone.
    fn step(&mut self, what: &str, change: impl Fn(&mut Driven<Table>)) -> usize {
        change(&mut self.kept);
        change(&mut self.plain);
        change(&mut self.fresh);
        // There and back leaves the look as it was and every node to paint.
        self.fresh.context.set_high_contrast(true);
        self.fresh.context.set_high_contrast(false);
        self.fresh.frame();
        let skipped = self.kept.frame().skipped;
        assert_eq!(
            self.plain.frame().skipped,
            0,
            "{what}: no revision, no row kept"
        );
        self.same(what);
        skipped
    }

    /// Drags the header of one column onto that of another, as a hand would.
    fn drop_header(&mut self, from: &str, onto: &str) {
        let button = |column| {
            let lead = ["frame", "grid", "$header", "$scrolling", "$strip", column];
            [&lead[..], &["$cell", "$drop", "$drag", "$sort"]].concat()
        };
        let (from, onto) = (button(from), button(onto));
        self.step("a header pressed", |d| {
            d.context
                .event(Event::pointer_moved(center(&d.context, &from)));
            d.context.event(Event::pointer_down());
        });
        for part in [0.5, 1.0] {
            self.step("a header dragged", |d| {
                let (from, onto) = (center(&d.context, &from), center(&d.context, &onto));
                d.context
                    .event(Event::pointer_moved(glassmere_scene::Point {
                        x: from.x + (onto.x - from.x) * part,
                        y: from.y,
                    }));
            });
        }
        self.step("a header dropped", |d| {
            d.context.event(Event::pointer_up());
        });
        self.step("the drop's message", |_| {});
    }

    fn same(&self, what: &str) {
        assert_eq!(
            self.kept.context.scene(),
            self.plain.context.scene(),
            "{what}"
        );
        assert_eq!(
            self.kept.context.scene(),
            self.fresh.context.scene(),
            "{what}: painted again"
        );
        assert_eq!(
            format!("{:?}", self.kept.context.snapshots()),
            format!("{:?}", self.plain.context.snapshots()),
            "{what}"
        );
    }
}

fn key(driven: &mut Driven<Table>, key: Key) {
    driven.context.event(Event::KeyDown {
        key,
        modifiers: Modifiers::default(),
        repeat: false,
    });
}

fn scroll_to(path: &'static [&'static str], offset: f32) -> impl Fn(&mut Driven<Table>) {
    move |driven| {
        let rows = driven.context.find(path).unwrap();
        driven.context.action(rows, Action::ScrollTo(offset));
    }
}

const GRID: &[&str] = &["frame", "grid", "$rows"];

#[test]
fn a_grid_keeps_the_rows_its_model_says_are_unchanged_and_follows_everything_else() {
    let mut pair = Pair::new(grid_view);
    let asked = |driven: &Driven<Table>| driven.state().model.asked.replace(0);
    // Scrolling three rows on keeps the rows that stay and asks the model
    // only about the ones that come.
    asked(&pair.kept);
    asked(&pair.plain);
    assert!(pair.step("scrolled", scroll_to(GRID, 90.0)) >= 10);
    let (kept, plain) = (asked(&pair.kept), asked(&pair.plain));
    assert!(kept * 3 < plain, "{kept} cells asked for, {plain} without");

    // The selection, with the keyboard on the rows and off them.
    assert!(
        pair.step("selected", |d| d
            .state_mut()
            .grid
            .rows
            .select(Some(ItemId(5))))
            > 0
    );
    pair.step("selected another", |d| {
        d.state_mut().grid.rows.select(Some(ItemId(7)));
    });
    pair.step("focused", |d| {
        let rows = d.context.find(GRID).unwrap();
        d.context.action(rows, Action::Focus);
        // Focus alone repaints; this declares.
        d.state_mut();
    });
    assert_eq!(
        pair.kept.context.focused(),
        pair.kept.context.find(GRID),
        "the cell cursor shows"
    );
    pair.step("cursor moved", |d| key(d, Key::ArrowRight));
    pair.step("cursor back", |d| key(d, Key::ArrowLeft));
    pair.step("row down", |d| key(d, Key::ArrowDown));

    // The pointer over a row, and gone.
    pair.step("hovered", |d| {
        let over = center(&d.context, &["frame", "grid", "$rows", "item-9"]);
        d.context.event(Event::pointer_moved(over));
    });
    pair.step("left", |d| {
        d.context.event(Event::PointerLeft);
    });

    // An edit: opened, typed in, stored, and the frames it takes to settle.
    pair.step("editing", |d| key(d, Key::F2));
    pair.step("editor focused", |_| {});
    pair.step("typed", |d| {
        d.context.event(Event::Text(TextEdit::SelectAll));
        d.context
            .event(Event::Text(TextEdit::Insert("Grace".into())));
    });
    pair.step("committed", |d| key(d, Key::Enter));
    for _ in 0..3 {
        pair.step("settling", |_| {});
    }
    assert_eq!(pair.kept.state().model.rows[8].0, "Grace");
    assert!(support::shows(&pair.kept.context, "Grace"));

    // The model changes a row and raises its revision.
    pair.step("model changed", |d| {
        d.state_mut().model.rows[6] = ("Ada".into(), 1);
    });
    assert!(support::shows(&pair.kept.context, "Ada"));

    // The columns: resized, hidden, moved, frozen, scrolled sideways.
    // First with the same columns in view, then with one more.
    pair.step("resized", |d| {
        d.state_mut().grid.columns.set_width(1, 140.0);
    });
    pair.step("resized more", |d| {
        d.state_mut().grid.columns.set_width(1, 90.0);
    });
    assert!(support::shows(&pair.kept.context, "6:2"));
    pair.step("hidden", |d| {
        d.state_mut().grid.columns.hide(8, 2);
    });
    assert!(!support::shows(&pair.kept.context, "6:2"));
    pair.step("moved", |d| {
        d.state_mut().grid.columns.move_before(8, 4, Some(1));
    });
    pair.step("frozen", |d| d.state_mut().grid.columns.frozen = 1);
    for by in [20.0, 200.0] {
        pair.step("scrolled sideways", |d| {
            let rows = d.context.find(GRID).unwrap();
            d.context.action(rows, Action::ScrollByX(by));
        });
    }
    pair.step("shown again", |d| d.state_mut().grid.columns.show_all());

    // What the window gives every row.
    pair.step("another language", |d| {
        d.context.set_messages(Some(Box::new(Shouted)));
    });
    pair.step("light", |d| d.context.set_theme(Theme::light()));
    pair.step("right to left", |d| d.context.set_direction(Direction::Rtl));
    pair.step("left to right", |d| d.context.set_direction(Direction::Ltr));
    pair.step("disabled", |d| d.state_mut().enabled = false);
    pair.step("enabled", |d| d.state_mut().enabled = true);

    // Still keeping rows after all of it.
    assert!(pair.step("scrolled on", scroll_to(GRID, 150.0)) >= 10);
}

#[test]
fn a_list_and_a_tree_keep_their_rows_and_follow_selection_disclosure_and_the_pointer() {
    for (view, path, item) in [
        (
            list_view as fn(&Table, &mut Ui<'_, Message<Table>>),
            &["frame", "list"],
            "item-6",
        ),
        (tree_view, &["frame", "tree"], "item-8"),
    ] {
        let path: &'static [&'static str] = path;
        let mut pair = Pair::new(view);
        assert!(pair.step("scrolled", scroll_to(path, 60.0)) >= 8);
        assert!(pair.step("selected", |d| d.state_mut().list.select(Some(ItemId(8)))) > 0);
        pair.step("selected another", |d| {
            d.state_mut().list.select(Some(ItemId(4)));
        });
        pair.step("hovered", |d| {
            let over = center(&d.context, &[path[0], path[1], item]);
            d.context.event(Event::pointer_moved(over));
        });
        pair.step("left", |d| {
            d.context.event(Event::PointerLeft);
        });
        // The tree's rows are other rows once one closes; the list's model
        // has nothing to close.
        pair.step("closed", |d| {
            d.state_mut().tree.set_expanded(ItemId(4), false);
        });
        pair.step("opened", |d| {
            d.state_mut().tree.set_expanded(ItemId(4), true);
        });
        pair.step("renamed", |d| {
            d.state_mut().model.rows[5] = ("Ada".into(), 1);
        });
        pair.step("light", |d| d.context.set_theme(Theme::light()));
        pair.step("right to left", |d| d.context.set_direction(Direction::Rtl));
        pair.step("disabled", |d| d.state_mut().enabled = false);
        pair.step("enabled", |d| d.state_mut().enabled = true);
        assert!(pair.step("scrolled on", scroll_to(path, 120.0)) >= 8);
    }
}

// A header is declared from the columns, their layout and what the grid sorts
// by. While those stay it is kept, handlers and all, when the handler the
// grid was given holds nothing that could differ on another frame.
#[test]
fn a_grid_keeps_its_header_while_the_columns_stay_and_the_kept_header_still_sorts() {
    const SORT: &[&str] = &[
        "frame",
        "grid",
        "$header",
        "$scrolling",
        "$strip",
        "2",
        "$cell",
        "$drop",
        "$drag",
        "$sort",
    ];
    let mut pair = Pair::new(grid_view);
    // The same rows with a handler that holds a value: only the header differs.
    let mut held = Driven::new(ROOT, table(true), |state, ui| {
        framed(state, ui, |ui| ui.keyed("grid", |ui| held_grid(state, ui)));
    });
    held.frame();
    held.state_mut();
    let rows = held.frame().skipped;
    assert!(rows >= 10);
    assert_eq!(
        pair.step("declared again", |d| {
            d.state_mut();
        }),
        rows + 1,
        "the rows and the header"
    );
    pair.step("sorted by a click", |d| {
        let at = center(&d.context, SORT);
        support::click(&mut d.context, at);
    });
    pair.step("the click's message", |_| {});
    assert_eq!(
        pair.kept.state().grid.sort,
        Some((2, SortDirection::Ascending))
    );
    assert!(support::shows(&pair.kept.context, "C2 ↑"));
    pair.step("sorted back by a click", |d| {
        let at = center(&d.context, SORT);
        support::click(&mut d.context, at);
    });
    pair.step("the click's message", |_| {});
    assert_eq!(
        pair.kept.state().grid.sort,
        Some((2, SortDirection::Descending))
    );

    // What the application sorts by itself, and what a column is called.
    pair.step("sorted", |d| {
        d.state_mut().grid.sort = Some((1, SortDirection::Ascending));
    });
    assert!(support::shows(&pair.kept.context, "C1 ↑"));
    pair.step("sorted the other way", |d| {
        d.state_mut().grid.sort = Some((1, SortDirection::Descending));
    });
    pair.step("unsorted", |d| d.state_mut().grid.sort = None);
    pair.step("renamed a column", |d| {
        d.state_mut().model.columns[0].label = "Name".into();
    });
    assert!(support::shows(&pair.kept.context, "Name"));
    pair.step("a column sorts no more", |d| {
        d.state_mut().model.columns[1].sortable = false;
    });

    // A kept header's handlers hold where every column is, those out of view
    // too: a header dropped on another leaves the others where they were.
    pair.step("columns out of view change places", |d| {
        d.state_mut().grid.columns.order = vec![0, 1, 2, 3, 4, 5, 7, 6];
    });
    pair.drop_header("0", "1");
    assert_eq!(
        pair.kept.state().grid.columns.order,
        [1, 0, 2, 3, 4, 5, 7, 6]
    );
    pair.step("a column out of view hidden", |d| {
        d.state_mut().grid.columns.hide(8, 4);
    });
    pair.drop_header("1", "3");
    assert_eq!(
        pair.kept.state().grid.columns.order,
        [0, 2, 3, 4, 1, 5, 7, 6]
    );
    assert_eq!(
        pair.kept.state().grid.columns,
        pair.plain.state().grid.columns
    );
}

// The text style a row inherits is not the model's and not the widget's: the
// frame that declares another one above a collection declares its rows and
// its header again.
#[test]
fn rows_and_a_header_under_a_new_text_style_are_declared_again() {
    for view in [grid_view, list_view, tree_view, popover_view] {
        let mut pair = Pair::new(view);
        pair.step("another ink", |d| {
            d.state_mut().ink = Some(Color::rgb(200, 0, 0));
        });
        pair.step("the ink it had", |d| d.state_mut().ink = None);
    }
}

// The bar of the selection is painted from the colour the collection gave its
// rows, and a row kept was declared with the one it had.
#[test]
fn rows_under_a_new_accent_color_show_the_bar_in_it() {
    let red = Color::rgb(200, 0, 0);
    let bars = |driven: &Driven<Table>, color: Color| {
        driven
            .context
            .scene()
            .primitives
            .iter()
            .filter(|primitive| {
                matches!(primitive, glassmere_scene::Primitive::Quad { rect, color: c, .. }
                    if *c == color && rect.width == 2.0)
            })
            .count()
    };
    for view in [grid_view, list_view, tree_view] {
        let mut pair = Pair::new(view);
        let theme = Theme::dark().accent;
        pair.step("a row selected", |d| {
            // A root of the tree, which is a row of the list and of the grid too.
            let state = d.state_mut();
            state.grid.rows.select(Some(ItemId(4)));
            state.list.select(Some(ItemId(4)));
        });
        assert_eq!(bars(&pair.kept, theme), 1);
        let kept = pair.step("nothing changed", |d| {
            d.state_mut();
        });
        assert!(kept >= 5, "{kept} rows kept");
        pair.step("another accent", |d| d.state_mut().accent = Some(red));
        assert_eq!((bars(&pair.kept, red), bars(&pair.kept, theme)), (1, 0));
        pair.step("a transparent one", |d| {
            d.state_mut().accent = Some(Color::TRANSPARENT);
        });
        assert_eq!((bars(&pair.kept, red), bars(&pair.kept, theme)), (0, 0));
        pair.step("the one it had", |d| d.state_mut().accent = None);
        assert_eq!(bars(&pair.kept, theme), 1);
    }
}

// Two models can give the same identities and the same revisions, as two
// tables that both count their changes from zero do.
#[test]
fn rows_are_not_kept_for_another_model() {
    type Two = (People, People, bool);
    let mut other = table(true).model;
    other.rows[1].0 = "Beta".into();
    let mut driven = Driven::new(
        ROOT,
        (table(true).model, other, false),
        |state: &Two, ui| {
            let model = if state.2 { &state.1 } else { &state.0 };
            ui.data_grid(model, &GridState::default(), options(), |_| {
                act(|_: &mut Two| {})
            });
        },
    );
    driven.frame();
    assert!(!support::shows(&driven.context, "Beta"));
    driven.state_mut().2 = true;
    driven.frame();
    assert!(support::shows(&driven.context, "Beta"));
}

// A list and a tree declare a row of the same model differently.
#[test]
fn rows_a_list_declared_are_not_kept_for_a_tree() {
    let view = |state: &Table, ui: &mut Ui<'_, Message<Table>>| {
        ui.keyed("rows", |ui| {
            if state.enabled {
                ui.tree_view(&state.tree, &state.list, options(), list_msg);
            } else {
                ui.virtual_list(&state.tree, &state.list, options(), list_msg);
            }
        });
    };
    let mut list = table(true);
    list.enabled = false;
    let (mut was_list, mut tree) = (
        Driven::new(ROOT, list, view),
        Driven::new(ROOT, table(true), view),
    );
    // A model that moves is another model to its rows: declare once from
    // where the two stay, or nothing is kept whatever the kind.
    was_list.state_mut();
    was_list.frame();
    was_list.state_mut().enabled = true;
    tree.state_mut();
    was_list.frame();
    tree.frame();
    assert_eq!(was_list.context.scene(), tree.context.scene());
}

// A row of the application's own closure can read anything, so it is declared
// on every frame whatever the model says.
#[test]
fn rows_declared_by_a_closure_are_never_kept() {
    let mut driven = Driven::new(ROOT, table(true), |state, ui| {
        ui.keyed("list", |ui| {
            ui.virtual_list_with(
                &state.model,
                &state.list,
                options(),
                list_msg,
                |ui, model, index, _| {
                    ui.label(model.label(index));
                },
            );
        });
    });
    // From where the model stays, as a model that moved keeps no row anyway.
    driven.state_mut();
    driven.frame();
    let rows = driven.context.find(&["list"]).unwrap();
    driven.context.action(rows, Action::ScrollTo(60.0));
    assert_eq!(driven.frame().skipped, 0);
}

// A row of the application's closure is declared on every frame, and keeps its
// paint while it only moves: the alignment of its baselines moves it again.
#[test]
fn a_baseline_row_stays_aligned_after_the_window_is_resized() {
    let view = |state: &Table, ui: &mut Ui<'_, Message<Table>>| {
        ui.virtual_list_with(
            &state.model,
            &state.list,
            options(),
            list_msg,
            |ui, model, index, _| {
                let style = Style {
                    align_items: Align::Baseline,
                    ..Style::default()
                };
                ui.row(style, |ui| {
                    let big = Style {
                        font_size: Some(28.0),
                        ..Style::default()
                    };
                    ui.label(Label::new(model.label(index)).style(big));
                    ui.label("small");
                });
            },
        );
    };
    let taller = Size::new(ROOT.width, ROOT.height + 10.0);
    let mut kept = Driven::new(ROOT, table(true), view);
    kept.frame();
    kept.size = taller;
    kept.frame();
    let mut fresh = Driven::new(taller, table(true), view);
    fresh.frame();
    assert_eq!(
        kept.context.scene().primitives,
        fresh.context.scene().primitives
    );
}
