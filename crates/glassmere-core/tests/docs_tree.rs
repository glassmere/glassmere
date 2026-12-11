//! Pins what the documentation of the node tree's public records says: which
//! `Dirty` flags a change raises, what `Context::action` answers, how
//! `CollectionInfo` numbers rows, what a lost window focus clears and how a
//! rested finger on a gesture area ends.

mod support;

use glassmere_core::app::Action as Message;
use glassmere_core::{
    Action, Button, Context, Dirty, Event, GestureBuilder, GestureResponse, GridColumn, GridModel,
    GridMsg, GridState, ItemId, Label, Length, ListModel, ListState, MonospaceMeasurer, NodeId,
    Role, SortDirection, Style, TouchPhase, TreeItem, TreeModel, Ui, VirtualListOptions,
};
use glassmere_scene::{Color, Point, Size};
use std::time::Duration;
use support::{Driven, act, on};

const ROOT: Size = Size::new(640.0, 480.0);

fn frame(context: &mut Context, view: impl FnOnce(&mut Ui<'_>)) -> glassmere_core::FrameStats {
    context.run(ROOT, &mut MonospaceMeasurer, view)
}

fn sized(width: f32, height: f32) -> Style {
    Style::default()
        .width(Length::Px(width))
        .height(Length::Px(height))
}

/// A label with a text, and one with a background, inside a column that may
/// set the font size its children inherit.
fn dirty_view(
    text: &'static str,
    font_size: Option<f32>,
    background: Option<Color>,
) -> impl FnOnce(&mut Ui<'_>) {
    move |ui| {
        ui.keyed("outer", |ui| {
            ui.column(
                Style {
                    font_size,
                    ..Style::default()
                },
                |ui| {
                    ui.keyed("child", |ui| ui.label(text));
                    ui.keyed("boxed", |ui| {
                        ui.label(Label::new("b").style(Style {
                            background,
                            ..Style::default()
                        }));
                    });
                },
            );
        });
    }
}

#[test]
fn dirty_flags_name_what_a_declaration_changed() {
    let mut context = Context::new();
    let first = frame(&mut context, dirty_view("x", None, None));
    assert_eq!(first.dirty, Dirty::all(), "a new tree needs everything");
    let child = context.find(&["outer", "child"]).unwrap();
    let boxed = context.find(&["outer", "boxed"]).unwrap();
    assert_eq!(context.details(child).unwrap().changed, Dirty::all());

    let same = frame(&mut context, dirty_view("x", None, None));
    assert!(same.dirty.is_empty());
    assert!(context.details(child).unwrap().changed.is_empty());

    // New text: painted and measured again, and read again by assistive
    // technology.
    let text = frame(&mut context, dirty_view("y", None, None));
    assert!(
        text.dirty
            .contains(Dirty::TEXT | Dirty::PAINT | Dirty::ACCESSIBILITY)
    );
    assert!(!text.dirty.contains(Dirty::STYLE));
    assert_eq!(
        context.details(child).unwrap().changed,
        Dirty::PAINT | Dirty::TEXT
    );

    // A colour is a style change that only repaints.
    let colour = Some(Color(1, 2, 3, 255));
    let paint = frame(&mut context, dirty_view("y", None, colour));
    assert_eq!(paint.dirty, Dirty::STYLE | Dirty::PAINT);
    assert_eq!(
        context.details(boxed).unwrap().changed,
        Dirty::STYLE | Dirty::PAINT
    );

    // A font size set on the parent changes what the child's text resolves
    // to: the child is painted and measured again, but its own style, and so
    // its `STYLE` flag, is untouched.
    frame(&mut context, dirty_view("y", Some(30.0), colour));
    assert_eq!(
        context.details(child).unwrap().changed,
        Dirty::PAINT | Dirty::TEXT
    );
    let outer = context.find(&["outer"]).unwrap();
    assert!(
        context
            .details(outer)
            .unwrap()
            .changed
            .contains(Dirty::STYLE)
    );
}

#[test]
fn a_frame_that_paints_nothing_spends_no_paint_time() {
    let mut context = Context::new();
    frame(&mut context, dirty_view("x", None, None));
    let same = frame(&mut context, dirty_view("x", None, None));
    assert!(!same.scene_rebuilt);
    assert_eq!(same.paint, Duration::ZERO);
}

#[test]
fn a_lost_window_focus_clears_focus_hover_and_the_held_press() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.keyed("a", |ui| {
            ui.button(Button::new("A").style(sized(100.0, 40.0)))
        });
    });
    let a = context.find(&["a"]).unwrap();
    let bounds = context.node(a).unwrap().bounds;
    context.event(Event::pointer_moved(Point {
        x: bounds.x + 5.0,
        y: bounds.y + 5.0,
    }));
    context.event(Event::pointer_down());
    assert_eq!(
        (context.focused(), context.hovered(), context.captured()),
        (Some(a), Some(a), Some(a))
    );
    context.event(Event::FocusLost);
    assert_eq!(
        (context.focused(), context.hovered(), context.captured()),
        (None, None, None)
    );
}

