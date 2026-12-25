//! Two quick clicks: a row takes them as it takes Enter, and an event area and
//! a widget of the application's own hear `UiEvent::DoubleClick`.
mod support;

use glassmere_core::app::Action;
use glassmere_core::{
    Action as Assistive, AreaBuilder, Button, CustomWidget, DialogOptions, Event, EventArea,
    GridColumn, GridModel, GridMsg, GridState, ItemId, Length, ListModel, ListState, Modifiers,
    PointerButton, Role, Semantics, SortDirection, Style, TouchPhase, TreeItem, TreeModel, Ui,
    UiEvent, VirtualListOptions, WidgetBuilder,
};
use glassmere_core::{CellEditor, CellValue, CoreError};
use glassmere_scene::{Point, Size};
use std::time::Duration;
use support::{Driven, act, bounds, center, heard_down, heard_moved, heard_up};

const ROOT: Size = Size::new(400.0, 400.0);

/// A press and release at `point`, `now` milliseconds in, and the frames that
/// answer them.
fn click_at<S>(driven: &mut Driven<S>, now: u64, point: Point) {
    driven.context.set_now(Duration::from_millis(now));
    support::click(&mut driven.context, point);
    settle(driven);
}

fn beside(at: Point, by: f32) -> Point {
    Point { x: at.x + by, ..at }
}

/// A finger that taps `point`.
fn tap_at<S>(driven: &mut Driven<S>, now: u64, point: Point) {
    for (phase, now) in [(TouchPhase::Started, now), (TouchPhase::Ended, now + 40)] {
        driven.context.set_now(Duration::from_millis(now));
        driven.context.event(Event::Touch {
            id: now / 1000,
            phase,
            position: point,
            force: None,
            pen: None,
        });
        settle(driven);
    }
}

/// What a grid sends for an input comes a frame or two after it.
fn settle<S>(driven: &mut Driven<S>) {
    for _ in 0..3 {
        driven.frame();
    }
}

// Rows

/// A folder with a file in it, and a file, which is all there is.
struct Files {
    model: TreeModel,
    list: ListState,
    tree: bool,
    heard: Vec<GridMsg>,
}

const FOLDER: ItemId = ItemId(1);
const INSIDE: ItemId = ItemId(2);
const FILE: ItemId = ItemId(3);

fn files(tree: bool) -> Driven<Files> {
    let mut inside = TreeItem::new(INSIDE, "inside.txt");
    inside.parent = Some(FOLDER);
    let mut model = TreeModel::new(vec![
        TreeItem::new(FOLDER, "folder"),
        inside,
        TreeItem::new(FILE, "file.txt"),
    ])
    .unwrap();
    model.set_expanded(FOLDER, true);
    let state = Files {
        model,
        list: ListState::default(),
        tree,
        heard: Vec::new(),
    };
    Driven::new(ROOT, state, |state, ui| {
        let options = VirtualListOptions {
            height: 200.0,
            row_height: 30.0,
            ..VirtualListOptions::default()
        };
        ui.keyed("rows", |ui| {
            if state.tree {
                ui.tree_view(&state.model, &state.list, options, files_msg);
            } else {
                ui.virtual_list(&state.model, &state.list, options, files_msg);
            }
        });
    })
}

fn files_msg(message: GridMsg) -> Action<Files> {
    act(move |s: &mut Files| {
        match message {
            GridMsg::Select(id) => s.list.select(Some(id)),
            GridMsg::Expand { row, open } => {
                s.model.set_expanded(row, open);
            }
            _ => {}
        }
        s.heard.push(message.clone());
    })
}

/// The middle of the row of `item`.
fn row<S>(driven: &Driven<S>, item: ItemId) -> Point {
    center(&driven.context, &["rows", &format!("item-{}", item.0)])
}

