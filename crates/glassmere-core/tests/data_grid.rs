mod support;

use glassmere_core::app::Action as Message;
use glassmere_core::{
    Action, Event, GridColumn, GridColumns, GridModel, GridMsg, GridState, ItemId, Key, ListModel,
    Modifiers, NodeId, Role, SortDirection, Style, Ui, VirtualListOptions,
};
use glassmere_scene::{Point, Size};
use support::{Driven, act, misuse_reported};

const ROOT: Size = Size::new(900.0, 500.0);

struct People {
    columns: Vec<GridColumn>,
    rows: Vec<[String; 4]>,
}

impl People {
    fn new() -> Self {
        let column = |label: &str, width| GridColumn {
            label: label.into(),
            width,
            sortable: true,
            editor: None,
            filterable: false,
        };
        Self {
            columns: vec![
                column("Name", 160.0),
                column("City", 120.0),
                column("Age", 80.0),
                column("Notes", 200.0),
            ],
            rows: (0..50)
                .map(|row| {
                    [
                        format!("Person {row}"),
                        format!("City {}", row % 7),
                        format!("{}", 20 + row % 40),
                        format!("note {row}"),
                    ]
                })
                .collect(),
        }
    }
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
        self.rows[index][0].clone()
    }
}

impl GridModel for People {
    fn columns(&self) -> &[GridColumn] {
        &self.columns
    }
    fn cell(&self, row: usize, column: usize) -> String {
        self.rows[row][column].clone()
    }
    fn sort(&mut self, _: usize, _: SortDirection) -> bool {
        false
    }
}

/// What the application owns: the model and the grid's state, which
/// `GridMsg`s change in `update`.
struct Grid {
    model: People,
    grid: GridState,
}

fn grid_msg(message: GridMsg) -> Message<Grid> {
    act(move |s: &mut Grid| {
        s.grid.apply(&message);
        if let GridMsg::Sort(column, direction) = &message {
            s.model.sort(*column, *direction);
        }
    })
}

fn grid_view(state: &Grid, ui: &mut Ui<'_, Message<Grid>>) {
    ui.keyed("grid", |ui| {
        ui.data_grid(
            &state.model,
            &state.grid,
            VirtualListOptions::default(),
            grid_msg,
        );
    });
    ui.button("after");
}

struct App {
    driven: Driven<Grid>,
}

impl App {
    fn new() -> Self {
        Self {
            driven: Driven::new(
                ROOT,
                Grid {
                    model: People::new(),
                    grid: GridState::default(),
                },
                grid_view,
            ),
        }
    }

    fn frame(&mut self) {
        self.driven.frame();
    }

    /// A part of a header's column: among the scrolling cells, or else the
    /// frozen ones, which stand in the row itself.
    fn column_part(&self, column: usize, part: &[&str]) -> NodeId {
        let column = column.to_string();
        let find = |lead: &[&str]| {
            let mut path = lead.to_vec();
            path.push(&column);
            path.extend(part);
            self.driven.context.find(&path)
        };
        find(&["grid", "$header", "$scrolling", "$strip"])
            .or_else(|| find(&["grid", "$header"]))
            .unwrap()
    }

    fn header(&self, column: usize, part: &[&str]) -> NodeId {
        let mut path = vec!["$cell"];
        path.extend(part);
        self.column_part(column, &path)
    }

    /// A cell of the first body row, in the scrolling part.
    fn body_cell(&self, column: &str) -> NodeId {
        self.driven
            .context
            .find(&[
                "grid",
                "$rows",
                "item-0",
                "$cells",
                "$scrolling",
                "$strip",
                column,
            ])
            .unwrap()
    }

    fn sort_button(&self, column: usize) -> NodeId {
        self.header(column, &["$drop", "$drag", "$sort"])
    }

    /// Labels of the header cells, left to right.
    fn headers(&self) -> Vec<String> {
        let mut cells: Vec<(f32, String)> = (0..self.driven.state().model.columns.len())
            .filter_map(|column| {
                let column = column.to_string();
                let path = [
                    "grid",
                    "$header",
                    "$scrolling",
                    "$strip",
                    column.as_str(),
                    "$cell",
                    "$drop",
                    "$drag",
                    "$sort",
                ];
                let button = self.driven.context.node(self.driven.context.find(&path)?)?;
                Some((button.bounds.x, button.semantics.label.clone()))
            })
            .collect();
        cells.sort_by(|a, b| a.0.total_cmp(&b.0));
        cells.into_iter().map(|(_, label)| label).collect()
    }