#[test]
fn actions_report_whether_the_node_took_them() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.keyed("scroll", |ui| {
            ui.scroll(sized(200.0, 100.0), |ui| {
                ui.keyed("tall", |ui| {
                    ui.label(Label::new("").style(sized(10.0, 400.0)));
                });
                ui.keyed("top", |ui| ui.label("top"));
            });
        });
        ui.keyed("button", |ui| ui.button("B"));
        ui.keyed("off", |ui| {
            ui.enabled(false, |ui| {
                ui.button("D");
            });
        });
        ui.keyed("field", |ui| {
            ui.text_input("Name", "text", |_| ());
        });
    });
    let scroll = context.find(&["scroll"]).unwrap();
    let button = context.find(&["button"]).unwrap();
    let off = context.find(&["off"]).unwrap();
    let field = context.find(&["field"]).unwrap();
    let offset = |context: &Context| context.node(scroll).unwrap().scroll.unwrap();

    // Scrolling is clamped to the range, and a call that moves nothing is
    // not taken.
    let maximum = offset(&context).maximum;
    assert!(maximum > 100.0);
    assert!(context.action(scroll, Action::ScrollBy(1.0e6)));
    assert_eq!(offset(&context).offset, maximum);
    assert!(!context.action(scroll, Action::ScrollBy(10.0)));
    assert!(context.action(scroll, Action::ScrollTo(-5.0)));
    assert_eq!(offset(&context).offset, 0.0);
    assert!(
        !context.action(button, Action::ScrollBy(5.0)),
        "not a scroll view"
    );

    // `ScrollIntoView` is taken only when something had to move.
    let top = context.find(&["scroll", "top"]).unwrap();
    assert!(context.action(top, Action::ScrollIntoView));
    assert!(!context.action(top, Action::ScrollIntoView));

    // A disabled node takes nothing, and neither does a node that is gone.
    for action in [Action::Activate, Action::Focus, Action::ScrollBy(1.0)] {
        assert!(!context.action(off, action));
    }
    assert!(!context.action(NodeId(9999), Action::Focus));

    // An action a node has no meaning for is refused.
    assert!(context.action(field, Action::SetText("new".into())));
    assert!(!context.action(button, Action::SetText("new".into())));
    assert!(
        !context.action(field, Action::Increment),
        "not a number field"
    );
    for action in [Action::Expand, Action::StartDrag, Action::Drop] {
        assert!(!context.action(button, action));
    }
}

struct Lists {
    list: ListState,
}

struct Rows;

impl ListModel for Rows {
    fn len(&self) -> usize {
        50
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(index as u64 + 100)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        Some(id.0 as usize - 100)
    }
    fn label(&self, index: usize) -> String {
        format!("Row {index}")
    }
}

fn list_options() -> VirtualListOptions {
    VirtualListOptions {
        height: 120.0,
        row_height: 30.0,
        ..Default::default()
    }
}