#[test]
fn a_double_click_on_a_row_activates_it_after_it_is_selected() {
    for tree in [false, true] {
        let mut driven = files(tree);
        let at = row(&driven, FILE);
        click_at(&mut driven, 1000, at);
        assert_eq!(driven.state().heard, [GridMsg::Select(FILE)]);
        click_at(&mut driven, 1399, at);
        let twice = [
            GridMsg::Select(FILE),
            GridMsg::Select(FILE),
            GridMsg::Activate(FILE),
        ];
        assert_eq!(driven.state().heard, twice, "tree: {tree}");
        // A third click is no second double click.
        click_at(&mut driven, 1500, at);
        assert_eq!(driven.state().heard[3..], [GridMsg::Select(FILE)]);
    }
}

#[test]
fn two_clicks_before_a_frame_activate_the_row_too() {
    let mut driven = files(false);
    let at = row(&driven, FILE);
    support::click(&mut driven.context, at);
    support::click(&mut driven.context, at);
    settle(&mut driven);
    let heard = &driven.state().heard;
    assert_eq!(heard.last(), Some(&GridMsg::Activate(FILE)), "{heard:?}");
}

#[test]
fn two_clicks_that_are_no_double_click_only_select() {
    let clicked = |again: &dyn Fn(&mut Driven<Files>, Point)| {
        let mut driven = files(false);
        let at = row(&driven, FILE);
        click_at(&mut driven, 1000, at);
        again(&mut driven, at);
        driven.state().heard.clone()
    };
    // Too late, and too far away on the same row.
    let late = clicked(&|driven, at| click_at(driven, 1400, at));
    assert_eq!(late, [GridMsg::Select(FILE), GridMsg::Select(FILE)]);
    let far = clicked(&|driven, at| click_at(driven, 1100, beside(at, 4.0)));
    assert_eq!(far, [GridMsg::Select(FILE), GridMsg::Select(FILE)]);
    // The second press is let go beside the row.
    let dragged = clicked(&|driven, at| {
        driven.context.set_now(Duration::from_millis(1100));
        driven.context.event(Event::pointer_down());
        driven.context.event(Event::pointer_moved(Point {
            y: at.y + 60.0,
            ..at
        }));
        driven.context.event(Event::pointer_up());
        settle(driven);
    });
    assert_eq!(dragged, [GridMsg::Select(FILE)]);

    // On either side of the line between two rows.
    let mut driven = files(false);
    let below = bounds(&driven.context, &["rows", "item-3"]);
    for (now, y) in [(1000, below.y - 1.0), (1100, below.y + 1.0)] {
        click_at(&mut driven, now, Point { x: 50.0, y });
    }
    assert_eq!(
        driven.state().heard,
        [GridMsg::Select(INSIDE), GridMsg::Select(FILE)]
    );

    // Assistive technology has another way to open a row: Enter.
    let mut driven = files(false);
    let id = driven.context.find(&["rows", "item-3"]).unwrap();
    for _ in 0..2 {
        assert!(driven.context.action(id, Assistive::Activate));
        settle(&mut driven);
    }
    assert_eq!(
        driven.state().heard,
        [GridMsg::Select(FILE), GridMsg::Select(FILE)]
    );
}

#[test]
fn a_double_click_on_the_expander_of_a_tree_row_opens_and_closes_it_only() {
    let mut driven = files(true);
    let folder = bounds(&driven.context, &["rows", "item-1"]);
    let expander = Point {
        x: folder.x + 10.0,
        y: folder.y + folder.height / 2.0,
    };
    for now in [1000, 1100] {
        click_at(&mut driven, now, expander);
    }
    let folder = |open| GridMsg::Expand { row: FOLDER, open };
    assert_eq!(
        driven.state().heard,
        [
            GridMsg::Select(FOLDER),
            folder(false),
            GridMsg::Select(FOLDER),
            folder(true)
        ]
    );
}

