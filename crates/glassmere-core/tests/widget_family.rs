//! What a user or a host can observe of the check box, switch, radio button,
//! section header, progress bar, spinner, calendar grid, split divider, dock
//! handles and grid column sizer: the names the inspector shows, whether a
//! press holds the frame, the radio group's keys, the section's keys, what
//! each fills its box with, the note a form field gives it, what a finger on
//! it does to a scroll area, and when a node is replaced.
//!
//! The tests read the context, the frame's statistics, the messages the
//! widgets send, the focus, the painted scene and the semantics, and name
//! the theme token a fill comes from. They say nothing of how the kernel
//! holds these widgets, so that they stay as they are while it changes.
mod support;

use glassmere_core::app::Action as Msg;
use glassmere_core::{
    Action, Axis, Button, Context, DockLayout, DockNode, DockOptions, DockPanel, DockTarget, Event,
    FocusScope, FormField, FrameStats, GridColumn, GridModel, GridMsg, GridState, ItemId, Key,
    Length, ListModel, Modifiers, NodeId, SortDirection, SplitOptions, Style, Tab, TouchPhase, Ui,
    VirtualListOptions,
};
use glassmere_scene::{Color, Point, Primitive, Size};
use glassmere_widgets::{Collapsible, UiWidgets};
use support::{Driven, act, center, on};

const ROOT: Size = Size::new(900.0, 700.0);

fn sized(width: f32, height: f32) -> Style {
    Style::default()
        .width(Length::Px(width))
        .height(Length::Px(height))
}

fn at(x: f32, y: f32) -> Point {
    Point { x, y }
}

fn node(context: &Context, path: &[&str]) -> NodeId {
    context
        .find(path)
        .unwrap_or_else(|| panic!("no node at {path:?}"))
}

/// The name the inspector gives the kind of the node at `path`.
fn kind(context: &Context, path: &[&str]) -> String {
    context.details(node(context, path)).unwrap().kind
}

fn key_down(context: &mut Context, key: Key) {
    key_down_with(context, key, Modifiers::default());
}

fn key_down_with(context: &mut Context, key: Key, modifiers: Modifiers) {
    context.event(Event::KeyDown {
        key,
        modifiers,
        repeat: false,
    });
}

/// A press and release of `key`, as the support module sends them, with a
/// frame after.
fn tap_key<S: 'static>(app: &mut Driven<S>, key: Key) -> FrameStats {
    support::key(&mut app.context, key);
    app.frame()
}

fn touch(context: &mut Context, phase: TouchPhase, position: Point) -> bool {
    context.event(Event::Touch {
        id: 1,
        phase,
        position,
        force: None,
        pen: None,
    })
}

fn focus<S: 'static>(app: &mut Driven<S>, path: &[&str]) {
    let id = node(&app.context, path);
    assert!(
        app.context.action(id, Action::Focus),
        "{path:?} takes focus"
    );
    app.frame();
}

fn focused_path<S: 'static>(app: &Driven<S>, paths: &[&[&str]]) -> Option<usize> {
    let focused = app.context.focused()?;
    paths
        .iter()
        .position(|path| app.context.find(path) == Some(focused))
}

fn hover<S: 'static>(app: &mut Driven<S>, path: &[&str]) {
    let point = center(&app.context, path);
    app.context.event(Event::pointer_moved(point));
    app.frame();
}

/// The colours of the quads the scene paints over exactly the box of the
/// node at `path`: its fill.
fn fills<S: 'static>(app: &Driven<S>, path: &[&str]) -> Vec<Color> {
    let bounds = app.context.node(node(&app.context, path)).unwrap().bounds;
    app.context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Quad { rect, color, .. } if *rect == bounds => Some(*color),
            _ => None,
        })
        .collect()
}

fn maximum(context: &Context, path: &[&str]) -> f32 {
    context
        .node(node(context, path))
        .unwrap()
        .scroll
        .unwrap()
        .maximum
}

fn offset(context: &Context, path: &[&str]) -> f32 {
    context
        .node(node(context, path))
        .unwrap()
        .scroll
        .unwrap()
        .offset
}

fn no_message<T>(_: &mut (), _: T) {}

// ---------------------------------------------------------------------------
// a. The kind the inspector names.

fn family(_: &(), ui: &mut Ui<'_, Msg<()>>) {
    ui.keyed("check", |ui| {
        ui.checkbox("Check", false, on(no_message::<bool>))
    });
    ui.keyed("switch", |ui| {
        ui.switch("Switch", false, on(no_message::<bool>))
    });
    ui.keyed("radio", |ui| {
        ui.radio("Radio", 0, 1, on(no_message::<usize>))
    });
    ui.keyed("section", |ui| {
        ui.collapsible("Section", false, on(no_message::<bool>), |ui| {
            ui.label("Body");
        });
    });
    ui.keyed("progress", |ui| ui.progress("Upload", Some(0.4)));
    ui.keyed("spinner", |ui| ui.spinner("Working"));
    ui.keyed("calendar", |ui| {
        ui.calendar("Date", None, on(no_message::<glassmere_core::Date>))
    });
}

#[test]
fn details_name_the_kind_of_each_widget_of_the_family() {
    let app = Driven::new(ROOT, (), family);
    for (path, expected) in [
        (&["check"][..], "Checkbox"),
        (&["switch"], "Switch"),
        (&["radio"], "Radio"),
        (&["section", "$header"], "Disclosure"),
        (&["progress"], "Progress"),
        (&["spinner"], "Spinner"),
        (&["calendar", "$grid"], "Calendar"),
    ] {
        assert_eq!(kind(&app.context, path), expected, "{path:?}");
    }
}