fn list_view(state: &Lists, ui: &mut Ui<'_, Message<Lists>>) {
    ui.keyed("list", |ui| {
        ui.virtual_list(&Rows, &state.list, list_options(), |_| {
            act(|_: &mut Lists| {})
        });
    });
}

struct Trees {
    tree: TreeModel,
    list: ListState,
}

fn tree_view(state: &Trees, ui: &mut Ui<'_, Message<Trees>>) {
    ui.keyed("tree", |ui| {
        ui.tree_view(&state.tree, &state.list, list_options(), |_| {
            act(|_: &mut Trees| {})
        });
    });
}

#[test]
fn list_and_tree_rows_are_numbered_from_zero_and_nested_from_one() {
    let mut driven = Driven::new(
        ROOT,
        Lists {
            list: ListState::default(),
        },
        list_view,
    );
    let node = |driven: &Driven<Lists>, path: &[&str]| {
        driven
            .context
            .node(driven.context.find(path).unwrap())
            .unwrap()
    };
    let list = node(&driven, &["list"]);
    assert_eq!(list.semantics.role, Role::ListBox);
    let info = list.collection.unwrap();
    assert_eq!(
        (info.item, info.index, info.total, info.level),
        (None, 0, 50, 0)
    );
    assert!(
        list.children.len() < 50,
        "only the rows in view are declared"
    );
    let row = node(&driven, &["list", "item-102"]);
    assert_eq!(row.semantics.role, Role::Option);
    let info = row.collection.unwrap();
    assert_eq!(info.item, Some(ItemId(102)));
    assert_eq!((info.index, info.total), (2, 50));
    assert_eq!(info.level, 1, "a list row is at the top level");
    assert_eq!(row.selected, Some(false));
    driven.frame();

    let item = |id, parent: Option<u64>| TreeItem {
        id: ItemId(id),
        parent: parent.map(ItemId),
        label: format!("Node {id}"),
        ..TreeItem::default()
    };
    let tree = TreeModel::new(vec![item(1, None), item(2, Some(1)), item(4, None)]).unwrap();
    let driven = Driven::new(
        ROOT,
        Trees {
            tree,
            list: ListState::default(),
        },
        tree_view,
    );
    let node = |path: &[&str]| {
        driven
            .context
            .node(driven.context.find(path).unwrap())
            .unwrap()
    };
    let tree = node(&["tree"]);
    assert_eq!(tree.semantics.role, Role::Tree);
    assert_eq!(tree.collection.unwrap().total, 2, "the rows that are shown");
    let (open, leaf) = (node(&["tree", "item-1"]), node(&["tree", "item-4"]));
    assert_eq!(open.semantics.role, Role::TreeItem);
    assert_eq!(
        (open.collection.unwrap().level, open.expanded),
        (1, Some(false))
    );
    assert_eq!((leaf.collection.unwrap().level, leaf.expanded), (1, None));
}

struct People {
    columns: Vec<GridColumn>,
}

impl ListModel for People {
    fn len(&self) -> usize {
        5
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        Some(id.0 as usize)
    }
    fn label(&self, index: usize) -> String {
        format!("P{index}")
    }
}

impl GridModel for People {
    fn columns(&self) -> &[GridColumn] {
        &self.columns
    }
    fn cell(&self, row: usize, column: usize) -> String {
        format!("{row}.{column}")
    }
    fn sort(&mut self, _: usize, _: SortDirection) -> bool {
        false
    }
}

struct Grid {
    model: People,
    grid: GridState,
}

fn grid_view(state: &Grid, ui: &mut Ui<'_, Message<Grid>>) {
    ui.keyed("grid", |ui| {
        ui.data_grid(
            &state.model,
            &state.grid,
            VirtualListOptions::default(),
            |_: GridMsg| act(|_: &mut Grid| {}),
        );
    });
}

