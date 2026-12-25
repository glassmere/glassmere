mod support;

use glassmere_core::app::Action as Message;
use glassmere_core::{
    Action, Button, Direction, Event, Key, Modifiers, NodeId, NumberOptions, PropertyGrid,
    PropertyGridOptions, PropertyGridState, PropertyMsg, Role, Style, TextEdit, Ui,
};
use glassmere_scene::{Color, Point, Size};
use support::{Driven, act, center, misuse_reported, shows};

const ROOT: Size = Size::new(640.0, 900.0);

struct Shape {
    width: f64,
    visible: bool,
    name: String,
    align: usize,
    fill: Color,
    top: f64,
}

/// What the application owns: the shape, the grid's own state, and the
/// paths of the values that changed, in order.
struct Settings {
    shape: Shape,
    grid: PropertyGridState,
    changed: Vec<String>,
    values: [f64; 12],
    clicks: u32,
}

fn property_msg(message: PropertyMsg) -> Message<Settings> {
    act(move |s: &mut Settings| {
        s.grid.apply(&message);
        match &message {
            PropertyMsg::Number { path, value } => {
                match path.as_str() {
                    "Layout/Width" => s.shape.width = *value,
                    "Layout/Margins/Top" => s.shape.top = *value,
                    _ => {}
                }
                s.changed.push(path.clone());
            }
            PropertyMsg::Bool { path, value } => {
                s.shape.visible = *value;
                s.changed.push(path.clone());
            }
            PropertyMsg::Text { path, value } => {
                s.shape.name.clone_from(value);
                s.changed.push(path.clone());
            }
            PropertyMsg::Choice { path, value } => {
                s.shape.align = *value;
                s.changed.push(path.clone());
            }
            PropertyMsg::Color { path, value } => {
                s.shape.fill = *value;
                s.changed.push(path.clone());
            }
            _ => {}
        }
    })
}

fn settings_view(state: &Settings, ui: &mut Ui<'_, Message<Settings>>) {
    ui.keyed("grid", |ui| {
        ui.property_grid(
            &state.grid,
            PropertyGridOptions::new("Shape"),
            property_msg,
            |grid| {
                grid.group("Layout", |grid| {
                    grid.default(100.0).number(
                        "Width",
                        state.shape.width,
                        NumberOptions::default().range(0.0, 500.0).suffix(" px"),
                    );
                    grid.choice("Align", state.shape.align, &["Start", "Center", "End"]);
                    grid.group("Margins", |grid| {
                        grid.number("Top", state.shape.top, NumberOptions::default());
                    });
                });
                grid.group("Appearance", |grid| {
                    grid.default(true).bool("Visible", state.shape.visible);
                    grid.text("Name", &state.shape.name);
                    grid.color("Fill", state.shape.fill);
                    grid.custom("Clicks", |ui, label| {
                        ui.keyed("button", |ui| {
                            ui.button(
                                Button::new(label).on_click(act(|s: &mut Settings| s.clicks += 1)),
                            )
                        });
                    });
                    grid.readonly("Kind", "Rectangle");
                });
            },
        );
    });
}

fn settings() -> Settings {
    Settings {
        shape: Shape {
            width: 120.0,
            visible: true,
            name: "Card".into(),
            align: 1,
            fill: Color::rgb(0x1a, 0x9c, 0x8f),
            top: 4.0,
        },
        grid: PropertyGridState::default(),
        changed: Vec::new(),
        values: [0.0; 12],
        clicks: 0,
    }
}

struct App {
    driven: Driven<Settings>,
    /// How many entries of `Settings::changed` `changed` has returned.
    seen: usize,
}

impl App {
    fn new() -> Self {
        Self {
            driven: Driven::new(ROOT, settings(), settings_view),
            seen: 0,
        }
    }

    fn frame(&mut self) {
        self.driven.frame();
    }

    /// The paths changed since the last call: what the view would have
    /// reported as `changed`. Reads without `state_mut`, which would make the
    /// next frame declare and reset an open draft.
    fn changed(&mut self) -> Vec<String> {
        let state = self.driven.state();
        let new = state.changed[self.seen..].to_vec();
        self.seen = state.changed.len();
        new
    }

    fn find(&self, path: &[&str]) -> Option<NodeId> {
        let mut full = vec!["grid", "$rows"];
        full.extend(path);
        self.driven.context.find(&full)
    }

    fn click(&mut self, id: NodeId) {
        let bounds = self.driven.context.node(id).unwrap().bounds;
        self.driven.context.event(Event::pointer_moved(Point {
            x: bounds.x + bounds.width / 2.0,
            y: bounds.y + bounds.height / 2.0,
        }));
        self.driven.context.event(Event::pointer_down());
        self.driven.context.event(Event::pointer_up());
    }

    fn retype(&mut self, id: NodeId, text: &str) {
        self.driven.context.action(id, Action::Focus);
        self.driven.context.event(Event::Text(TextEdit::SelectAll));
        self.driven
            .context
            .event(Event::Text(TextEdit::Insert(text.into())));
    }
}