    fn centre(&self, id: NodeId) -> Point {
        let bounds = self.driven.context.node(id).unwrap().bounds;
        Point {
            x: bounds.x + bounds.width / 2.0,
            y: bounds.y + bounds.height / 2.0,
        }
    }

    fn drag(&mut self, from: Point, to: Point) {
        self.driven.context.event(Event::pointer_moved(from));
        self.driven.context.event(Event::pointer_down());
        // In steps, as a hand would: drags start after a threshold.
        for step in 1..=4 {
            let t = step as f32 / 4.0;
            self.driven.context.event(Event::pointer_moved(Point {
                x: from.x + (to.x - from.x) * t,
                y: from.y + (to.y - from.y) * t,
            }));
            self.frame();
        }
        self.driven.context.event(Event::pointer_up());
        self.frame();
        self.frame();
    }

    /// Opens a header's menu from the keyboard, names the entries that are
    /// greyed out, and closes it.
    fn disabled_entries(&mut self, column: usize) -> Vec<String> {
        let button = self.sort_button(column);
        self.driven.context.action(button, Action::Focus);
        let press = |app: &mut Self, key| {
            app.driven.context.event(Event::KeyDown {
                key,
                modifiers: Modifiers::default(),
                repeat: false,
            });
            app.frame();
        };
        press(self, Key::ContextMenu);
        let popup = self.column_part(column, &["$popup"]);
        let disabled = self
            .driven
            .context
            .node(popup)
            .unwrap()
            .children
            .iter()
            .map(|entry| self.driven.context.node(*entry).unwrap().semantics.clone())
            .filter(|semantics| semantics.disabled)
            .map(|semantics| semantics.label)
            .collect();
        press(self, Key::Escape);
        disabled
    }