#[test]
fn data_grid_nodes_report_their_row_and_column() {
    let column = |label: &str| GridColumn {
        label: label.into(),
        width: 100.0,
        sortable: true,
        editor: None,
        filterable: false,
    };
    let driven = Driven::new(
        ROOT,
        Grid {
            model: People {
                columns: vec![column("A"), column("B"), column("C")],
            },
            grid: GridState::default(),
        },
        grid_view,
    );
    let node = |path: &[&str]| {
        driven
            .context
            .node(driven.context.find(path).unwrap())
            .unwrap()
    };
    let grid = node(&["grid"]);
    assert_eq!(grid.semantics.role, Role::Grid);
    let info = grid.collection.unwrap();
    assert_eq!((info.total, info.columns), (5, Some(3)));

    let rows = node(&["grid", "$rows"]);
    assert_eq!(rows.semantics.role, Role::RowGroup);
    assert_eq!(rows.collection.unwrap().total, 5);

    let row = node(&["grid", "$rows", "item-3"]);
    assert_eq!(row.semantics.role, Role::Row);
    let info = row.collection.unwrap();
    assert_eq!((info.item, info.index, info.total), (Some(ItemId(3)), 3, 5));
    assert_eq!(info.level, 1, "a grid row is at the top level");

    let cell = node(&[
        "grid",
        "$rows",
        "item-3",
        "$cells",
        "$scrolling",
        "$strip",
        "1",
    ]);
    assert_eq!(cell.semantics.role, Role::Cell);
    let info = cell.collection.unwrap();
    assert_eq!(
        (info.index, info.column, info.total, info.level),
        (3, Some(1), 0, 0)
    );

    // A header cell is not a row of the model: it reports row 0, like the
    // first data row.
    let header = node(&[
        "grid",
        "$header",
        "$scrolling",
        "$strip",
        "1",
        "$cell",
        "$drop",
        "$drag",
        "$sort",
    ]);
    assert_eq!(header.semantics.role, Role::ColumnHeader);
    let info = header.collection.unwrap();
    assert_eq!((info.index, info.column, info.sort), (0, Some(1), None));
}

#[derive(Default)]
struct Canvas {
    gesture: GestureResponse,
}

fn canvas_view(_: &Canvas, ui: &mut Ui<'_, Message<Canvas>>) {
    ui.keyed("canvas", |ui| {
        ui.gesture_area(
            sized(400.0, 300.0),
            GestureBuilder::new().on_gesture(on(|s: &mut Canvas, gesture: GestureResponse| {
                s.gesture = gesture;
            })),
            |_| {},
        );
    });
}

#[test]
fn a_finger_that_rested_without_opening_a_menu_still_taps() {
    let mut driven = Driven::new(ROOT, Canvas::default(), canvas_view);
    let spot = Point { x: 200.0, y: 200.0 };
    let touch = |context: &mut Context, phase| {
        context.event(Event::Touch {
            id: 1,
            phase,
            position: spot,
            force: None,
            pen: None,
        });
    };
    driven.context.set_now(Duration::ZERO);
    touch(&mut driven.context, TouchPhase::Started);
    driven.context.set_now(Duration::from_millis(600));
    driven.frame();
    touch(&mut driven.context, TouchPhase::Ended);
    driven.frame();
    let canvas = driven.context.find(&["canvas"]).unwrap();
    let bounds = driven.context.node(canvas).unwrap().bounds;
    assert_eq!(
        driven.state().gesture.tapped,
        Some(Point {
            x: spot.x - bounds.x,
            y: spot.y - bounds.y
        })
    );
}

#[test]
fn a_lost_window_focus_closes_an_open_popup() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("menu", |ui| {
            ui.menu(
                "File",
                &[
                    glassmere_core::MenuItem::new("Open"),
                    glassmere_core::MenuItem::new("Save"),
                ],
                |_| (),
            );
        });
    };
    frame(&mut context, view);
    let menu = context.find(&["menu"]).unwrap();
    assert!(context.action(menu, Action::Expand));
    frame(&mut context, view);
    assert_eq!(context.node(menu).unwrap().expanded, Some(true));
    context.event(Event::FocusLost);
    frame(&mut context, view);
    assert_eq!(context.node(menu).unwrap().expanded, Some(false));
}