#[derive(Default)]
struct Shares {
    share: f32,
}

fn split_view(state: &Shares, ui: &mut Ui<'_, Msg<Shares>>) {
    ui.keyed("split", |ui| {
        ui.split(
            state.share,
            Axis::Horizontal,
            SplitOptions {
                min_first: 100.0,
                min_second: 100.0,
                divider: 10.0,
                style: sized(500.0, 200.0),
            },
            on(|s: &mut Shares, share: f32| s.share = share),
            |ui| ui.keyed("a", |ui| ui.label("A")),
            |ui| ui.keyed("b", |ui| ui.label("B")),
        );
    });
}

struct Cells {
    columns: Vec<GridColumn>,
}

impl ListModel for Cells {
    fn len(&self) -> usize {
        3
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        Some(id.0 as usize).filter(|index| *index < 3)
    }
    fn label(&self, index: usize) -> String {
        format!("Row {index}")
    }
}

impl GridModel for Cells {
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

struct Gridded {
    model: Cells,
    grid: GridState,
}

fn grid_view(state: &Gridded, ui: &mut Ui<'_, Msg<Gridded>>) {
    ui.keyed("grid", |ui| {
        ui.data_grid(
            &state.model,
            &state.grid,
            VirtualListOptions::default(),
            |message: GridMsg| act(move |s: &mut Gridded| s.grid.apply(&message)),
        );
    });
}

fn gridded() -> Driven<Gridded> {
    let column = GridColumn::new;
    Driven::new(
        ROOT,
        Gridded {
            model: Cells {
                columns: vec![column("Name", 160.0), column("City", 120.0)],
            },
            grid: GridState::default(),
        },
        grid_view,
    )
}

/// The sizer at the right edge of the first column's header.
const SIZER: [&str; 7] = [
    "grid",
    "$header",
    "$scrolling",
    "$strip",
    "0",
    "$cell",
    "$size",
];

fn panels() -> Vec<DockPanel> {
    vec![
        DockPanel::new("files", "Files"),
        DockPanel::new("editor", "Editor"),
        DockPanel::new("preview", "Preview"),
    ]
}

fn dock_view(layout: &DockLayout, ui: &mut Ui<'_, Msg<DockLayout>>) {
    ui.keyed("dock", |ui| dock(layout, ui, DockOptions::default()));
}

fn dock(layout: &DockLayout, ui: &mut Ui<'_, Msg<DockLayout>>, options: DockOptions) {
    ui.dock(
        layout,
        &panels(),
        options,
        |action| {
            act(move |layout: &mut DockLayout| {
                layout.apply(action.clone());
            })
        },
        |ui, id| ui.label(format!("content:{id}")),
    );
}

/// A dock with the preview panel floating at 100, 100.
fn floating() -> Driven<DockLayout> {
    let mut layout = DockLayout::new(DockNode::tabs(["files", "editor", "preview"]));
    layout.move_panel(
        "preview",
        DockTarget::Float {
            x: 100.0,
            y: 100.0,
            width: 300.0,
            height: 200.0,
        },
    );
    Driven::new(ROOT, layout, dock_view)
}

const GRIP: [&str; 3] = ["dock", "$float:preview", "$grip"];
const RESIZE: [&str; 3] = ["dock", "$float:preview", "$resize"];

#[test]
fn details_name_the_divider_of_a_split_and_a_column_sizer_alike() {
    let app = Driven::new(ROOT, Shares { share: 0.5 }, split_view);
    assert_eq!(kind(&app.context, &["split", "$divider"]), "Divider");
    let app = gridded();
    assert_eq!(kind(&app.context, &SIZER), "Divider");
}

#[test]
fn details_name_the_handles_of_a_floating_group() {
    let app = floating();
    assert_eq!(kind(&app.context, &GRIP), "DockHandle");
    assert_eq!(kind(&app.context, &RESIZE), "DockHandle");
}

// ---------------------------------------------------------------------------
// b. A press that only takes hold of a control leaves the view alone.

#[derive(Default)]
struct Sent {
    checks: u32,
    switches: u32,
    radios: u32,
    sections: u32,
    tabs: u32,
    buttons: u32,
}

fn pressable(_: &Sent, ui: &mut Ui<'_, Msg<Sent>>) {
    ui.keyed("button", |ui| {
        ui.button(Button::new("Button").on_click(act(|s: &mut Sent| s.buttons += 1)))
    });
    ui.keyed("check", |ui| {
        ui.checkbox("Check", false, on(|s: &mut Sent, _: bool| s.checks += 1))
    });
    // A check box nothing answers for.
    ui.keyed("bare", |ui| ui.checkbox_shown("Bare", "Bare", false, None));
    ui.keyed("switch", |ui| {
        ui.switch("Switch", false, on(|s: &mut Sent, _: bool| s.switches += 1))
    });
    ui.keyed("radios", |ui| {
        ui.column(Style::default(), |ui| {
            // The chosen one sends nothing when it is chosen again.
            ui.keyed("a", |ui| {
                ui.radio("A", 0, 0, on(|s: &mut Sent, _: usize| s.radios += 1))
            });
            ui.keyed("b", |ui| {
                ui.radio("B", 0, 1, on(|s: &mut Sent, _: usize| s.radios += 1))
            });
        });
    });
    ui.keyed("section", |ui| {
        ui.collapsible(
            "Section",
            false,
            on(|s: &mut Sent, _: bool| s.sections += 1),
            |ui| ui.label("Body"),
        );
    });
    ui.keyed("tabs", |ui| {
        ui.tabs(
            0,
            &[Tab::new("One"), Tab::new("Two")],
            on(|s: &mut Sent, _: usize| s.tabs += 1),
            |ui, index| ui.label(format!("panel {index}")),
        );
    });
}

type Count = fn(&Sent) -> u32;

/// What answers when the control at the path is used, and how many messages
/// it has sent so far.
const HOLDS: [(&str, &[&str], Count); 4] = [
    ("button", &["button"], |s| s.buttons),
    ("check", &["check"], |s| s.checks),
    ("switch", &["switch"], |s| s.switches),
    ("radio", &["radios", "b"], |s| s.radios),
];

fn pressed() -> Driven<Sent> {
    let mut app = Driven::new(ROOT, Sent::default(), pressable);
    app.frame();
    app
}

fn press_at<S: 'static>(app: &mut Driven<S>, path: &[&str]) -> FrameStats {
    hover(app, path);
    app.context.event(Event::pointer_down());
    app.frame()
}