#[test]
fn rows_bind_values_line_up_with_the_header_and_report_changes_by_path() {
    let mut app = App::new();
    // Every editor carries the property's name for assistive technology.
    let width = app
        .find(&["group:Layout", "row:Width", "$editor", "$value", "$field"])
        .unwrap();
    let node = app.driven.context.node(width).unwrap();
    assert_eq!(
        (node.semantics.role, node.semantics.label.as_str()),
        (Role::SpinButton, "Width")
    );
    let visible = app
        .find(&["group:Appearance", "row:Visible", "$editor", "$value"])
        .unwrap();
    let node = app.driven.context.node(visible).unwrap();
    assert_eq!(
        (node.semantics.role, node.semantics.label.as_str()),
        (Role::Checkbox, "Visible")
    );
    assert_eq!(node.checked, Some(true));

    // The value column starts where the header's second pane does, at every depth.
    let header = app
        .driven
        .context
        .find(&["grid", "$columns", "$second"])
        .unwrap();
    let header = app.driven.context.node(header).unwrap().bounds.x;
    for path in [
        vec!["group:Layout", "row:Width", "$editor"],
        vec!["group:Layout", "group:Margins", "row:Top", "$editor"],
        vec!["group:Appearance", "row:Kind", "$editor"],
    ] {
        let editor = app
            .driven
            .context
            .node(app.find(&path).unwrap())
            .unwrap()
            .bounds;
        assert!(
            (editor.x - header).abs() < 0.5,
            "{path:?}: {} vs {header}",
            editor.x
        );
    }

    // A number commits on Enter and reports its path.
    app.retype(width, "250");
    app.frame();
    assert!(app.changed().is_empty());
    app.driven.context.event(Event::KeyDown {
        key: Key::Enter,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    app.frame();
    assert_eq!(app.changed(), ["Layout/Width"]);
    assert_eq!(app.driven.state().shape.width, 250.0);

    app.click(visible);
    app.frame();
    assert_eq!(app.changed(), ["Appearance/Visible"]);
    assert!(!app.driven.state().shape.visible);

    let name = app
        .find(&["group:Appearance", "row:Name", "$editor", "$value"])
        .unwrap();
    app.retype(name, "Badge");
    app.frame();
    assert_eq!(app.changed(), ["Appearance/Name"]);
    assert_eq!(app.driven.state().shape.name, "Badge");

    // A custom row declares the application's own widgets with its messages.
    let clicks = app
        .find(&["group:Appearance", "row:Clicks", "$editor", "button"])
        .unwrap();
    assert_eq!(
        app.driven.context.node(clicks).unwrap().semantics.label,
        "Clicks"
    );
    app.click(clicks);
    app.frame();
    assert_eq!(app.driven.state().clicks, 1);
    assert!(app.changed().is_empty(), "a custom row reports no path");
}

#[test]
fn reset_restores_the_default_and_is_enabled_only_while_the_value_differs() {
    let mut app = App::new();
    let reset = app.find(&["group:Layout", "row:Width", "$reset"]).unwrap();
    let node = app.driven.context.node(reset).unwrap();
    assert!(!node.semantics.disabled, "120 differs from the default 100");
    assert_eq!(node.description.as_deref(), Some("Reset Width"));
    app.click(reset);
    app.frame();
    assert_eq!(app.changed(), ["Layout/Width"]);
    assert_eq!(app.driven.state().shape.width, 100.0);
    app.frame();
    assert!(app.driven.context.node(reset).unwrap().semantics.disabled);
    // Rows without a default have no button.
    assert!(app.find(&["group:Layout", "row:Align", "$reset"]).is_none());
    // Visible is at its default, so its button is there but switched off.
    let reset = app
        .find(&["group:Appearance", "row:Visible", "$reset"])
        .unwrap();
    assert!(app.driven.context.node(reset).unwrap().semantics.disabled);
}

#[test]
fn groups_collapse_and_the_filter_opens_matches_and_hides_the_rest() {
    let mut app = App::new();
    let header = app.find(&["group:Layout", "$header"]).unwrap();
    assert_eq!(
        app.driven
            .context
            .node(header)
            .unwrap()
            .description
            .as_deref(),
        Some("Collapse Layout")
    );
    app.click(header);
    app.frame();
    app.frame();
    assert!(app.driven.state().grid.collapsed.contains("Layout"));
    assert!(app.find(&["group:Layout", "row:Width"]).is_none());
    assert!(app.find(&["group:Appearance", "row:Name"]).is_some());

    // A filter looks inside collapsed groups and hides groups with no match.
    app.driven.state_mut().grid.filter = "top".into();
    app.frame();
    assert!(
        app.find(&["group:Layout", "group:Margins", "row:Top"])
            .is_some()
    );
    assert!(app.find(&["group:Layout", "row:Width"]).is_none());
    assert!(app.find(&["group:Appearance"]).is_none());
    // A group's own name shows all of its rows.
    app.driven.state_mut().grid.filter = " APPEAR ".into();
    app.frame();
    assert!(app.find(&["group:Layout"]).is_none());
    for row in [
        "row:Visible",
        "row:Name",
        "row:Fill",
        "row:Clicks",
        "row:Kind",
    ] {
        assert!(app.find(&["group:Appearance", row]).is_some(), "{row}");
    }
    // Clearing the filter brings the collapsed state back.
    app.driven.state_mut().grid.filter.clear();
    app.frame();
    assert!(app.find(&["group:Layout", "row:Width"]).is_none());
    assert!(app.find(&["group:Layout", "$header"]).is_some());
}

#[test]
#[cfg_attr(
    debug_assertions,
    should_panic(expected = "property `Width` holds a f64 but its default is a i32")
)]
fn a_default_of_the_wrong_type_is_a_programming_error_with_a_clear_message() {
    fn view(_: &Settings, ui: &mut Ui<'_, Message<Settings>>) {
        ui.keyed("grid", |ui| {
            ui.property_grid(
                &PropertyGridState::default(),
                PropertyGridOptions::default(),
                property_msg,
                |grid| {
                    grid.default(100)
                        .number("Width", 1.0, NumberOptions::default());
                },
            );
        });
    }
    let driven = Driven::new(ROOT, settings(), view);
    assert!(
        misuse_reported(
            &driven.context,
            "property `Width` holds a f64 but its default is a i32"
        ),
        "not reported"
    );
}

#[test]
fn a_scrolling_grid_keeps_its_rows_clear_of_the_scrollbar_and_under_the_header() {
    fn view(state: &Settings, ui: &mut Ui<'_, Message<Settings>>) {
        let options = PropertyGridOptions::new("Many").height(200.0);
        ui.keyed("grid", |ui| {
            ui.property_grid(&state.grid, options, property_msg, |grid| {
                for (index, value) in state.values.iter().enumerate() {
                    grid.number(&format!("Value {index}"), *value, NumberOptions::default());
                }
            });
        });
    }
    let mut driven = Driven::new(ROOT, settings(), view);
    // The first declaration learns the width, the second uses it.
    driven.state_mut();
    driven.frame();
    let context = &driven.context;
    let bounds = |path: &[&str]| context.node(context.find(path).unwrap()).unwrap().bounds;
    let scroll = bounds(&["grid", "$scroll"]);
    assert_eq!(scroll.height, 200.0);
    assert!(
        context
            .node(context.find(&["grid", "$scroll"]).unwrap())
            .unwrap()
            .scroll
            .unwrap()
            .maximum
            > 0.0
    );
    let row = bounds(&["grid", "$scroll", "$rows", "row:Value 0"]);
    assert!(row.x + row.width <= scroll.x + scroll.width - 4.0);
    let editor = bounds(&["grid", "$scroll", "$rows", "row:Value 0", "$editor"]);
    let header = bounds(&["grid", "$columns", "$second"]);
    assert!((editor.x - header.x).abs() < 0.5);
    assert_eq!(bounds(&["grid", "$filter"]).width, row.width);
}

#[test]
fn the_header_divider_sizes_the_name_column() {
    let mut app = App::new();
    let editor = |app: &App| {
        let id = app.find(&["group:Layout", "row:Width", "$editor"]).unwrap();
        app.driven.context.node(id).unwrap().bounds.x
    };
    let divider = app
        .driven
        .context
        .find(&["grid", "$columns", "$divider"])
        .unwrap();
    let before = editor(&app);
    app.driven.context.action(divider, Action::Focus);
    for _ in 0..5 {
        app.driven.context.event(Event::KeyDown {
            key: Key::ArrowRight,
            modifiers: Modifiers::default(),
            repeat: false,
        });
    }
    app.frame();
    app.frame();
    assert!(app.driven.state().grid.name_share > 0.4);
    assert!(editor(&app) > before + 5.0);
}