    /// Opens a header's menu from the keyboard and activates the entry with `label`.
    fn menu(&mut self, column: usize, label: &str) {
        let button = self.sort_button(column);
        self.driven.context.action(button, Action::Focus);
        self.driven.context.event(Event::KeyDown {
            key: Key::ContextMenu,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        self.frame();
        let popup = self.column_part(column, &["$popup"]);
        let entry = self
            .driven
            .context
            .node(popup)
            .unwrap()
            .children
            .iter()
            .copied()
            .find(|entry| self.driven.context.node(*entry).unwrap().semantics.label == label)
            .unwrap_or_else(|| panic!("no menu entry `{label}`"));
        assert!(
            self.driven.context.action(entry, Action::Activate),
            "{label}"
        );
        self.frame();
        self.frame();
    }
}

#[test]
fn column_state_arranges_moves_hides_and_survives_a_changed_model() {
    let mut columns = GridColumns::default();
    assert_eq!(columns.visible(4), [0, 1, 2, 3]);
    columns.move_before(4, 3, Some(0));
    assert_eq!(columns.visible(4), [3, 0, 1, 2]);
    columns.move_before(4, 3, None);
    assert_eq!(columns.visible(4), [0, 1, 2, 3]);
    assert!(columns.shift(4, 1, 1));
    assert_eq!(columns.visible(4), [0, 2, 1, 3]);
    assert!(!columns.shift(4, 0, -1), "already first");
    assert!(!columns.shift(4, 3, 1), "already last");

    // Shifting steps over hidden columns; the last visible one cannot be hidden.
    assert!(columns.hide(4, 2));
    assert_eq!(columns.visible(4), [0, 1, 3]);
    assert!(columns.shift(4, 0, 1));
    assert_eq!(columns.visible(4), [1, 0, 3]);
    assert!(columns.hide(4, 1) && columns.hide(4, 0));
    assert!(!columns.hide(4, 3));
    assert_eq!(columns.visible(4), [3]);
    columns.show_all();
    assert_eq!(columns.visible(4).len(), 4);

    // A model that lost or gained columns still gets a sane arrangement.
    columns.order = vec![9, 2, 2, 0];
    assert_eq!(columns.arranged(3), [2, 0, 1]);
    assert_eq!(columns.arranged(5), [2, 0, 1, 3, 4]);

    columns.set_width(1, 5.0);
    columns.set_width(2, f32::NAN);
    assert_eq!(columns.width(1, 100.0), GridColumns::MIN_WIDTH);
    assert_eq!(columns.width(2, 100.0), 100.0);
    columns.reset();
    assert_eq!(columns, GridColumns::default());
}

#[test]
fn reset_columns_goes_back_to_the_layout_the_application_started_with() {
    let mut state = GridState::default();
    state.columns.frozen = 2;
    state.columns.set_width(1, 90.0);
    let initial = state.columns.clone();
    state.apply(&GridMsg::FreezeColumns(0));
    state.apply(&GridMsg::ResizeColumn(1, 300.0));
    state.apply(&GridMsg::HideColumn(3));
    state.apply(&GridMsg::MoveColumn(vec![2, 0, 1, 3]));
    state.apply(&GridMsg::ResetColumns);
    assert_eq!(state.columns, initial);
    // A second change and reset come back to the same place.
    state.apply(&GridMsg::FreezeColumns(1));
    state.apply(&GridMsg::ResetColumns);
    assert_eq!(state.columns, initial);

    // Without a layout of the application's own, it is the model's.
    let mut plain = GridState::default();
    plain.apply(&GridMsg::FreezeColumns(2));
    plain.apply(&GridMsg::ResetColumns);
    assert_eq!(plain.columns, GridColumns::default());
}

#[test]
fn dragging_a_header_edge_resizes_its_column_and_the_cells_follow() {
    let mut app = App::new();
    let sizer = app.header(0, &["$size"]);
    let node = app.driven.context.node(sizer).unwrap();
    assert_eq!(node.semantics.role, Role::Splitter);
    assert_eq!(node.semantics.label, "Resize Name");
    assert!(!node.semantics.focusable, "the menu is the keyboard path");
    assert_eq!(node.numeric.unwrap().value, 160.0);

    let grab = app.centre(sizer);
    app.drag(
        grab,
        Point {
            x: grab.x + 60.0,
            ..grab
        },
    );
    assert_eq!(app.driven.state().grid.columns.width(0, 160.0), 220.0);
    let cell = app.body_cell("0");
    assert_eq!(app.driven.context.node(cell).unwrap().bounds.width, 220.0);
    let city = app.body_cell("1");
    assert_eq!(app.driven.context.node(city).unwrap().bounds.x, 220.0);

    // Far past the minimum stops at the minimum; assistive technology can set it too.
    let grab = app.centre(app.header(0, &["$size"]));
    app.drag(grab, Point { x: -500.0, ..grab });
    assert_eq!(
        app.driven.state().grid.columns.width(0, 160.0),
        GridColumns::MIN_WIDTH
    );
    let sizer = app.header(0, &["$size"]);
    assert!(app.driven.context.action(sizer, Action::SetNumber(300.0)));
    app.frame();
    assert_eq!(app.driven.state().grid.columns.width(0, 160.0), 300.0);
    // The other columns kept the model's widths.
    assert_eq!(app.driven.state().grid.columns.widths.len(), 1);
}

#[test]
fn dragging_a_header_onto_another_moves_the_column_and_a_click_still_sorts() {
    let mut app = App::new();
    assert_eq!(app.headers(), ["Name", "City", "Age", "Notes"]);
    // Toward the end: Name lands after Age.
    let from = app.centre(app.sort_button(0));
    let to = app.centre(app.sort_button(2));
    app.drag(from, to);
    assert_eq!(app.headers(), ["City", "Age", "Name", "Notes"]);
    assert_eq!(app.driven.state().grid.columns.order, [1, 2, 0, 3]);
    // Toward the start: Notes lands before City. Cells follow the headers.
    let from = app.centre(app.sort_button(3));
    let to = app.centre(app.sort_button(1));
    app.drag(from, to);
    assert_eq!(app.headers(), ["Notes", "City", "Age", "Name"]);
    let first = app.body_cell("3");
    assert_eq!(app.driven.context.node(first).unwrap().bounds.x, 0.0);
    assert_eq!(
        app.driven.context.node(first).unwrap().semantics.label,
        "note 0"
    );

    // A press and release without movement is still a click on the sort button.
    assert_eq!(app.driven.state().grid.sort, None, "a drag does not sort");
    let button = app.sort_button(1);
    let at = app.centre(button);
    app.driven.context.event(Event::pointer_moved(at));
    app.driven.context.event(Event::pointer_down());
    app.driven.context.event(Event::pointer_up());
    app.frame();
    assert_eq!(
        app.driven.state().grid.columns.order,
        [3, 1, 2, 0],
        "no move happened"
    );
    assert_eq!(
        app.driven.state().grid.sort,
        Some((1, SortDirection::Ascending))
    );
}

#[test]
fn every_column_operation_is_in_the_header_menu_for_the_keyboard() {
    let mut app = App::new();
    app.menu(0, "Move right");
    assert_eq!(app.headers(), ["City", "Name", "Age", "Notes"]);
    app.menu(0, "Move left");
    assert_eq!(app.headers(), ["Name", "City", "Age", "Notes"]);
    app.menu(1, "Wider");
    app.menu(1, "Wider");
    app.menu(1, "Narrower");
    assert_eq!(app.driven.state().grid.columns.width(1, 120.0), 140.0);
    app.menu(2, "Hide Age");
    assert_eq!(app.headers(), ["Name", "City", "Notes"]);
    let grid = app
        .driven
        .context
        .node(app.driven.context.find(&["grid"]).unwrap())
        .unwrap();
    assert_eq!(grid.collection.unwrap().columns, Some(3));
    app.menu(3, "Show all columns");
    assert_eq!(app.headers().len(), 4);
    app.menu(3, "Reset columns");
    assert_eq!(app.driven.state().grid.columns, GridColumns::default());

    // Entries that cannot apply are disabled rather than missing.
    assert_eq!(
        app.disabled_entries(0),
        ["Move left", "Show all columns", "Unfreeze columns"]
    );
}

#[test]
fn the_header_menu_freezes_and_unfreezes_and_greys_what_cannot_apply() {
    let mut app = App::new();
    let frozen = |app: &App| app.driven.state().grid.columns.frozen;
    // Freezing up to a column, and then up to that column again, or none.
    app.menu(1, "Freeze up to City");
    assert_eq!(frozen(&app), 2);
    assert_eq!(
        app.disabled_entries(1),
        ["Show all columns", "Freeze up to City"]
    );
    app.menu(1, "Unfreeze columns");
    assert_eq!(frozen(&app), 0);

    // A width at either end of its range cannot go further that way.
    app.driven
        .state_mut()
        .grid
        .columns
        .set_width(0, GridColumns::MAX_WIDTH);
    app.frame();
    assert_eq!(
        app.disabled_entries(0),
        ["Move left", "Wider", "Show all columns", "Unfreeze columns"]
    );
    app.driven
        .state_mut()
        .grid
        .columns
        .set_width(0, GridColumns::MIN_WIDTH);
    app.frame();
    assert_eq!(
        app.disabled_entries(0),
        [
            "Move left",
            "Narrower",
            "Show all columns",
            "Unfreeze columns"
        ]
    );

    // The last column left cannot be hidden, nor moved.
    app.driven.state_mut().grid.columns.set_width(0, 160.0);
    for (column, label) in [(1, "Hide City"), (2, "Hide Age"), (3, "Hide Notes")] {
        app.menu(column, label);
    }
    assert_eq!(app.headers(), ["Name"]);
    assert_eq!(
        app.disabled_entries(0),
        ["Move left", "Move right", "Hide Name", "Unfreeze columns"]
    );
}

#[test]
fn a_header_that_does_not_sort_is_a_header_like_the_others() {
    let mut app = App::new();
    app.driven.state_mut().model.columns[3].sortable = false;
    app.frame();
    let notes = app.sort_button(3);
    let node = app.driven.context.node(notes).unwrap();
    assert!(!node.semantics.disabled, "not greyed out");
    assert!(!node.semantics.focusable, "Tab passes it, as before");
    assert_eq!(node.semantics.role, Role::ColumnHeader);
    // A click there sorts nothing.
    let centre = app.centre(notes);
    app.driven.context.event(Event::pointer_moved(centre));
    app.driven.context.event(Event::pointer_down());
    app.driven.context.event(Event::pointer_up());
    app.frame();
    assert_eq!(app.driven.state().grid.sort, None);
    assert_eq!(app.headers()[3], "Notes");
}

#[test]
fn a_body_row_under_the_pointer_is_lit() {
    let mut app = App::new();
    let theme = app.driven.context.theme().clone();
    let row = app
        .driven
        .context
        .find(&["grid", "$rows", "item-2"])
        .unwrap();
    let fill = |app: &App| {
        let bounds = app.driven.context.node(row).unwrap().bounds;
        app.driven
            .context
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                glassmere_scene::Primitive::Quad { rect, color, .. } if *rect == bounds => {
                    Some(*color)
                }
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(fill(&app), theme.row);
    // Over a cell's text, the row is what the pointer is on.
    let cell = app.centre(row);
    app.driven.context.event(Event::pointer_moved(cell));
    app.frame();
    assert_ne!(fill(&app), theme.row);
    app.driven.context.event(Event::PointerLeft);
    app.frame();
    assert_eq!(fill(&app), theme.row);
}

#[test]
fn the_header_stays_one_tab_stop_per_column() {
    let mut app = App::new();
    let mut stops = Vec::new();
    for _ in 0..6 {
        app.driven.context.event(Event::KeyDown {
            key: Key::Tab,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        app.frame();
        let focused = app.driven.context.focused().unwrap();
        stops.push(
            app.driven
                .context
                .node(focused)
                .unwrap()
                .semantics
                .label
                .clone(),
        );
    }
    assert_eq!(&stops[..4], ["Name", "City", "Age", "Notes"]);
    assert_ne!(stops[4], stops[3], "then the rows, not more header parts");
}

/// No columns, or a column without a finite positive width, is a programming
/// error: a debug build panics, and a release build leaves the grid out and
/// reports it.
#[test]
fn a_grid_with_no_column_or_a_column_without_a_usable_width_is_a_programming_error() {
    const TEXT: &str = "grid columns need finite positive widths";
    type Edit = fn(&mut People);
    let cases: [(&str, Edit); 5] = [
        ("no column", |model| model.columns.clear()),
        ("zero", |model| model.columns[1].width = 0.0),
        ("negative", |model| model.columns[1].width = -5.0),
        ("NaN", |model| model.columns[1].width = f32::NAN),
        ("infinite", |model| model.columns[1].width = f32::INFINITY),
    ];
    for (name, edit) in cases {
        let mut model = People::new();
        edit(&mut model);
        let grid = Grid {
            model,
            grid: GridState::default(),
        };
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            Driven::new(ROOT, grid, grid_view)
        }));
        if cfg!(debug_assertions) {
            let panic = outcome.err().unwrap_or_else(|| panic!("{name}: no panic"));
            let message = panic.downcast_ref::<String>().map_or("", String::as_str);
            assert!(message.contains(TEXT), "{name}: {message}");
        } else {
            let driven = outcome.unwrap_or_else(|_| panic!("{name}: a release build panicked"));
            assert!(misuse_reported(&driven.context, TEXT), "{name}");
            assert!(driven.context.find(&["grid"]).is_none(), "{name}: left out");
        }
    }
}

#[test]
fn an_auto_width_grid_shows_its_cells_again_after_it_had_no_rows() {
    for style in [Style::default(), Style::default().grow(1.0)] {
        let mut driven = Driven::new(
            ROOT,
            Grid {
                model: People::new(),
                grid: GridState::default(),
            },
            move |state: &Grid, ui: &mut Ui<'_, Message<Grid>>| {
                let options = VirtualListOptions {
                    style: style.clone(),
                    ..VirtualListOptions::default()
                };
                ui.keyed("grid", |ui| {
                    ui.data_grid(&state.model, &state.grid, options, grid_msg);
                });
            },
        );
        let cell = [
            "grid",
            "$rows",
            "item-0",
            "$cells",
            "$scrolling",
            "$strip",
            "0",
        ];
        for _ in 0..4 {
            driven.frame();
        }
        assert!(driven.context.find(&cell).is_some(), "at the start");
        let rows = core::mem::take(&mut driven.state_mut().model.rows);
        for _ in 0..4 {
            driven.frame();
        }
        driven.state_mut().model.rows = rows;
        for _ in 0..4 {
            driven.frame();
        }
        assert!(driven.context.find(&cell).is_some(), "with rows again");
    }
}