fn release<S: 'static>(app: &mut Driven<S>) -> FrameStats {
    app.context.event(Event::pointer_up());
    app.frame()
}

#[test]
fn a_pointer_press_on_a_control_with_a_handler_does_not_declare_until_it_is_let_go() {
    for (name, path, count) in HOLDS {
        let mut app = pressed();
        let before = count(app.state());
        let held = press_at(&mut app, path);
        assert!(!held.declared, "{name}: the press declared");
        assert_eq!(held.messages, 0, "{name}");
        assert_eq!(count(app.state()), before, "{name}");
        let let_go = release(&mut app);
        assert!(let_go.declared, "{name}: the release did not declare");
        assert_eq!(let_go.messages, 1, "{name}");
        assert_eq!(count(app.state()), before + 1, "{name}");
    }
}

#[test]
fn enter_and_space_on_a_control_with_a_handler_do_not_declare_until_the_key_is_released() {
    for (name, path, count) in HOLDS {
        for key in [Key::Enter, Key::Space] {
            let mut app = pressed();
            focus(&mut app, path);
            let before = count(app.state());
            key_down(&mut app.context, key);
            let held = app.frame();
            assert!(!held.declared, "{name} {key:?}: the key down declared");
            assert_eq!(count(app.state()), before, "{name} {key:?}");
            app.context.event(Event::KeyUp(key));
            let let_go = app.frame();
            assert_eq!(let_go.messages, 1, "{name} {key:?}");
            assert_eq!(count(app.state()), before + 1, "{name} {key:?}");
        }
    }
}

#[test]
fn a_finger_on_a_control_with_a_handler_does_not_declare_until_it_is_lifted() {
    for (name, path, count) in HOLDS {
        let mut app = pressed();
        let before = count(app.state());
        let point = center(&app.context, path);
        touch(&mut app.context, TouchPhase::Started, point);
        let held = app.frame();
        assert!(!held.declared, "{name}: the finger down declared");
        touch(&mut app.context, TouchPhase::Ended, point);
        let lifted = app.frame();
        assert_eq!(lifted.messages, 1, "{name}");
        assert_eq!(count(app.state()), before + 1, "{name}");
    }
}

#[test]
fn a_press_on_a_control_nothing_answers_for_declares_the_view() {
    // The check box with no handler, and the radio button that is chosen.
    for path in [&["bare"][..], &["radios", "a"]] {
        let mut app = pressed();
        assert!(press_at(&mut app, path).declared, "{path:?}: the press");
        release(&mut app);
        let mut app = pressed();
        focus(&mut app, path);
        key_down(&mut app.context, Key::Space);
        assert!(app.frame().declared, "{path:?}: the key");
    }
}

#[test]
fn a_press_on_a_section_header_and_on_a_tab_declares_the_view() {
    let mut app = pressed();
    let held = press_at(&mut app, &["section", "$header"]);
    assert!(held.declared, "the header press");
    assert_eq!(app.state().sections, 0, "nothing was sent yet");
    release(&mut app);
    assert_eq!(app.state().sections, 1);

    let mut app = pressed();
    let held = press_at(&mut app, &["tabs", "$strip", "1"]);
    assert!(held.declared, "the tab press");
    release(&mut app);
    assert_eq!(app.state().tabs, 1);

    let mut app = pressed();
    focus(&mut app, &["section", "$header"]);
    key_down(&mut app.context, Key::Enter);
    assert!(app.frame().declared, "the header key");
}

#[test]
fn a_finger_on_a_control_nothing_answers_for_a_section_header_or_a_tab_declares_the_view() {
    for path in [
        &["bare"][..],
        &["radios", "a"],
        &["section", "$header"],
        &["tabs", "$strip", "1"],
    ] {
        let mut app = pressed();
        let point = center(&app.context, path);
        touch(&mut app.context, TouchPhase::Started, point);
        assert!(app.frame().declared, "{path:?}");
    }
}

// ---------------------------------------------------------------------------
// c. The radio group.

#[derive(Default)]
struct Group {
    selected: usize,
    picks: Vec<usize>,
}

const NONE: usize = 99;