#[test]
fn colours_follow_hex_values_sent_on_enter_or_when_the_field_is_left() {
    let mut app = App::new();
    let hex = app
        .find(&["group:Appearance", "row:Fill", "$editor", "$value", "$hex"])
        .unwrap();
    let shown = |app: &App| app.driven.context.node(hex).unwrap().value;
    let key = |app: &mut App, key| {
        app.driven.context.event(Event::KeyDown {
            key,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        app.frame();
        app.frame();
    };
    assert_eq!(shown(&app).as_deref(), Some("#1a9c8f"));
    // The node shows the draft as it is typed, before any declaration.
    app.retype(hex, "#ff80");
    assert_eq!(shown(&app).as_deref(), Some("#ff80"));
    app.frame();
    assert!(app.changed().is_empty());
    assert_eq!(app.driven.state().shape.fill, Color::rgb(0x1a, 0x9c, 0x8f));
    // The draft outlives the declarations a message-model app runs.
    app.driven.state_mut();
    app.frame();
    assert_eq!(shown(&app).as_deref(), Some("#ff80"));
    // A whole colour waits for Enter too.
    app.driven
        .context
        .event(Event::Text(TextEdit::Insert("00".into())));
    app.frame();
    assert!(app.changed().is_empty());
    assert_eq!(app.driven.state().shape.fill, Color::rgb(0x1a, 0x9c, 0x8f));
    assert_eq!(shown(&app).as_deref(), Some("#ff8000"));
    key(&mut app, Key::Enter);
    assert_eq!(app.changed(), ["Appearance/Fill"]);
    assert_eq!(app.driven.state().shape.fill, Color::rgb(0xff, 0x80, 0x00));
    // Alpha is the fourth pair; leaving the field sends the colour and
    // writes it in full.
    app.retype(hex, "FF800080");
    app.frame();
    assert_eq!(app.driven.state().shape.fill, Color::rgb(0xff, 0x80, 0x00));
    key(&mut app, Key::Tab);
    assert_eq!(app.driven.state().shape.fill, Color(0xff, 0x80, 0x00, 0x80));
    assert_eq!(shown(&app).as_deref(), Some("#ff800080"));
    // Text that is no colour sends nothing, however it is committed, and
    // the field shows the colour it had.
    app.changed();
    for typed in ["orange", "#ff00zz"] {
        app.retype(hex, typed);
        app.frame();
        key(&mut app, Key::Enter);
        assert_eq!(shown(&app).as_deref(), Some("#ff800080"), "{typed}");
        app.retype(hex, typed);
        app.frame();
        key(&mut app, Key::Tab);
        assert_eq!(shown(&app).as_deref(), Some("#ff800080"), "{typed}");
    }
    assert!(app.changed().is_empty());
    assert_eq!(app.driven.state().shape.fill, Color(0xff, 0x80, 0x00, 0x80));
}

/// Rows are 44 px with 4 px between them, so row `n` starts at `n * PITCH`.
const PITCH: f32 = 48.0;
const VIEWPORT: f32 = 300.0;

/// What a grid of `items` rows and headers is tall to scroll through.
fn scrollable(items: usize) -> f32 {
    items as f32 * PITCH - 4.0 - VIEWPORT
}

fn tall_view(state: &Settings, ui: &mut Ui<'_, Message<Settings>>) {
    ui.keyed("grid", |ui| {
        let options = PropertyGridOptions::new("Tall").height(VIEWPORT);
        ui.property_grid(&state.grid, options, property_msg, |grid| {
            for index in 0..10_000 {
                grid.number(
                    &format!("Value {index}"),
                    f64::from(index),
                    NumberOptions::default(),
                );
            }
        });
    });
}

fn grouped_view(state: &Settings, ui: &mut Ui<'_, Message<Settings>>) {
    ui.keyed("grid", |ui| {
        let options = PropertyGridOptions::new("Groups").height(VIEWPORT);
        ui.property_grid(&state.grid, options, property_msg, |grid| {
            for group in 0..100 {
                grid.group(&format!("Group {group}"), |grid| {
                    for row in 0..100 {
                        grid.number(&format!("Row {row}"), 0.0, NumberOptions::default());
                    }
                });
            }
        });
    });
}

fn scroll_to(driven: &mut Driven<Settings>, offset: f32) {
    let scroll = driven.context.find(&["grid", "$scroll"]).unwrap();
    driven.context.action(scroll, Action::ScrollTo(offset));
    driven.frame();
}

fn bounds(driven: &Driven<Settings>, path: &[&str]) -> glassmere_scene::Rect {
    let id = driven.context.find(path).unwrap();
    driven.context.node(id).unwrap().bounds
}

#[test]
fn ten_thousand_properties_declare_only_a_screenful_of_nodes() {
    let mut driven = Driven::new(ROOT, settings(), tall_view);
    // The first declaration learns the width, the second uses it.
    driven.frame();
    let scroll = driven.context.find(&["grid", "$scroll"]).unwrap();
    let maximum =
        |driven: &Driven<Settings>| driven.context.node(scroll).unwrap().scroll.unwrap().maximum;
    // The scrollbar is as long as if every row were there.
    assert_eq!(maximum(&driven), scrollable(10_000));
    let has = |driven: &Driven<Settings>, index: usize| {
        let row = format!("row:Value {index}");
        driven
            .context
            .find(&["grid", "$scroll", "$rows", &row])
            .is_some()
    };
    assert!(has(&driven, 0) && has(&driven, 8));
    assert!(!has(&driven, 20));
    assert!(
        driven.context.node_count() < 150,
        "{}",
        driven.context.node_count()
    );

    // Scrolled to the middle, only the rows there exist, and row 5000 is
    // exactly where its place in the full list puts it.
    scroll_to(&mut driven, 5000.0 * PITCH);
    assert!(has(&driven, 5000) && !has(&driven, 0) && !has(&driven, 4990));
    assert!(
        driven.context.node_count() < 150,
        "{}",
        driven.context.node_count()
    );
    let top = bounds(&driven, &["grid", "$scroll"]).y;
    let row = bounds(&driven, &["grid", "$scroll", "$rows", "row:Value 5000"]);
    assert_eq!((row.y, row.height), (top, 44.0));
    let field = driven
        .context
        .find(&[
            "grid",
            "$scroll",
            "$rows",
            "row:Value 5000",
            "$editor",
            "$value",
            "$field",
        ])
        .unwrap();
    assert_eq!(
        driven.context.node(field).unwrap().value.as_deref(),
        Some("5000")
    );

    // The end of the list is reachable, flush with the bottom.
    scroll_to(&mut driven, f32::MAX);
    assert!(has(&driven, 9999) && !has(&driven, 9980));
    let last = bounds(&driven, &["grid", "$scroll", "$rows", "row:Value 9999"]);
    let view = bounds(&driven, &["grid", "$scroll"]);
    assert_eq!(last.y + last.height, view.y + view.height);
}

#[test]
fn groups_scroll_as_if_every_row_were_there_and_declare_only_those_in_view() {
    let mut driven = Driven::new(ROOT, settings(), grouped_view);
    driven.frame();
    let maximum = |driven: &Driven<Settings>| {
        let scroll = driven.context.find(&["grid", "$scroll"]).unwrap();
        driven.context.node(scroll).unwrap().scroll.unwrap().maximum
    };
    // A header is a row too: a hundred groups of a hundred rows and a header.
    assert_eq!(maximum(&driven), scrollable(100 * 101));
    assert!(
        driven
            .context
            .find(&["grid", "$scroll", "$rows", "group:Group 0", "$header"])
            .is_some()
    );
    assert!(
        driven
            .context
            .find(&["grid", "$scroll", "$rows", "group:Group 40"])
            .is_none()
    );

    // Item 5100 is row 49 of group 50. The group's header and its first rows
    // are out of view, so it starts with a spacer for them and the groups
    // before it are gone; what follows the view is one spacer at the end.
    scroll_to(&mut driven, 5100.0 * PITCH);
    let group = ["grid", "$scroll", "$rows", "group:Group 50"];
    let at = |tail: &[&str]| {
        let path: Vec<&str> = group.iter().chain(tail).copied().collect();
        driven.context.find(&path)
    };
    assert!(at(&["$header"]).is_none());
    assert!(at(&["row:Row 49"]).is_some() && at(&["row:Row 40"]).is_none());
    assert!(
        driven
            .context
            .find(&["grid", "$scroll", "$rows", "group:Group 49"])
            .is_none()
    );
    assert!(
        driven
            .context
            .find(&["grid", "$scroll", "$rows", "group:Group 51"])
            .is_none()
    );
    let top = bounds(&driven, &["grid", "$scroll"]).y;
    let row = bounds(
        &driven,
        &["grid", "$scroll", "$rows", "group:Group 50", "row:Row 49"],
    );
    assert_eq!(row.y, top);
    let before = bounds(
        &driven,
        &["grid", "$scroll", "$rows", "group:Group 50", "$before"],
    );
    assert_eq!(before.height, 5098.0 * PITCH - 4.0);
    assert!(
        driven
            .context
            .find(&["grid", "$scroll", "$rows", "$after"])
            .is_some()
    );
    assert!(
        driven.context.node_count() < 150,
        "{}",
        driven.context.node_count()
    );

    // A header is declared when it is in view, with the rows under it.
    scroll_to(&mut driven, 5050.0 * PITCH);
    let header = bounds(
        &driven,
        &["grid", "$scroll", "$rows", "group:Group 50", "$header"],
    );
    assert_eq!(header.y, top);
    assert!(
        driven
            .context
            .find(&["grid", "$scroll", "$rows", "group:Group 50", "row:Row 0"])
            .is_some()
    );
}

#[test]
fn collapsing_and_filtering_change_what_the_scrollbar_covers_and_a_scrolled_grid_follows() {
    let mut driven = Driven::new(ROOT, settings(), grouped_view);
    driven.frame();
    let scroll = driven.context.find(&["grid", "$scroll"]).unwrap();
    let node = |driven: &Driven<Settings>| driven.context.node(scroll).unwrap().scroll.unwrap();

    // A collapsed group is its header alone: the one after it comes next.
    driven.state_mut().grid.collapsed.insert("Group 3".into());
    driven.frame();
    assert_eq!(node(&driven).maximum, scrollable(100 * 101 - 100));
    scroll_to(&mut driven, 303.0 * PITCH);
    let rows = ["grid", "$scroll", "$rows"];
    let find = |driven: &Driven<Settings>, tail: &[&str]| {
        let path: Vec<&str> = rows.iter().chain(tail).copied().collect();
        driven.context.find(&path)
    };
    assert!(find(&driven, &["group:Group 3", "$header"]).is_some());
    assert!(find(&driven, &["group:Group 3", "row:Row 0"]).is_none());
    assert!(find(&driven, &["group:Group 4", "$header"]).is_some());
    let header = bounds(
        &driven,
        &["grid", "$scroll", "$rows", "group:Group 3", "$header"],
    );
    let next = bounds(
        &driven,
        &["grid", "$scroll", "$rows", "group:Group 4", "$header"],
    );
    assert_eq!(next.y - header.y, PITCH);
    driven.state_mut().grid.collapsed.clear();

    // The filter keeps one row of each group: a hundred groups of two. A grid
    // scrolled far past the end of that declares nothing for a frame, then
    // shows the end.
    scroll_to(&mut driven, 5000.0 * PITCH);
    driven.state_mut().grid.filter = "row 99".into();
    driven.frame();
    driven.frame();
    assert_eq!(node(&driven).maximum, scrollable(200));
    assert_eq!(node(&driven).offset, scrollable(200));
    assert!(
        driven
            .context
            .find(&["grid", "$scroll", "$rows", "group:Group 99", "row:Row 99"])
            .is_some()
    );
    assert!(
        driven
            .context
            .find(&["grid", "$scroll", "$rows", "group:Group 0"])
            .is_none()
    );
    scroll_to(&mut driven, 0.0);
    assert!(
        driven
            .context
            .find(&["grid", "$scroll", "$rows", "group:Group 0", "row:Row 99"])
            .is_some()
    );
    assert!(
        driven
            .context
            .find(&["grid", "$scroll", "$rows", "group:Group 0", "row:Row 98"])
            .is_none()
    );
}

#[test]
fn tab_walks_the_rows_of_a_scrolled_grid_and_keeps_the_focus_in_view() {
    let mut driven = Driven::new(ROOT, settings(), tall_view);
    driven.frame();
    let field = |index: usize| {
        let row = format!("row:Value {index}");
        driven.context.find(&[
            "grid", "$scroll", "$rows", &row, "$editor", "$value", "$field",
        ])
    };
    driven.context.action(field(0).unwrap(), Action::Focus);
    let press = |driven: &mut Driven<Settings>, shift: bool| {
        driven.context.event(Event::KeyDown {
            key: Key::Tab,
            modifiers: Modifiers {
                shift,
                ..Modifiers::default()
            },
            repeat: false,
        });
        driven.frame();
    };
    let focused_row = |driven: &Driven<Settings>| {
        let node = driven
            .context
            .node(driven.context.focused().unwrap())
            .unwrap();
        (node.semantics.label.clone(), node.bounds)
    };
    let view = bounds(&driven, &["grid", "$scroll"]);
    for step in 1..=60 {
        press(&mut driven, false);
        let (label, bounds) = focused_row(&driven);
        assert!(label.starts_with("Value "), "step {step}: {label}");
        assert!(
            bounds.y >= view.y && bounds.y + bounds.height <= view.y + view.height,
            "step {step}: {label} at {bounds:?} outside {view:?}"
        );
    }
    let (label, _) = focused_row(&driven);
    let reached: usize = label["Value ".len()..].parse().unwrap();
    assert!(reached >= 20, "reached only {label}");
    let scroll = driven.context.find(&["grid", "$scroll"]).unwrap();
    assert!(driven.context.node(scroll).unwrap().scroll.unwrap().offset > 0.0);
    assert!(driven.context.node_count() < 150);

    // And back up to the first.
    for _ in 0..60 {
        press(&mut driven, true);
    }
    let (label, _) = focused_row(&driven);
    assert_eq!(label, "Value 0");
    assert_eq!(
        driven.context.node(scroll).unwrap().scroll.unwrap().offset,
        0.0
    );
}

/// Two shapes edited together, as a grid over a selection of several.
struct Pair {
    shapes: [Shape; 2],
    grid: PropertyGridState,
}

fn pair(change: impl FnOnce(&mut Shape)) -> Driven<Pair> {
    let mut other = settings().shape;
    change(&mut other);
    let state = Pair {
        shapes: [settings().shape, other],
        grid: PropertyGridState::default(),
    };
    let mut driven = Driven::new(ROOT, state, pair_view);
    driven.frame();
    driven
}

/// An edit goes to every shape, as a selection's edit does.
fn pair_msg(message: PropertyMsg) -> Message<Pair> {
    act(move |s: &mut Pair| {
        s.grid.apply(&message);
        for shape in &mut s.shapes {
            match &message {
                PropertyMsg::Number { value, .. } => shape.width = *value,
                PropertyMsg::Bool { value, .. } => shape.visible = *value,
                PropertyMsg::Text { value, .. } => shape.name.clone_from(value),
                PropertyMsg::Choice { value, .. } => shape.align = *value,
                PropertyMsg::Color { value, .. } => shape.fill = *value,
                _ => {}
            }
        }
    })
}

fn pair_view(state: &Pair, ui: &mut Ui<'_, Message<Pair>>) {
    let first = &state.shapes[0];
    let differs = |same: fn(&Shape, &Shape) -> bool| {
        state.shapes[1..].iter().any(|shape| !same(first, shape))
    };
    ui.keyed("grid", |ui| {
        ui.property_grid(
            &state.grid,
            PropertyGridOptions::new("Shapes"),
            pair_msg,
            |grid| {
                grid.default(100.0)
                    .mixed(differs(|a, b| a.width == b.width))
                    .number("Width", first.width, NumberOptions::default());
                grid.mixed(differs(|a, b| a.visible == b.visible))
                    .bool("Visible", first.visible);
                grid.mixed(differs(|a, b| a.name == b.name))
                    .text("Name", &first.name);
                grid.mixed(differs(|a, b| a.align == b.align)).choice(
                    "Align",
                    first.align,
                    &["Start", "Center", "End"],
                );
                grid.mixed(differs(|a, b| a.fill == b.fill))
                    .color("Fill", first.fill);
                grid.mixed(differs(|a, b| a.name.len() == b.name.len()))
                    .readonly("Name length", first.name.len().to_string());
            },
        );
    });
}

fn pair_node(driven: &Driven<Pair>, path: &[&str]) -> NodeId {
    let mut full = vec!["grid", "$rows"];
    full.extend(path);
    driven
        .context
        .find(&full)
        .unwrap_or_else(|| panic!("{path:?}"))
}

/// How many texts the context draws that contain `needle`.
fn drawn(driven: &Driven<Pair>, needle: &str) -> usize {
    driven
        .context
        .scene()
        .primitives
        .iter()
        .filter(|primitive| match primitive {
            glassmere_scene::Primitive::StyledText { text, .. }
            | glassmere_scene::Primitive::Text { text, .. } => text.contains(needle),
            _ => false,
        })
        .count()
}

fn press(driven: &mut Driven<Pair>, key: Key) {
    driven.context.event(Event::KeyDown {
        key,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    driven.frame();
}

fn retype_pair(driven: &mut Driven<Pair>, id: NodeId, text: &str) {
    driven.context.action(id, Action::Focus);
    driven.context.event(Event::Text(TextEdit::SelectAll));
    driven
        .context
        .event(Event::Text(TextEdit::Insert(text.into())));
    driven.frame();
}

fn click_pair(driven: &mut Driven<Pair>, id: NodeId) {
    let bounds = driven.context.node(id).unwrap().bounds;
    driven.context.event(Event::pointer_moved(Point {
        x: bounds.x + bounds.width / 2.0,
        y: bounds.y + bounds.height / 2.0,
    }));
    driven.context.event(Event::pointer_down());
    driven.context.event(Event::pointer_up());
    driven.frame();
}

fn widths(driven: &Driven<Pair>) -> [f64; 2] {
    driven.state().shapes.each_ref().map(|shape| shape.width)
}

#[test]
fn rows_over_several_objects_show_a_value_where_all_agree_and_mixed_where_they_differ() {
    // Width and name differ; the rest agree.
    let mut driven = pair(|shape| {
        shape.width = 80.0;
        shape.name = "Badge".into();
    });
    // The first width is the grid's default, so only `mixed` can enable its reset.
    driven.state_mut().shapes[0].width = 100.0;
    driven.frame();
    let node = |path: &[&str]| driven.context.node(pair_node(&driven, path)).unwrap();
    assert_eq!(
        node(&["row:Width", "$editor", "$value", "$field"])
            .value
            .as_deref(),
        Some("")
    );
    assert_eq!(
        node(&["row:Name", "$editor", "$value"]).value.as_deref(),
        Some("")
    );
    assert_eq!(
        node(&["row:Visible", "$editor", "$value"]).checked,
        Some(true)
    );
    assert_eq!(
        node(&["row:Align", "$editor", "$value"]).value.as_deref(),
        Some("Center")
    );
    assert_eq!(
        node(&["row:Fill", "$editor", "$value", "$hex"])
            .value
            .as_deref(),
        Some("#1a9c8f")
    );
    // The width, the name and the read-only length (4 against 5) say so.
    assert_eq!(drawn(&driven, "Mixed"), 3);
    // A reset is enabled while mixed, though the first value is the default.
    assert!(!node(&["row:Width", "$reset"]).semantics.disabled);

    // Visible, align and fill differ; the width and the name agree.
    let mut driven = pair(|shape| {
        shape.visible = false;
        shape.align = 2;
        shape.fill = Color::rgb(1, 2, 3);
    });
    let node = |path: &[&str]| driven.context.node(pair_node(&driven, path)).unwrap();
    assert_eq!(
        node(&["row:Visible", "$editor", "$value"]).checked,
        Some(false)
    );
    assert_eq!(
        node(&["row:Fill", "$editor", "$value", "$hex"])
            .value
            .as_deref(),
        Some("")
    );
    assert_eq!(
        node(&["row:Width", "$editor", "$value", "$field"])
            .value
            .as_deref(),
        Some("120")
    );
    assert_eq!(drawn(&driven, "Mixed"), 3);
    // The width agrees and is not the default, so the reset is enabled; once
    // it is the default and still agrees, it is not.
    assert!(!node(&["row:Width", "$reset"]).semantics.disabled);
    for shape in &mut driven.state_mut().shapes {
        shape.width = 100.0;
    }
    driven.frame();
    let node = |path: &[&str]| driven.context.node(pair_node(&driven, path)).unwrap();
    assert!(node(&["row:Width", "$reset"]).semantics.disabled);
}

#[test]
fn an_edit_of_a_mixed_row_applies_to_every_object_even_when_it_equals_the_first_value() {
    let mut driven = pair(|shape| {
        shape.width = 80.0;
        shape.name = "Badge".into();
        shape.visible = false;
        shape.align = 2;
        shape.fill = Color::rgb(1, 2, 3);
    });

    // The first shape is 120 wide; typing 120 still sets the other one.
    let width = pair_node(&driven, &["row:Width", "$editor", "$value", "$field"]);
    retype_pair(&mut driven, width, "120");
    press(&mut driven, Key::Enter);
    assert_eq!(widths(&driven), [120.0, 120.0]);
    // The shapes agree now, so the field shows the number.
    driven.frame();
    assert_eq!(
        driven.context.node(width).unwrap().value.as_deref(),
        Some("120")
    );

    let name = pair_node(&driven, &["row:Name", "$editor", "$value"]);
    retype_pair(&mut driven, name, "Card");
    let names = driven.state().shapes.each_ref().map(|s| s.name.clone());
    assert_eq!(names, ["Card", "Card"]);

    // A click on a mixed checkbox checks it for both.
    let visible = pair_node(&driven, &["row:Visible", "$editor", "$value"]);
    click_pair(&mut driven, visible);
    assert_eq!(
        driven.state().shapes.each_ref().map(|s| s.visible),
        [true; 2]
    );

    // A choice from the drop-down, and a whole colour.
    let align = pair_node(&driven, &["row:Align", "$editor", "$value"]);
    driven.context.action(align, Action::Activate);
    driven.frame();
    let item = pair_node(&driven, &["row:Align", "$editor", "$value", "$popup", "1"]);
    click_pair(&mut driven, item);
    assert_eq!(driven.state().shapes.each_ref().map(|s| s.align), [1; 2]);
    let fill = pair_node(&driven, &["row:Fill", "$editor", "$value", "$hex"]);
    retype_pair(&mut driven, fill, "#ff8000");
    press(&mut driven, Key::Enter);
    assert_eq!(
        driven.state().shapes.each_ref().map(|s| s.fill),
        [Color::rgb(0xff, 0x80, 0x00); 2]
    );

    // Nothing is mixed any more but the lengths, which follow the names.
    driven.frame();
    assert_eq!(drawn(&driven, "Mixed"), 0);
    let reset = pair_node(&driven, &["row:Width", "$reset"]);
    click_pair(&mut driven, reset);
    assert_eq!(widths(&driven), [100.0, 100.0]);
}

#[test]
fn mixed_numbers_step_from_the_first_value_and_ignore_text_that_is_no_number() {
    let mut driven = pair(|shape| shape.width = 80.0);
    let field = pair_node(&driven, &["row:Width", "$editor", "$value", "$field"]);
    // Enter on an untouched field and on text that is no number send nothing.
    driven.context.action(field, Action::Focus);
    press(&mut driven, Key::Enter);
    retype_pair(&mut driven, field, "wide");
    press(&mut driven, Key::Enter);
    assert_eq!(widths(&driven), [120.0, 80.0]);
    // The more button steps the first value, 120, for both.
    let more = pair_node(&driven, &["row:Width", "$editor", "$value", "$more"]);
    click_pair(&mut driven, more);
    assert_eq!(widths(&driven), [121.0, 121.0]);
}

/// A field that is left sends nothing here, so the memo around it is not
/// declared again to put right what it shows.
#[test]
fn a_mixed_number_that_is_left_as_it_was_still_shows_none_of_the_values() {
    let mut other = settings().shape;
    other.width = 80.0;
    let state = Pair {
        shapes: [settings().shape, other],
        grid: PropertyGridState::default(),
    };
    let mut driven = Driven::new(ROOT, state, |state, ui| {
        ui.keyed("memo", |ui| {
            ui.memo(&(), Style::default(), |ui| pair_view(state, ui));
        });
    });
    let row = ["memo", "grid", "$rows", "row:Width", "$editor", "$value"];
    let field = driven.context.find(&[&row[..], &["$field"]].concat());
    let field = field.unwrap();
    for typed in ["", "wide"] {
        driven.context.action(field, Action::Focus);
        driven.frame();
        driven
            .context
            .event(Event::Text(TextEdit::Insert(typed.into())));
        press(&mut driven, Key::Tab);
        let left = driven.context.node(field).unwrap();
        assert!(!left.focused);
        assert_eq!(left.value.as_deref(), Some(""), "after typing {typed:?}");
        assert_eq!(widths(&driven), [120.0, 80.0]);
    }
}

#[test]
#[cfg_attr(
    debug_assertions,
    should_panic(expected = "PropertyGrid::mixed was not followed by a row")
)]
fn mixed_before_a_custom_row_is_a_programming_error() {
    let mut driven = Driven::new(ROOT, settings(), |_, ui| {
        ui.property_grid(
            &PropertyGridState::default(),
            PropertyGridOptions::new("Shape"),
            property_msg,
            |grid| {
                grid.mixed(true).custom("Clicks", |_, _| {});
            },
        );
    });
    driven.frame();
    assert!(
        misuse_reported(
            &driven.context,
            "PropertyGrid::mixed was not followed by a row"
        ),
        "not reported"
    );
}

/// One frame of a grid with `content`, and what a release build says of it: a
/// debug build panics in the first frame, which the tests expect.
fn misuse_of(content: fn(&mut PropertyGrid<'_, '_, Message<Settings>>), text: &str) {
    let driven = Driven::new(ROOT, settings(), move |_, ui| {
        ui.property_grid(
            &PropertyGridState::default(),
            PropertyGridOptions::new("Shape"),
            property_msg,
            content,
        );
    });
    assert!(misuse_reported(&driven.context, text), "not reported");
}

#[test]
#[cfg_attr(
    debug_assertions,
    should_panic(expected = "PropertyGrid::default was not followed by a row")
)]
fn default_before_a_group_is_a_programming_error() {
    misuse_of(
        |grid| {
            grid.default(100.0_f64);
            grid.group("Layout", |_| {});
            // The default must not wait for this row.
            grid.number("Width", 100.0, NumberOptions::default());
        },
        "PropertyGrid::default was not followed by a row",
    );
}