#[test]
fn a_double_tap_activates_a_row_and_a_tap_after_a_double_click_does_not() {
    let mut driven = files(false);
    let at = row(&driven, FILE);
    for now in [1000, 1200] {
        tap_at(&mut driven, now, at);
    }
    let twice = [
        GridMsg::Select(FILE),
        GridMsg::Select(FILE),
        GridMsg::Activate(FILE),
    ];
    assert_eq!(driven.state().heard, twice);

    let mut driven = files(false);
    for now in [1000, 1100] {
        click_at(&mut driven, now, at);
    }
    tap_at(&mut driven, 5000, at);
    assert_eq!(driven.state().heard[..3], twice);
    assert_eq!(driven.state().heard[3..], [GridMsg::Select(FILE)]);
}

// A data grid

/// Three rows of a name that is edited, a number that is not and a switch.
struct Table {
    columns: Vec<GridColumn>,
    on: [bool; 3],
    grid: GridState,
    heard: Vec<GridMsg>,
}

impl ListModel for Table {
    fn len(&self) -> usize {
        self.on.len()
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        Some(id.0 as usize).filter(|index| *index < self.len())
    }
    fn label(&self, index: usize) -> String {
        format!("Row {index}")
    }
}

impl GridModel for Table {
    fn columns(&self) -> &[GridColumn] {
        &self.columns
    }
    fn cell(&self, row: usize, column: usize) -> String {
        format!("{row}, {column}")
    }
    fn sort(&mut self, _: usize, _: SortDirection) -> bool {
        false
    }
    fn value(&self, row: usize, column: usize) -> CellValue {
        match column {
            2 => CellValue::Bool(self.on[row]),
            _ => CellValue::Text(self.cell(row, column)),
        }
    }
    fn set_cell(&mut self, row: usize, _: usize, value: CellValue) -> Result<(), CoreError> {
        if let CellValue::Bool(on) = value {
            self.on[row] = on;
        }
        Ok(())
    }
}

fn table() -> Driven<Table> {
    let state = Table {
        columns: vec![
            GridColumn::new("Name", 100.0).editor(CellEditor::Text),
            GridColumn::new("Id", 100.0),
            GridColumn::new("On", 100.0).editor(CellEditor::Bool),
        ],
        on: [false; 3],
        grid: GridState::default(),
        heard: Vec::new(),
    };
    let mut driven = Driven::new(ROOT, state, |state, ui| {
        ui.keyed("grid", |ui| {
            ui.data_grid(state, &state.grid, VirtualListOptions::default(), |heard| {
                act(move |s: &mut Table| {
                    s.grid.apply(&heard);
                    if let GridMsg::Edit { row, column, value } = &heard {
                        let row = s.index_of(*row).unwrap();
                        s.set_cell(row, *column, value.clone()).unwrap();
                    }
                    s.heard.push(heard.clone());
                })
            });
        });
    });
    // A grid has its cursor from its second declaration on.
    settle(&mut driven);
    driven
}

fn cell(driven: &Driven<Table>, row: usize, column: usize) -> Point {
    let (row, column) = (format!("item-{row}"), column.to_string());
    let path = ["grid", "$rows", &row, "$cells", "$scrolling", "$strip"];
    center(&driven.context, &[&path[..], &[&column]].concat())
}

#[test]
fn a_double_click_in_a_grid_edits_the_cell_or_activates_the_row_as_enter_does() {
    let row = ItemId(1);
    // A cell that is not edited, by the mouse and by a finger.
    for click in [click_at, tap_at] {
        let mut driven = table();
        let at = cell(&driven, 1, 1);
        for now in [1000, 1200] {
            click(&mut driven, now, at);
        }
        let selected = GridMsg::Select(row);
        assert_eq!(
            driven.state().heard,
            [selected.clone(), selected, GridMsg::Activate(row)]
        );
    }

    // One that is: the second press opens its editor.
    let mut driven = table();
    let at = cell(&driven, 1, 0);
    for now in [1000, 1200] {
        click_at(&mut driven, now, at);
    }
    let editor = [
        "grid",
        "$rows",
        "item-1",
        "$cells",
        "$scrolling",
        "$strip",
        "$edit",
    ];
    let editor = driven.context.find(&editor);
    assert!(editor.is_some());
    assert_eq!(driven.context.focused(), editor);
    let activated = |heard: &GridMsg| matches!(heard, GridMsg::Activate(_));
    assert!(!driven.state().heard.iter().any(activated));

    // And a switch, which is turned once.
    let mut driven = table();
    let at = cell(&driven, 1, 2);
    for now in [1000, 1200] {
        click_at(&mut driven, now, at);
    }
    let heard = &driven.state().heard;
    assert_eq!(driven.state().on, [false, true, false], "{heard:?}");
    assert!(!driven.state().heard.iter().any(activated));
}