/// Four radio buttons in a column, the first disabled, between two buttons.
fn radio_group(state: &Group, ui: &mut Ui<'_, Msg<Group>>) {
    ui.keyed("before", |ui| ui.button("Before"));
    ui.keyed("group", |ui| {
        ui.column(Style::default(), |ui| {
            for (index, name) in ["a", "b", "c", "d"].into_iter().enumerate() {
                ui.keyed(name, |ui| {
                    ui.enabled(index != 0, |ui| {
                        ui.radio(
                            name,
                            state.selected,
                            index,
                            on(|s: &mut Group, option: usize| {
                                s.selected = option;
                                s.picks.push(option);
                            }),
                        );
                    });
                });
            }
        });
    });
    ui.keyed("after", |ui| ui.button("After"));
}

const BEFORE: &[&str] = &["before"];
const AFTER: &[&str] = &["after"];
const A: &[&str] = &["group", "a"];
const B: &[&str] = &["group", "b"];
const C: &[&str] = &["group", "c"];
const D: &[&str] = &["group", "d"];

fn group(selected: usize) -> Driven<Group> {
    Driven::new(
        ROOT,
        Group {
            selected,
            ..Group::default()
        },
        radio_group,
    )
}

#[test]
fn tab_lands_on_the_selected_radio_only_and_on_the_first_enabled_one_when_none_is() {
    let all = [BEFORE, A, B, C, D, AFTER];
    // The third is selected: the others are not stops, whatever their place.
    let mut app = group(2);
    focus(&mut app, BEFORE);
    key_down(&mut app.context, Key::Tab);
    assert_eq!(focused_path(&app, &all), Some(3), "into the group");
    key_down(&mut app.context, Key::Tab);
    assert_eq!(focused_path(&app, &all), Some(5), "out of it");
    key_down_with(
        &mut app.context,
        Key::Tab,
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    );
    assert_eq!(focused_path(&app, &all), Some(3), "back into it");
    // None is selected: the first that is enabled is, and not the disabled one.
    let mut app = group(NONE);
    focus(&mut app, BEFORE);
    key_down(&mut app.context, Key::Tab);
    assert_eq!(focused_path(&app, &all), Some(2));
    key_down(&mut app.context, Key::Tab);
    assert_eq!(focused_path(&app, &all), Some(5));
}

#[test]
fn arrows_select_and_focus_the_next_enabled_radio_with_wrap_and_send_one_message_each() {
    let all = [A, B, C, D];
    let mut app = group(1);
    focus(&mut app, B);
    // Down and Right go on, Up and Left come back, and the disabled first one
    // is passed over at both ends.
    for (key, selects) in [
        (Key::ArrowDown, 2),
        (Key::ArrowRight, 3),
        (Key::ArrowDown, 1),
        (Key::ArrowUp, 3),
        (Key::ArrowLeft, 2),
    ] {
        key_down(&mut app.context, key);
        assert_eq!(
            focused_path(&app, &all),
            Some(selects),
            "{key:?} moves the focus at once"
        );
        let stats = app.frame();
        assert_eq!(stats.messages, 1, "{key:?}: one message");
        assert_eq!(app.state().selected, selects, "{key:?}");
        assert_eq!(app.state().picks.last(), Some(&selects), "{key:?}");
    }
    assert_eq!(app.state().picks.len(), 5);
}

/// The radio buttons between two buttons, in a scope whose arrows move the
/// focus.
fn scoped(state: &Group, ui: &mut Ui<'_, Msg<Group>>) {
    ui.keyed("scope", |ui| {
        ui.focus_scope(
            FocusScope {
                arrows: true,
                ..FocusScope::default()
            },
            Style::default(),
            |ui| radio_group(state, ui),
        );
    });
}

#[test]
fn a_focus_scope_with_arrows_leaves_the_arrows_to_a_focused_radio() {
    let all: [&[&str]; 5] = [
        &["scope", "before"],
        &["scope", "group", "b"],
        &["scope", "group", "c"],
        &["scope", "group", "d"],
        &["scope", "after"],
    ];
    let mut app = Driven::new(
        ROOT,
        Group {
            selected: 1,
            ..Group::default()
        },
        scoped,
    );
    // The scope does move the focus between the controls that use no arrows.
    focus(&mut app, all[0]);
    key_down(&mut app.context, Key::ArrowDown);
    assert_eq!(
        focused_path(&app, &all),
        Some(1),
        "the focus went down to the group's selected radio"
    );
    assert!(app.state().picks.is_empty());
    // A radio button keeps them for its group: the next one is chosen.
    focus(&mut app, all[1]);
    key_down(&mut app.context, Key::ArrowDown);
    assert_eq!(focused_path(&app, &all), Some(2));
    assert_eq!(app.frame().messages, 1);
    assert_eq!(app.state().picks, [2]);
}

// ---------------------------------------------------------------------------
// d. The section header.

struct Section {
    open: bool,
    enabled: bool,
    sent: Vec<bool>,
}

const HEADER: &[&str] = &["section", "$header"];

fn section_view(state: &Section, ui: &mut Ui<'_, Msg<Section>>) {
    ui.enabled(state.enabled, |ui| {
        ui.keyed("section", |ui| {
            ui.collapsible(
                "Section",
                state.open,
                on(|s: &mut Section, open: bool| {
                    s.open = open;
                    s.sent.push(open);
                }),
                |ui| ui.label("Body"),
            );
        });
    });
}

fn section(open: bool) -> Driven<Section> {
    Driven::new(
        ROOT,
        Section {
            open,
            enabled: true,
            sent: Vec::new(),
        },
        section_view,
    )
}