#[test]
#[cfg_attr(
    debug_assertions,
    should_panic(expected = "PropertyGrid::default was not followed by a row")
)]
fn default_before_a_custom_row_is_a_programming_error() {
    misuse_of(
        |grid| {
            grid.default(100.0_f64);
            grid.custom("Clicks", |_, _| {});
            // The default must not wait for this row.
            grid.number("Width", 100.0, NumberOptions::default());
        },
        "PropertyGrid::default was not followed by a row",
    );
}

#[test]
#[cfg_attr(
    debug_assertions,
    should_panic(expected = "PropertyGrid::default was not followed by a row")
)]
fn default_at_the_end_of_the_grid_is_a_programming_error() {
    misuse_of(
        |grid| {
            grid.number("Width", 1.0, NumberOptions::default());
            grid.default(100.0_f64);
        },
        "PropertyGrid::default was not followed by a row",
    );
}

#[test]
#[cfg_attr(
    debug_assertions,
    should_panic(expected = "PropertyGrid::default was not followed by a row")
)]
fn default_at_the_end_of_a_group_is_a_programming_error() {
    misuse_of(
        |grid| {
            grid.group("Layout", |grid| {
                grid.number("Width", 1.0, NumberOptions::default());
                grid.default(100.0_f64);
            });
        },
        "PropertyGrid::default was not followed by a row",
    );
}