#[test]
fn a_double_click_across_two_cells_goes_by_the_one_it_ends_on() {
    // The second press moves the cursor from a cell that is edited to one
    // that is not, and the other way round.
    for (first, second, activates) in [(-1.0, 1.0, true), (1.0, -1.0, false)] {
        let mut driven = table();
        let row = ["grid", "$rows", "item-1"];
        let cells = [&row[..], &["$cells", "$scrolling", "$strip", "1"]].concat();
        let edge = bounds(&driven.context, &cells);
        for (now, by) in [(1000, first), (1200, second)] {
            let at = Point {
                x: edge.x + by,
                y: edge.y + 5.0,
            };
            click_at(&mut driven, now, at);
        }
        let heard = &driven.state().heard;
        let activated = heard.contains(&GridMsg::Activate(ItemId(1)));
        assert_eq!(activated, activates, "{heard:?}");
    }
}

// Areas and widgets

#[derive(Clone, Debug, PartialEq)]
enum Heard {
    Outer(UiEvent),
    Inner(UiEvent),
    Click,
}

#[derive(Default)]
struct Page {
    outer: EventArea,
    inner: EventArea,
    /// Which of two contents the inner area shows, and whether a click shows
    /// the other one.
    other: bool,
    turns: bool,
    /// Whether a press opens a dialog over the page.
    asks: bool,
    asking: bool,
    heard: Vec<Heard>,
}

impl Page {
    fn new(outer: EventArea, inner: EventArea) -> Self {
        Self {
            outer,
            inner,
            ..Self::default()
        }
    }

    /// The double clicks heard, by which area.
    fn doubles(&self) -> Vec<&'static str> {
        let who = |heard: &Heard| match heard {
            Heard::Outer(UiEvent::DoubleClick { .. }) => Some("outer"),
            Heard::Inner(UiEvent::DoubleClick { .. }) => Some("inner"),
            _ => None,
        };
        self.heard.iter().filter_map(who).collect()
    }
}

/// A button in an area in another area, a little way from the corner of the
/// window.
fn page(state: &Page, ui: &mut Ui<'_, Action<Page>>) {
    let area = |area, heard: fn(UiEvent) -> Heard| {
        AreaBuilder::new(area).on_event(move |event| {
            Some(act(move |s: &mut Page| {
                s.asking |= s.asks && matches!(event, UiEvent::PointerDown { .. });
                s.heard.push(heard(event.clone()));
            }))
        })
    };
    let sized = |width, height| {
        Style::default()
            .width(Length::Px(width))
            .height(Length::Px(height))
    };
    ui.container(sized(10.0, 30.0), |_| {});
    ui.keyed("outer", |ui| {
        ui.event_area(Style::default(), area(state.outer, Heard::Outer), |ui| {
            let key = if state.other { "other" } else { "inner" };
            ui.keyed(key, |ui| {
                let style = Style::default().padding(20.0);
                ui.event_area(style, area(state.inner, Heard::Inner), |ui| {
                    ui.keyed("press", |ui| {
                        ui.button(Button::new("Press").style(sized(100.0, 40.0)).on_click(act(
                            |s: &mut Page| {
                                s.other ^= s.turns;
                                s.heard.push(Heard::Click);
                            },
                        )));
                    });
                });
            });
        });
    });
    let options = DialogOptions::new("Sure?");
    let close = |_| act(|s: &mut Page| s.asking = false);
    ui.dialog("ask", state.asking, options, close, |ui| {
        ui.label("Sure?");
    });
}