#[test]
fn right_opens_a_closed_section_and_left_closes_an_open_one_and_the_other_arrows_do_nothing() {
    let mut app = section(false);
    focus(&mut app, HEADER);
    key_down(&mut app.context, Key::ArrowLeft);
    assert_eq!(app.frame().messages, 0, "Left on a closed one");
    key_down(&mut app.context, Key::ArrowRight);
    assert_eq!(app.frame().messages, 1, "Right on a closed one");
    assert_eq!(app.state().sent, [true]);
    let header = app.context.node(node(&app.context, HEADER)).unwrap();
    assert_eq!(header.expanded, Some(true));
    key_down(&mut app.context, Key::ArrowRight);
    assert_eq!(app.frame().messages, 0, "Right on an open one");
    key_down(&mut app.context, Key::ArrowLeft);
    assert_eq!(app.frame().messages, 1, "Left on an open one");
    assert_eq!(app.state().sent, [true, false]);
}

#[test]
fn enter_space_and_the_expand_and_collapse_actions_toggle_a_section_once() {
    let mut app = section(false);
    focus(&mut app, HEADER);
    assert_eq!(tap_key(&mut app, Key::Space).messages, 1);
    assert_eq!(tap_key(&mut app, Key::Enter).messages, 1);
    assert_eq!(app.state().sent, [true, false]);
    assert_eq!(app.frame().messages, 0, "nothing is sent twice");
    let header = node(&app.context, HEADER);
    // Closed now: it can be opened, not closed.
    assert!(!app.context.action(header, Action::Collapse));
    assert!(app.context.action(header, Action::Expand));
    assert_eq!(app.frame().messages, 1);
    assert!(!app.context.action(header, Action::Expand));
    assert!(app.context.action(header, Action::Collapse));
    assert_eq!(app.frame().messages, 1);
    assert_eq!(app.state().sent, [true, false, true, false]);
    assert!(app.context.action(header, Action::Activate));
    assert_eq!(app.frame().messages, 1);
    assert_eq!(app.state().sent, [true, false, true, false, true]);
}

#[test]
fn a_disabled_section_header_ignores_keys_actions_and_clicks() {
    let mut app = section(false);
    focus(&mut app, HEADER);
    // Disabled while it has the focus: the keys no longer reach it.
    app.state_mut().enabled = false;
    app.frame();
    for key in [Key::ArrowRight, Key::Space, Key::Enter] {
        support::key(&mut app.context, key);
        assert_eq!(app.frame().messages, 0, "{key:?}");
    }
    let header = node(&app.context, HEADER);
    assert!(!app.context.action(header, Action::Expand));
    assert!(!app.context.action(header, Action::Focus));
    let point = center(&app.context, HEADER);
    support::click(&mut app.context, point);
    assert_eq!(app.frame().messages, 0);
    assert!(app.state().sent.is_empty());
    // The same section open ignores Collapse as well.
    let mut app = section(true);
    app.state_mut().enabled = false;
    app.frame();
    let header = node(&app.context, HEADER);
    assert!(!app.context.action(header, Action::Collapse));
}

// ---------------------------------------------------------------------------
// e. What each fills its box with.

const OWN: Color = Color::rgb(12, 34, 56);

fn bars(_: &(), ui: &mut Ui<'_, Msg<()>>) {
    ui.keyed("on", |ui| ui.progress("Upload", Some(0.4)));
    ui.keyed("busy", |ui| ui.progress("Indexing", None));
    ui.keyed("off", |ui| {
        ui.enabled(false, |ui| ui.progress("Disabled", Some(0.4)));
    });
}

#[test]
fn a_progress_track_is_filled_with_track_and_with_control_while_disabled() {
    let app = Driven::new(ROOT, (), bars);
    let theme = app.context.theme();
    assert_ne!(theme.track, theme.control, "the swap shows");
    assert_eq!(fills(&app, &["on"]), [theme.track]);
    assert_eq!(fills(&app, &["busy"]), [theme.track]);
    assert_eq!(fills(&app, &["off"]), [theme.control]);
}

fn headers(_: &(), ui: &mut Ui<'_, Msg<()>>) {
    let closed = |ui: &mut Ui<'_, Msg<()>>, section: Collapsible| {
        ui.collapsible(section, false, on(no_message::<bool>), |ui| {
            ui.label("Body");
        });
    };
    ui.keyed("plain", |ui| closed(ui, Collapsible::new("Plain")));
    ui.keyed("own", |ui| {
        closed(
            ui,
            Collapsible::new("Own").style(Style::default().padding(8.0).background(OWN)),
        );
    });
    ui.keyed("off", |ui| {
        ui.enabled(false, |ui| closed(ui, Collapsible::new("Off")));
    });
}

const PLAIN: [&str; 2] = ["plain", "$header"];
const OWN_HEADER: [&str; 2] = ["own", "$header"];
const OFF: [&str; 2] = ["off", "$header"];

#[test]
fn a_section_header_is_filled_on_hover_and_press_and_not_while_disabled_or_styled() {
    let mut app = Driven::new(ROOT, (), headers);
    let theme = app.context.theme().clone();
    assert_ne!(theme.control_hover, theme.control_pressed);
    assert_eq!(fills(&app, &PLAIN), [], "at rest: no fill");
    hover(&mut app, &PLAIN);
    assert_eq!(fills(&app, &PLAIN), [theme.control_hover]);
    app.context.event(Event::pointer_down());
    app.frame();
    assert_eq!(fills(&app, &PLAIN), [theme.control_pressed]);
    app.context.event(Event::pointer_up());
    app.frame();
    assert_eq!(fills(&app, &PLAIN), [theme.control_hover]);
    // Off the header the fill goes again.
    hover(&mut app, &OFF);
    assert_eq!(fills(&app, &PLAIN), []);
    assert_eq!(fills(&app, &OFF), [], "disabled: no fill under the pointer");
    // Its style's own background is kept, hovered or not.
    assert_eq!(fills(&app, &OWN_HEADER), [OWN]);
    hover(&mut app, &OWN_HEADER);
    assert_eq!(fills(&app, &OWN_HEADER), [OWN]);
}