#[test]
#[cfg_attr(
    debug_assertions,
    should_panic(expected = "PropertyGrid::mixed was not followed by a row")
)]
fn mixed_before_a_group_is_a_programming_error() {
    let mut driven = Driven::new(ROOT, settings(), |_, ui| {
        ui.property_grid(
            &PropertyGridState::default(),
            PropertyGridOptions::new("Shape"),
            property_msg,
            |grid| {
                grid.mixed(true).group("Layout", |_| {});
                grid.number("Width", 120.0, NumberOptions::default());
            },
        );
    });
    driven.frame();
    assert!(
        misuse_reported(
            &driven.context,
            "PropertyGrid::mixed was not followed by a row"
        ),
        "not reported"
    );
    // The mark is dropped at the group, and not carried to the row after it.
    let mixed = driven.context.scene().primitives.iter().any(|primitive| {
        matches!(primitive, glassmere_scene::Primitive::StyledText { text, .. }
            | glassmere_scene::Primitive::Text { text, .. } if text.contains("Mixed"))
    });
    assert!(!mixed, "the row after the group shows Mixed");
}

#[test]
fn an_optional_row_has_a_toggle_and_an_editor_that_is_off_while_the_property_is_unset() {
    // The shape's `visible` stands for whether the width is set.
    let mut driven = Driven::new(ROOT, settings(), |state: &Settings, ui| {
        ui.keyed("grid", |ui| {
            ui.property_grid(
                &state.grid,
                PropertyGridOptions::new("Shape"),
                property_msg,
                |grid| {
                    grid.optional(state.shape.visible, |on| {
                        act(move |s: &mut Settings| s.shape.visible = on)
                    })
                    .number(
                        "Width",
                        state.shape.width,
                        NumberOptions::default(),
                    );
                },
            );
        });
    });
    driven.frame();
    let find = |driven: &Driven<Settings>, path: &[&str]| {
        let mut full = vec!["grid", "$rows", "row:Width", "$editor"];
        full.extend(path);
        driven.context.find(&full).unwrap()
    };
    let (set, field) = (
        find(&driven, &["$set"]),
        find(&driven, &["$value", "$field"]),
    );
    let node = driven.context.node(set).unwrap();
    assert_eq!(
        (node.checked, node.semantics.label.as_str()),
        (Some(true), "Set Width")
    );
    assert!(!driven.context.node(field).unwrap().semantics.disabled);

    // A click on the box sends the opposite, and the editor goes off.
    let bounds = driven.context.node(set).unwrap().bounds;
    driven.context.event(Event::pointer_moved(Point {
        x: bounds.x + bounds.width / 2.0,
        y: bounds.y + bounds.height / 2.0,
    }));
    driven.context.event(Event::pointer_down());
    driven.context.event(Event::pointer_up());
    driven.frame();
    assert!(!driven.state().shape.visible);
    driven.frame();
    assert_eq!(driven.context.node(set).unwrap().checked, Some(false));
    let node = driven.context.node(field).unwrap();
    assert!(node.semantics.disabled);
    // The editor still shows the value, which setting gives back.
    assert_eq!(node.value.as_deref(), Some("120"));
}