fn driven(state: Page) -> (Driven<Page>, Point) {
    let driven = Driven::new(ROOT, state, page);
    let button = center(&driven.context, &["outer", "inner", "press"]);
    (driven, button)
}

/// The page with an outer area that only watches the pointer.
fn watched() -> (Driven<Page>, Point) {
    driven(Page::new(EventArea::pointer(), EventArea::default()))
}

#[test]
fn an_area_hears_a_double_click_after_the_second_click_was_answered() {
    let (mut driven, button) = watched();
    let corner = bounds(&driven.context, &["outer"]);
    assert!(corner.y > 0.0);
    let local = Point {
        x: button.x - corner.x,
        y: button.y - corner.y,
    };
    let once = [
        Heard::Outer(heard_moved(local)),
        Heard::Outer(heard_down(local)),
        Heard::Outer(heard_up(local)),
        Heard::Click,
    ];
    let twice = Heard::Outer(UiEvent::DoubleClick {
        position: local,
        modifiers: Modifiers::default(),
    });
    let expected: Vec<Heard> = once.iter().chain(&once).chain([&twice]).cloned().collect();
    for now in [1000, 1399] {
        click_at(&mut driven, now, button);
    }
    assert_eq!(driven.state().heard, expected);

    // Nor does it matter how many frames there were.
    driven.state_mut().heard.clear();
    driven.context.set_now(Duration::from_millis(5000));
    support::click(&mut driven.context, button);
    support::click(&mut driven.context, button);
    driven.frame();
    assert_eq!(driven.state().heard, expected);
}

#[test]
fn a_double_click_has_the_modifiers_of_its_second_release() {
    let (mut driven, button) = watched();
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    click_at(&mut driven, 1000, button);
    driven.context.event(Event::pointer_down());
    driven.context.event(Event::PointerUp {
        button: PointerButton::Primary,
        modifiers: shift,
    });
    driven.frame();
    let heard = driven.state().heard.last();
    assert!(
        matches!(heard, Some(Heard::Outer(UiEvent::DoubleClick { modifiers, .. })) if *modifiers == shift),
        "{heard:?}"
    );
}

#[test]
fn only_two_quick_clicks_on_one_spot_are_a_double_click() {
    type Again = fn(&mut Driven<Page>, Point);
    let cases: [(&str, Again, usize); 6] = [
        ("in time", |d, at| click_at(d, 1399, at), 1),
        ("late", |d, at| click_at(d, 1400, at), 0),
        ("beside it", |d, at| click_at(d, 1100, beside(at, 4.0)), 0),
        (
            "a third time",
            |d, at| {
                click_at(d, 1100, at);
                click_at(d, 1200, at);
            },
            1,
        ),
        (
            "and drags away",
            |d, at| {
                d.context.set_now(Duration::from_millis(1100));
                d.context.event(Event::pointer_down());
                d.context.event(Event::pointer_moved(beside(at, 9.0)));
                d.context.event(Event::pointer_up());
                settle(d);
            },
            0,
        ),
        (
            "and leaves the window",
            |d, _| {
                d.context.set_now(Duration::from_millis(1100));
                d.context.event(Event::pointer_down());
                d.context.event(Event::FocusLost);
                d.context.event(Event::pointer_up());
                settle(d);
            },
            0,
        ),
    ];
    for (name, again, doubles) in cases {
        let (mut driven, button) = watched();
        click_at(&mut driven, 1000, button);
        again(&mut driven, button);
        assert_eq!(driven.state().doubles().len(), doubles, "{name}");
    }
}

#[test]
fn neither_a_drag_nor_another_button_begins_a_double_click() {
    let (mut driven, button) = watched();
    let away = beside(button, 9.0);
    for event in [
        Event::pointer_moved(button),
        Event::pointer_down(),
        Event::pointer_moved(away),
        Event::pointer_up(),
    ] {
        driven.context.event(event);
    }
    support::click(&mut driven.context, button);
    driven.frame();
    assert_eq!(driven.state().doubles().len(), 0);
    support::click(&mut driven.context, button);
    driven.frame();
    assert_eq!(driven.state().doubles().len(), 1);

    let (mut driven, spot) = watched();
    driven.context.event(Event::pointer_moved(spot));
    let (button, modifiers) = (PointerButton::Secondary, Modifiers::default());
    for _ in 0..2 {
        (driven.context).event(Event::PointerDown { button, modifiers });
        (driven.context).event(Event::PointerUp { button, modifiers });
    }
    driven.frame();
    assert_eq!(driven.state().doubles().len(), 0);
}