#[test]
fn a_section_header_held_down_by_a_key_is_filled_as_pressed() {
    let mut app = Driven::new(ROOT, (), headers);
    let pressed = app.context.theme().control_pressed;
    focus(&mut app, &PLAIN);
    key_down(&mut app.context, Key::Space);
    app.frame();
    assert_eq!(fills(&app, &PLAIN), [pressed]);
    app.context.event(Event::KeyUp(Key::Space));
    app.frame();
    assert_eq!(fills(&app, &PLAIN), []);
}

#[test]
fn a_split_divider_is_filled_with_track_half_way_to_accent_under_the_pointer_and_accent_pressed() {
    let mut app = Driven::new(ROOT, Shares { share: 0.5 }, split_view);
    let divider = ["split", "$divider"];
    let (track, accent) = (app.context.theme().track, app.context.theme().accent);
    let hovered = glassmere_core::kernel::lerp_color(track, accent, 0.5);
    assert_ne!(track, accent);
    assert_eq!(fills(&app, &divider), [track]);
    hover(&mut app, &divider);
    assert_eq!(fills(&app, &divider), [hovered]);
    app.context.event(Event::pointer_down());
    app.frame();
    assert_eq!(fills(&app, &divider), [accent], "pressed");
    app.context.event(Event::pointer_up());
    app.context.event(Event::pointer_moved(at(5.0, 5.0)));
    app.frame();
    assert_eq!(fills(&app, &divider), [track]);
}

/// A divider dragged by a pointer moves as far as the pointer, wherever on
/// it the press was, and a press that does not move leaves it alone.
#[test]
fn a_split_divider_follows_the_pointer_from_where_it_was_taken() {
    let mut app = Driven::new(ROOT, Shares { share: 0.3 }, split_view);
    let divider = ["split", "$divider"];
    let start = support::bounds(&app.context, &divider);
    for (taken, moved) in [(1.0, 0.0), (2.0, 1.0), (8.0, 1.0), (5.0, -7.0)] {
        let before = support::bounds(&app.context, &divider).x;
        let from = at(before + taken, start.y + 20.0);
        app.context.event(Event::pointer_moved(from));
        app.context.event(Event::pointer_down());
        app.context
            .event(Event::pointer_moved(at(from.x + moved, from.y)));
        app.context.event(Event::pointer_up());
        app.frame();
        let after = support::bounds(&app.context, &divider).x;
        assert!(
            (after - (before + moved)).abs() < 0.01,
            "taken {taken} px in and moved {moved}: {before} to {after}"
        );
    }
}

#[test]
fn the_handles_of_a_floating_group_are_filled_alike() {
    let mut app = floating();
    let (track, accent) = (app.context.theme().track, app.context.theme().accent);
    let hovered = glassmere_core::kernel::lerp_color(track, accent, 0.5);
    for handle in [GRIP, RESIZE] {
        assert_eq!(fills(&app, &handle), [track], "{handle:?} at rest");
    }
    hover(&mut app, &GRIP);
    assert_eq!(fills(&app, &GRIP), [hovered]);
    assert_eq!(fills(&app, &RESIZE), [track]);
    app.context.event(Event::pointer_moved(at(5.0, 5.0)));
    hover(&mut app, &RESIZE);
    assert_eq!(fills(&app, &RESIZE), [hovered]);
    assert_eq!(fills(&app, &GRIP), [track]);
    app.context.event(Event::pointer_down());
    app.frame();
    assert_eq!(fills(&app, &RESIZE), [accent], "pressed");
}

#[test]
fn a_column_sizer_is_filled_alike() {
    let mut app = gridded();
    let (track, accent) = (app.context.theme().track, app.context.theme().accent);
    let hovered = glassmere_core::kernel::lerp_color(track, accent, 0.5);
    assert_eq!(fills(&app, &SIZER), [track]);
    hover(&mut app, &SIZER);
    assert_eq!(fills(&app, &SIZER), [hovered]);
    app.context.event(Event::pointer_down());
    app.frame();
    assert_eq!(fills(&app, &SIZER), [accent], "pressed");
    app.context.event(Event::pointer_up());
    app.frame();
    assert_eq!(fills(&app, &SIZER), [hovered], "released under the pointer");
    app.context.event(Event::pointer_moved(at(5.0, 5.0)));
    app.frame();
    assert_eq!(fills(&app, &SIZER), [track]);
}

/// A finger on the handle at `path`, while the pointer is nowhere near it.
fn held_by_a_finger<S: 'static>(app: &mut Driven<S>, path: &[&str]) {
    let (track, accent) = (app.context.theme().track, app.context.theme().accent);
    let point = center(&app.context, path);
    touch(&mut app.context, TouchPhase::Started, point);
    app.frame();
    assert_eq!(app.context.hovered(), None, "{path:?}");
    assert_eq!(fills(app, path), [accent], "{path:?} held");
    touch(&mut app.context, TouchPhase::Ended, point);
    app.frame();
    assert_eq!(fills(app, path), [track], "{path:?} let go");
}