#[test]
#[cfg_attr(
    debug_assertions,
    should_panic(expected = "PropertyGrid::optional was not followed by a row")
)]
fn optional_before_a_group_is_a_programming_error() {
    let mut driven = Driven::new(ROOT, settings(), |_, ui| {
        ui.property_grid(
            &PropertyGridState::default(),
            PropertyGridOptions::new("Shape"),
            property_msg,
            |grid| {
                grid.optional(true, |_| act(|_: &mut Settings| {}));
                grid.group("Layout", |_| {});
            },
        );
    });
    driven.frame();
    assert!(
        misuse_reported(
            &driven.context,
            "PropertyGrid::optional was not followed by a row"
        ),
        "not reported"
    );
}

#[test]
fn a_group_header_is_named_by_its_group_and_opens_and_closes_for_assistive_technology() {
    let mut driven = Driven::new(ROOT, settings(), grouped_view);
    let header = |driven: &Driven<Settings>| {
        let path = ["grid", "$scroll", "$rows", "group:Group 0", "$header"];
        let node = driven.context.node(driven.context.find(&path).unwrap());
        node.unwrap()
    };
    driven.frame();
    for (action, opens) in [
        (Action::Collapse, false),
        (Action::Collapse, false),
        (Action::Expand, true),
    ] {
        driven.context.action(header(&driven).id, action);
        driven.frame();
        driven.frame();
        let header = header(&driven);
        assert_eq!(header.semantics.label, "Group 0");
        assert_eq!(header.expanded, Some(opens));
    }
}