#[test]
fn the_areas_that_heard_both_presses_hear_the_double_click() {
    let watching = EventArea::pointer();
    let keeping = watching.capturing().consuming();
    for (outer, inner, who) in [
        (watching, watching, &["inner", "outer"][..]),
        (watching, watching.consuming(), &["inner"]),
        (watching.capturing(), watching, &["outer", "inner"]),
        (keeping, watching, &["outer"]),
        (EventArea::keyboard(), watching, &["inner"]),
    ] {
        let (mut driven, button) = driven(Page::new(outer, inner));
        for now in [1000, 1200] {
            click_at(&mut driven, now, button);
        }
        assert_eq!(driven.state().doubles(), who, "{outer:?} {inner:?}");
    }

    // The first click puts something else under the pointer, which was clicked
    // once. What holds both was clicked twice.
    let turning = Page {
        turns: true,
        ..Page::new(watching, watching)
    };
    let (mut driven, button) = driven(turning);
    for now in [1000, 1200] {
        click_at(&mut driven, now, button);
    }
    assert_eq!(driven.state().doubles(), ["outer"]);
}

#[test]
fn a_dialog_that_the_second_press_opens_ends_the_double_click() {
    let (mut driven, button) = watched();
    click_at(&mut driven, 1000, button);
    driven.state_mut().asks = true;
    click_press(&mut driven, 1100);
    assert!(driven.state().asking);
    driven.context.event(Event::pointer_up());
    settle(&mut driven);
    assert_eq!(driven.state().doubles().len(), 0);
}

/// A press that is held while the view answers it.
fn click_press(driven: &mut Driven<Page>, now: u64) {
    driven.context.set_now(Duration::from_millis(now));
    driven.context.event(Event::pointer_down());
    settle(driven);
}

#[test]
fn a_double_tap_is_a_double_click_to_an_area_and_to_a_widget_that_a_finger_drives() {
    for (away, doubles) in [(0.0, 1), (20.0, 1), (30.0, 0)] {
        let (mut driven, button) = watched();
        tap_at(&mut driven, 1000, button);
        tap_at(&mut driven, 1200, beside(button, away));
        assert_eq!(driven.state().doubles().len(), doubles, "{away} away");
    }
    for role in [Role::Group, Role::Button] {
        let mut driven = Driven::new(ROOT, Vec::new(), move |_: &Vec<UiEvent>, ui| {
            ui.keyed("board", |ui| {
                let board = WidgetBuilder::new(move |_| CustomWidget {
                    size: Size::new(200.0, 100.0),
                    semantics: Semantics {
                        role,
                        label: "Board".into(),
                        ..Semantics::default()
                    },
                    input: EventArea::pointer(),
                    ..CustomWidget::default()
                });
                ui.widget(
                    Style::default(),
                    board.on_event(|event| {
                        Some(act(move |heard: &mut Vec<UiEvent>| {
                            heard.push(event.clone());
                        }))
                    }),
                );
            });
        });
        let at = center(&driven.context, &["board"]);
        let twice = UiEvent::DoubleClick {
            position: Point { x: 100.0, y: 50.0 },
            modifiers: Modifiers::default(),
        };
        for click in [click_at, tap_at] {
            driven.state_mut().clear();
            let start = driven.context.now().as_millis() as u64 + 5000;
            click(&mut driven, start, at);
            assert!(!driven.state().contains(&twice), "{role:?}");
            click(&mut driven, start + 200, at);
            assert_eq!(driven.state().last(), Some(&twice), "{role:?}");
        }
    }
}