#[test]
fn a_handle_held_down_by_a_finger_is_filled_with_accent_without_the_pointer_over_it() {
    held_by_a_finger(
        &mut Driven::new(ROOT, Shares { share: 0.5 }, split_view),
        &["split", "$divider"],
    );
    let mut app = floating();
    held_by_a_finger(&mut app, &GRIP);
    held_by_a_finger(&mut app, &RESIZE);
    held_by_a_finger(&mut gridded(), &SIZER);
}

// ---------------------------------------------------------------------------
// f. The note a form field gives its control.

struct Field {
    control: usize,
    error: Option<String>,
}

const CONTROLS: [&str; 5] = ["checkbox", "switch", "radio", "calendar", "text input"];

/// The control `state.control` names, with no name of its own, in a field.
fn field_view(state: &Field, ui: &mut Ui<'_, Msg<Field>>) {
    let note = FormField::new("Name")
        .help("Some help")
        .required(true)
        .error(state.error.clone());
    ui.keyed("field", |ui| {
        ui.form_field(note, |ui| {
            ui.keyed("control", |ui| match state.control {
                0 => {
                    ui.checkbox("", false, on(|_: &mut Field, _: bool| ()));
                }
                1 => {
                    ui.switch("", false, on(|_: &mut Field, _: bool| ()));
                }
                2 => {
                    ui.radio("", 0, 1, on(|_: &mut Field, _: usize| ()));
                }
                3 => {
                    ui.calendar("", None, on(|_: &mut Field, _: glassmere_core::Date| ()));
                }
                _ => {
                    ui.text_input("", "", on(|_: &mut Field, _: String| ()));
                }
            });
        });
    });
}

#[test]
fn a_form_field_notes_the_control_inside_it_and_nothing_around_it() {
    for (control, name) in CONTROLS.into_iter().enumerate() {
        for error in [None, Some("Wrong".to_owned())] {
            let app = Driven::new(
                ROOT,
                Field {
                    control,
                    error: error.clone(),
                },
                field_view,
            );
            let path: &[&str] = if control == 3 {
                &["field", "control", "$grid"]
            } else {
                &["field", "control"]
            };
            let said = error.as_deref().unwrap_or("Some help");
            // The calendar's month buttons carry descriptions of their own.
            let noted: Vec<_> = app
                .context
                .snapshots()
                .into_iter()
                .filter(|node| {
                    node.invalid || node.required || node.description.as_deref() == Some(said)
                })
                .collect();
            let ids: Vec<_> = noted.iter().map(|node| node.id).collect();
            assert_eq!(ids, [node(&app.context, path)], "{name}: only the control");
            let control = &noted[0];
            assert_eq!(
                control.semantics.label, "Name",
                "{name}: named by the field"
            );
            assert!(control.required, "{name}");
            assert_eq!(control.invalid, error.is_some(), "{name}");
            assert_eq!(control.description.as_deref(), Some(said), "{name}");
        }
    }
}

// ---------------------------------------------------------------------------
// g. A finger.

#[derive(Default)]
struct Touched {
    share: f32,
    taps: u32,
}

fn tapped() -> impl Fn(bool) -> Msg<Touched> {
    on(|s: &mut Touched, _: bool| s.taps += 1)
}

fn rows(ui: &mut Ui<'_, Msg<Touched>>) {
    for index in 0..30 {
        ui.keyed(format!("row{index}"), |ui| ui.label("row"));
    }
}

fn split_scroll(state: &Touched, ui: &mut Ui<'_, Msg<Touched>>) {
    ui.keyed("page", |ui| {
        ui.scroll(sized(600.0, 300.0), |ui| {
            ui.keyed("split", |ui| {
                ui.split(
                    state.share,
                    Axis::Horizontal,
                    SplitOptions {
                        min_first: 50.0,
                        min_second: 50.0,
                        divider: 10.0,
                        style: sized(500.0, 200.0),
                    },
                    on(|s: &mut Touched, share: f32| s.share = share),
                    |ui| ui.keyed("a", |ui| ui.label("A")),
                    |ui| ui.keyed("b", |ui| ui.label("B")),
                );
            });
            rows(ui);
        });
    });
}

fn controls_scroll(_: &Touched, ui: &mut Ui<'_, Msg<Touched>>) {
    ui.keyed("page", |ui| {
        ui.scroll(sized(600.0, 400.0), |ui| {
            ui.keyed("check", |ui| ui.checkbox("Check", false, tapped()));
            ui.keyed("switch", |ui| ui.switch("Switch", false, tapped()));
            ui.keyed("radio", |ui| {
                ui.radio("Radio", 0, 1, on(|s: &mut Touched, _: usize| s.taps += 1))
            });
            ui.keyed("section", |ui| {
                ui.collapsible("Section", false, tapped(), |ui| ui.label("Body"));
            });
            rows(ui);
        });
    });
}

fn dock_scroll(layout: &DockLayout, ui: &mut Ui<'_, Msg<DockLayout>>) {
    ui.keyed("page", |ui| {
        ui.scroll(sized(700.0, 300.0), |ui| {
            ui.keyed("dock", |ui| {
                let options = DockOptions {
                    style: sized(700.0, 500.0),
                    ..DockOptions::default()
                };
                dock(layout, ui, options);
            });
        });
    });
}