#[test]
fn a_collapsed_group_points_its_mark_toward_its_rows_in_both_directions() {
    for (direction, mark) in [
        (Direction::Ltr, "\u{25b8}  Group 0"),
        (Direction::Rtl, "\u{25c2}  Group 0"),
    ] {
        let mut driven = Driven::new(ROOT, settings(), grouped_view);
        driven.context.set_direction(direction);
        driven.state_mut().grid.collapsed.insert("Group 0".into());
        driven.frame();
        assert!(shows(&driven.context, mark), "{direction:?}: {mark}");
    }
}

/// Every editor that needs room, in the widest arrangement: an optional
/// number with a reset (box, field, two steppers, button), a drop-down, a
/// colour, a button and a name too long for a narrow column.
fn crowded_view(state: &Settings, ui: &mut Ui<'_, Message<Settings>>) {
    ui.keyed("grid", |ui| {
        ui.property_grid(
            &state.grid,
            PropertyGridOptions::new("Shape"),
            property_msg,
            |grid| {
                grid.optional(true, |on| act(move |s: &mut Settings| s.shape.visible = on))
                    .default(100.0)
                    .number("Width", state.shape.width, NumberOptions::default());
                grid.default(1_usize).choice(
                    "Align",
                    state.shape.align,
                    &["Start", "Center", "End"],
                );
                grid.color("Fill", state.shape.fill);
                grid.custom("Preset", |ui, label| {
                    ui.button(Button::new(format!("{label}: sunset")));
                });
                grid.text("A property with a long name", &state.shape.name);
            },
        );
    });
}

/// A drag of the header's divider to `x`, the way a pointer does it.
fn drag_divider(driven: &mut Driven<Settings>, x: f32) {
    let divider = driven
        .context
        .find(&["grid", "$columns", "$divider"])
        .unwrap();
    let bounds = driven.context.node(divider).unwrap().bounds;
    let y = bounds.y + bounds.height / 2.0;
    driven.context.event(Event::pointer_moved(Point {
        x: bounds.x + bounds.width / 2.0,
        y,
    }));
    driven.context.event(Event::pointer_down());
    driven.context.event(Event::pointer_moved(Point { x, y }));
    driven.context.event(Event::pointer_up());
    driven.frame();
    driven.frame();
}

/// What the divider leaves each column, as `PropertyMsg::NameShare` says.
const NAME_MIN: f32 = 80.0;
const VALUE_MIN: f32 = 230.0;
const COLUMN_GAP: f32 = 6.0;

/// Every row of `crowded_view`, its first editor and the widths to test at.
const CROWDED: [&str; 5] = [
    "Width",
    "Align",
    "Fill",
    "Preset",
    "A property with a long name",
];
const WIDTHS: [f32; 4] = [360.0, 460.0, 640.0, 900.0];

/// Both columns keep their minimums in every row, and the number field of the
/// widest row (a box, a field, two steppers, a reset button) is whole and
/// inside the window.
fn assert_columns_hold(driven: &Driven<Settings>, width: f32, what: &str) {
    let node = |row: &str, rest: &[&str]| {
        let row = format!("row:{row}");
        let mut full = vec!["grid", "$rows", row.as_str()];
        full.extend(rest);
        driven
            .context
            .find(&full)
            .map(|id| driven.context.node(id).unwrap().bounds)
    };
    for row in CROWDED {
        let name = node(row, &["$name"]).unwrap();
        let editor = node(row, &["$editor"]).unwrap();
        assert!(name.width >= NAME_MIN - 0.01, "{what}: {row} name {name:?}");
        let value = width - editor.x;
        assert!(value >= VALUE_MIN - 0.01, "{what}: {row} value {value}");
    }
    let part = |rest: &[&str]| {
        let mut path = vec!["$editor", "$value"];
        path.extend(rest);
        node("Width", &path).unwrap()
    };
    let (field, less, more) = (part(&["$field"]), part(&["$less"]), part(&["$more"]));
    assert!(field.width >= 80.0, "{what}: field {field:?}");
    for stepper in [less, more] {
        assert_eq!(stepper.width, 32.0, "{what}: {stepper:?}");
        assert!(stepper.x + stepper.width <= width, "{what}: {stepper:?}");
    }
    let reset = node("Width", &["$reset"]).unwrap();
    assert!(reset.x + reset.width <= width + 0.01, "{what}: {reset:?}");
}

#[test]
fn dragging_the_divider_to_either_end_keeps_both_columns_and_the_steppers_in_view() {
    for width in WIDTHS {
        for target in [-100.0, width / 2.0, 5000.0] {
            let mut driven = Driven::new(Size::new(width, 900.0), settings(), crowded_view);
            driven.frame();
            drag_divider(&mut driven, target);
            assert_columns_hold(
                &driven,
                width,
                &format!("{width} wide, dragged to {target}"),
            );
        }
    }
}

#[test]
fn the_divider_keys_stop_at_the_same_limits() {
    for width in WIDTHS {
        let mut driven = Driven::new(Size::new(width, 900.0), settings(), crowded_view);
        driven.frame();
        let divider = driven
            .context
            .find(&["grid", "$columns", "$divider"])
            .unwrap();
        driven.context.action(divider, Action::Focus);
        // What the divider sends is held by its own limits, which the layout
        // would otherwise hide: it holds what it is sent, and shows its limit.
        let (nearest, furthest) = (NAME_MIN / width, (width - COLUMN_GAP - VALUE_MIN) / width);
        // Each key moves it from the limit the one before left it at: a divider
        // that is where it is asked to be sends nothing.
        for (key, limit) in [
            (Key::Home, nearest),
            (Key::End, furthest),
            (Key::ArrowLeft, nearest),
            (Key::ArrowRight, furthest),
        ] {
            // Held down, so the divider is at its end when the key lifts.
            for _ in 0..80 {
                support::key(&mut driven.context, key);
            }
            driven.frame();
            driven.frame();
            assert_columns_hold(&driven, width, &format!("{width} wide, {key:?}"));
            let share = driven.state().grid.name_share;
            assert!(
                (share - limit).abs() < 1e-4,
                "{width} wide, {key:?}: sent {share}, the limit is {limit}"
            );
        }
        // One press from a limit leaves it at once.
        support::key(&mut driven.context, Key::ArrowLeft);
        driven.frame();
        driven.frame();
        let share = driven.state().grid.name_share;
        assert!(
            (share - (furthest - 10.0 / width)).abs() < 1e-4,
            "{width} wide: one press moved to {share}"
        );
    }
}

#[test]
fn a_stored_share_that_breaks_the_minimums_is_held_to_them_when_drawn() {
    for width in WIDTHS {
        for share in [0.0, 0.01, 0.99, 1.0] {
            let state = Settings {
                grid: PropertyGridState {
                    name_share: share,
                    ..PropertyGridState::default()
                },
                ..settings()
            };
            let mut driven = Driven::new(Size::new(width, 900.0), state, crowded_view);
            driven.frame();
            assert_columns_hold(&driven, width, &format!("{width} wide, stored {share}"));
            // What is stored is the application's, and is left as it was.
            assert_eq!(driven.state().grid.name_share, share);
        }
    }
}

#[test]
fn a_window_made_narrower_holds_the_columns_to_their_minimums() {
    let state = Settings {
        grid: PropertyGridState {
            name_share: 0.6,
            ..PropertyGridState::default()
        },
        ..settings()
    };
    let mut driven = Driven::new(Size::new(900.0, 900.0), state, crowded_view);
    driven.frame();
    for width in [360.0, 900.0, 460.0] {
        driven.size = Size::new(width, 900.0);
        driven.frame();
        driven.frame();
        assert_columns_hold(&driven, width, &format!("resized to {width}"));
    }
}

#[test]
fn a_grid_too_narrow_for_both_minimums_keeps_their_proportion() {
    let mut driven = Driven::new(Size::new(240.0, 900.0), settings(), crowded_view);
    driven.frame();
    let name = bounds(&driven, &["grid", "$rows", "row:Width", "$name"]).width;
    let value = 240.0 - bounds(&driven, &["grid", "$rows", "row:Width", "$editor"]).x;
    let (name_part, value_part) = (name / NAME_MIN, value / VALUE_MIN);
    assert!(
        (name_part - value_part).abs() < 0.01 && name_part < 1.0,
        "{name} and {value}"
    );
}

#[test]
fn a_name_wider_than_its_column_ends_with_an_ellipsis() {
    let mut driven = Driven::new(Size::new(460.0, 900.0), settings(), crowded_view);
    driven.frame();
    drag_divider(&mut driven, -100.0);
    let cut = driven.context.scene().primitives.iter().any(|primitive| {
        matches!(primitive, glassmere_scene::Primitive::StyledText { text, .. }
                | glassmere_scene::Primitive::Text { text, .. }
                if text.starts_with("A prop") && text.ends_with('\u{2026}'))
    });
    assert!(cut, "the long name shows its start and an ellipsis");
}

#[test]
fn a_scrolled_grid_keeps_a_nested_group_whose_parents_rows_are_out_of_view() {
    fn view(state: &Settings, ui: &mut Ui<'_, Message<Settings>>) {
        let options = PropertyGridOptions::new("Many").height(200.0);
        ui.keyed("grid", |ui| {
            ui.property_grid(&state.grid, options, property_msg, |grid| {
                grid.group("Outer", |grid| {
                    grid.group("Inner", |grid| {
                        for index in 0..60 {
                            grid.readonly(&format!("Row {index}"), "x");
                        }
                    });
                });
            });
        });
    }
    let mut driven = Driven::new(ROOT, settings(), view);
    driven.state_mut();
    driven.frame();
    let scroll = center(&driven.context, &["grid", "$scroll"]);
    driven.context.event(Event::pointer_moved(scroll));
    driven.context.event(Event::scroll(0.0, 1200.0));
    driven.frame();
    driven.frame();
    let outer = [
        "grid",
        "$scroll",
        "$rows",
        "group:Outer",
        "group:Inner",
        "row:Row 25",
    ];
    assert!(driven.context.find(&outer).is_some());
}