/// A finger down at `from`, moved to `to` in six steps ten milliseconds
/// apart, and lifted.
fn drag_finger<S: 'static>(app: &mut Driven<S>, from: Point, to: Point) {
    app.context.set_now(std::time::Duration::ZERO);
    touch(&mut app.context, TouchPhase::Started, from);
    for step in 1..=6u64 {
        app.context
            .set_now(std::time::Duration::from_millis(step * 10));
        let part = step as f32 / 6.0;
        let position = at(
            from.x + (to.x - from.x) * part,
            from.y + (to.y - from.y) * part,
        );
        touch(&mut app.context, TouchPhase::Moved, position);
    }
    touch(&mut app.context, TouchPhase::Ended, to);
    app.frame();
}

#[test]
fn a_finger_on_a_split_divider_moves_it_and_does_not_pan_the_scroll_area() {
    let mut app = Driven::new(
        ROOT,
        Touched {
            share: 0.5,
            ..Touched::default()
        },
        split_scroll,
    );
    assert!(maximum(&app.context, &["page"]) > 100.0, "the page can pan");
    let from = center(&app.context, &["page", "split", "$divider"]);
    drag_finger(&mut app, from, at(from.x + 60.0, from.y + 40.0));
    let share = app.state().share;
    assert!(share > 0.55, "the split follows the finger: {share}");
    assert_eq!(offset(&app.context, &["page"]), 0.0, "the page did not pan");
    // The same finger on the page's own rows does pan it.
    let row = center(&app.context, &["page", "row0"]);
    drag_finger(&mut app, row, at(row.x, row.y - 60.0));
    assert!(offset(&app.context, &["page"]) > 0.0);
}

#[test]
fn a_finger_on_a_floating_groups_handles_moves_or_resizes_it_and_does_not_pan_the_scroll_area() {
    let mut layout = DockLayout::new(DockNode::tabs(["files", "editor", "preview"]));
    layout.move_panel(
        "preview",
        DockTarget::Float {
            x: 50.0,
            y: 50.0,
            width: 300.0,
            height: 200.0,
        },
    );
    let mut app = Driven::new(ROOT, layout, dock_scroll);
    let page = ["page"];
    let grip = ["page", "dock", "$float:preview", "$grip"];
    let resize = ["page", "dock", "$float:preview", "$resize"];
    assert!(maximum(&app.context, &page) > 100.0, "the page can pan");
    let from = center(&app.context, &grip);
    drag_finger(&mut app, from, at(from.x + 30.0, from.y + 20.0));
    let float = app.state().floating[0].clone();
    assert_eq!((float.x, float.y), (80.0, 70.0), "the group moved");
    assert_eq!(offset(&app.context, &page), 0.0, "the page did not pan");
    let from = center(&app.context, &resize);
    drag_finger(&mut app, from, at(from.x + 40.0, from.y + 30.0));
    let float = app.state().floating[0].clone();
    assert_eq!((float.width, float.height), (340.0, 230.0), "and grew");
    assert_eq!(offset(&app.context, &page), 0.0, "the page did not pan");
}

#[test]
fn a_finger_on_a_check_box_switch_radio_or_section_header_pans_the_scroll_area() {
    for path in [
        &["page", "check"][..],
        &["page", "switch"],
        &["page", "radio"],
        &["page", "section", "$header"],
    ] {
        let mut app = Driven::new(ROOT, Touched::default(), controls_scroll);
        let from = center(&app.context, path);
        drag_finger(&mut app, from, at(from.x, from.y - 60.0));
        assert_eq!(offset(&app.context, &["page"]), 60.0, "{path:?}");
        assert_eq!(app.state().taps, 0, "{path:?}: a pan is not a tap");
    }
}

// ---------------------------------------------------------------------------
// h. Identity.

struct Swap {
    which: usize,
    on: bool,
}

const SWAPPED: [&str; 5] = ["checkbox", "switch", "radio", "progress", "spinner"];

/// One widget of the family under one explicit key.
fn swapped(state: &Swap, ui: &mut Ui<'_, Msg<Swap>>) {
    ui.keyed("x", |ui| match state.which {
        0 => {
            ui.checkbox("Same", state.on, on(|_: &mut Swap, _: bool| ()));
        }
        1 => {
            ui.switch("Same", state.on, on(|_: &mut Swap, _: bool| ()));
        }
        2 => {
            ui.radio(
                "Same",
                usize::from(state.on),
                1,
                on(|_: &mut Swap, _: usize| ()),
            );
        }
        3 => ui.progress("Same", state.on.then_some(0.4)),
        _ => ui.spinner("Same"),
    });
}

#[test]
fn another_widget_of_the_family_under_the_same_key_replaces_the_node_and_the_same_one_keeps_it() {
    let mut app = Driven::new(
        ROOT,
        Swap {
            which: 0,
            on: false,
        },
        swapped,
    );
    let mut last = node(&app.context, &["x"]);
    for which in [1, 2, 3, 4, 0, 2, 1] {
        app.state_mut().which = which;
        let stats = app.frame();
        let id = node(&app.context, &["x"]);
        let name = SWAPPED[which];
        assert_ne!(id, last, "{name}: a new node");
        assert_eq!((stats.created, stats.removed), (1, 1), "{name}");
        last = id;
        // Declared again with only its value changed: the same node.
        app.state_mut().on = !app.state().on;
        let stats = app.frame();
        assert_eq!(node(&app.context, &["x"]), id, "{name}: kept");
        assert_eq!((stats.created, stats.removed), (0, 0), "{name}");
    }
}
