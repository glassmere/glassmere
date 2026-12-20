//! A widget written against `glassmere_core::kernel` alone is as good as a
//! built-in one: a switch on `Kind::Widget` that no kind names, and a slider
//! on `Kind::Slider`, each declared in one view beside the built-in widget it
//! copies. Both are given the same input and the tests compare what each
//! shows, answers and sends: none of them asserts a size, a colour or a
//! count taken from the built-in widget.
//!
//! A fact that only the kernel can state for its own kinds would show up as
//! a test that fails for the scratch widget and passes for the real one.

mod support;

use glassmere_core::app::Action as Msg;
use glassmere_core::kernel::{
    Control, ControlUpdate, Element, Handler, Kind, PaintCx, SLIDER_INSET, SWITCH_TRACK,
    WidgetFlags, WidgetKind, lerp_color, slider_track, slider_value,
};
use glassmere_core::{
    Action, Direction, Event, FormField, FrameStats, Key, Length, Modifiers, NodeSnapshot,
    NumericValue, Role, Style, TextWrap, TouchPhase, Transition, Ui,
};
use glassmere_scene::{Color, Point, Primitive, Rect, Scene, Size};
use glassmere_widgets::UiWidgets;
use std::time::Duration;
use support::{Driven, bounds, center, on};

const ROOT: Size = Size::new(600.0, 400.0);

/// The built-in widget, the scratch one and, for the switch, a check box.
const REAL: usize = 0;
const SCRATCH: usize = 1;
const CHECK: usize = 2;
const PATHS: [&[&str]; 3] = [&["real"], &["scratch"], &["check"]];

fn hover<S: 'static>(app: &mut Driven<S>, path: &[&str]) {
    let at = center(&app.context, path);
    app.context.event(Event::pointer_moved(at));
    app.frame();
}

fn press<S: 'static>(app: &mut Driven<S>, path: &[&str]) -> FrameStats {
    hover(app, path);
    app.context.event(Event::pointer_down());
    app.frame()
}

fn release<S: 'static>(app: &mut Driven<S>) -> FrameStats {
    app.context.event(Event::pointer_up());
    app.frame()
}

fn focus<S: 'static>(app: &mut Driven<S>, path: &[&str]) {
    let id = app.context.find(path).expect("the node is declared");
    assert!(
        app.context.action(id, Action::Focus),
        "{path:?} takes focus"
    );
    app.frame();
}

fn key_down<S: 'static>(app: &mut Driven<S>, key: Key) -> FrameStats {
    app.context.event(Event::KeyDown {
        key,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    app.frame()
}

fn key_up<S: 'static>(app: &mut Driven<S>, key: Key) -> FrameStats {
    app.context.event(Event::KeyUp(key));
    app.frame()
}

/// What the node at `path` paints, as its quads, texts and outlines with
/// their places counted from its corner and rounded, so that where the node
/// sits does not matter.
fn drawn<S: 'static>(app: &Driven<S>, path: &[&str]) -> Vec<String> {
    let bounds = bounds(&app.context, path);
    let at = |rect: &Rect| {
        format!(
            "{:.2},{:.2} {:.2}x{:.2}",
            rect.x - bounds.x,
            rect.y - bounds.y,
            rect.width,
            rect.height
        )
    };
    let inside = |rect: &Rect| {
        bounds.contains(Point {
            x: rect.x + rect.width / 2.0,
            y: rect.y + rect.height / 2.0,
        })
    };
    let primitives = &app.context.scene().primitives;
    primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Quad {
                rect,
                color,
                radius,
            } if inside(rect) => Some(format!("quad {} {color:?} {radius}", at(rect))),
            Primitive::Text {
                rect,
                text,
                font_size,
                color,
            } if inside(rect) => Some(format!("text {text:?} {} {font_size} {color:?}", at(rect))),
            Primitive::StyledText {
                rect,
                text,
                style,
                color,
            } if inside(rect) => Some(format!("text {text:?} {} {style:?} {color:?}", at(rect))),
            Primitive::Path { path, fill, stroke } if inside(&path.bounds()) => {
                Some(format!("path {} {fill:?} {stroke:?}", at(&path.bounds())))
            }
            _ => None,
        })
        .collect()
}

/// Everything the tree says of the node at `path` that does not depend on
/// where it is: its semantics and the note of the field around it.
fn facts<S: 'static>(app: &Driven<S>, path: &[&str]) -> String {
    let id = app.context.find(path).expect("the node is declared");
    let mut snapshot: NodeSnapshot = app.context.node(id).expect("the node is in the tree");
    snapshot.id = app.context.root();
    snapshot.parent = None;
    snapshot.children.clear();
    snapshot.labelled_by = None;
    snapshot.bounds = Rect::default();
    snapshot.clip = Rect::default();
    format!("{snapshot:?}")
}

// ---------------------------------------------------------------------------
// A switch that no kind names.

/// What `Ui::switch` declares, written from the outside: it states each fact
/// the kernel asks of a `Kind::Widget`, and the pill and the thumb it draws.
#[derive(Clone, Debug, PartialEq)]
struct Pill {
    label: String,
    on: bool,
}

impl WidgetKind for Pill {
    fn name(&self) -> &'static str {
        "Pill"
    }

    fn label(&self) -> Option<&str> {
        Some(&self.label)
    }

    fn role(&self) -> Option<Role> {
        Some(Role::Checkbox)
    }

    fn checked(&self) -> Option<bool> {
        Some(self.on)
    }

    fn focus_stop(&self) -> bool {
        true
    }

    fn flags(&self) -> WidgetFlags {
        WidgetFlags::TEXT_LEAF | WidgetFlags::TAKES_VALUE | WidgetFlags::SWITCH
    }

    fn lead(&self) -> f32 {
        SWITCH_TRACK.0 + 10.0
    }

    fn knob(&self) -> f32 {
        if self.on { 1.0 } else { 0.0 }
    }

    fn paint(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        let knob = cx.knob();
        let (width, height) = SWITCH_TRACK;
        let content = cx.content_box();
        let rtl = cx.rtl();
        let track = Rect {
            x: if rtl {
                content.x + content.width - width
            } else {
                content.x
            },
            y: content.y + (content.height - height) / 2.0,
            width,
            height,
        };
        let theme = cx.theme();
        let (off, on, thumb, thumb_on) = if cx.enabled() {
            let thumb = if theme.thumb == theme.accent {
                theme.window
            } else {
                theme.thumb
            };
            (theme.track, theme.accent, thumb, theme.window)
        } else {
            (
                theme.control_disabled,
                theme.text_disabled,
                theme.text_muted,
                theme.text_muted,
            )
        };
        scene.primitives.push(Primitive::Quad {
            rect: track,
            color: lerp_color(off, on, knob),
            radius: height / 2.0,
        });
        let inset = 3.0;
        let diameter = height - 2.0 * inset;
        let along = if rtl { 1.0 - knob } else { knob };
        scene.primitives.push(Primitive::Quad {
            rect: Rect {
                x: track.x + inset + (width - height) * along,
                y: track.y + inset,
                width: diameter,
                height: diameter,
            },
            color: lerp_color(thumb, thumb_on, knob),
            radius: diameter / 2.0,
        });
    }
}

/// The switch `Ui::switch` builds, as a view of the application's own would.
#[track_caller]
fn pill<M: 'static>(ui: &mut Ui<'_, M>, label: &str, on: bool, on_toggle: impl Fn(bool) -> M) {
    let key = ui.next_key();
    ui.push(Element {
        text: label.to_owned(),
        style: Style {
            wrap: TextWrap::None,
            transition: Some(Box::new(Transition::new(120))),
            ..Style::toggle()
        },
        enabled: ui.enabled,
        control: Control::Widget(Box::new(Pill {
            label: label.to_owned(),
            on,
        })),
        ..Element::new(key, Kind::Widget)
    });
    ui.set_handler(Handler::Message(on_toggle(!on)));
}

struct Switches {
    /// Whether each of the three is on.
    on: [bool; 3],
    enabled: bool,
    /// What each of the three sent.
    sent: [Vec<bool>; 3],
}

fn switches_view(state: &Switches, ui: &mut Ui<'_, Msg<Switches>>) {
    ui.enabled(state.enabled, |ui| {
        ui.keyed("real", |ui| {
            ui.switch(
                "Wi-Fi",
                state.on[REAL],
                on(|s: &mut Switches, v| s.sent[REAL].push(v)),
            );
        });
        ui.keyed("scratch", |ui| {
            pill(
                ui,
                "Wi-Fi",
                state.on[SCRATCH],
                on(|s: &mut Switches, v| s.sent[SCRATCH].push(v)),
            );
        });
        ui.keyed("check", |ui| {
            ui.checkbox(
                "Wi-Fi",
                state.on[CHECK],
                on(|s: &mut Switches, v| s.sent[CHECK].push(v)),
            );
        });
    });
}

fn switches(on: bool) -> Driven<Switches> {
    let state = Switches {
        on: [on; 3],
        enabled: true,
        sent: [Vec::new(), Vec::new(), Vec::new()],
    };
    Driven::new(ROOT, state, switches_view)
}

type Prepare<'a> = &'a dyn Fn(&mut Driven<Switches>, usize);

/// What `look` makes of the node `which`, in a fresh view of the three, once
/// `prepare` has been done to it.
fn seen<T>(
    on: bool,
    which: usize,
    prepare: Prepare<'_>,
    look: fn(&Driven<Switches>, &[&str]) -> T,
) -> T {
    let mut app = switches(on);
    prepare(&mut app, which);
    look(&app, PATHS[which])
}

/// `look` makes the same of the scratch switch as of the real one, once
/// `prepare` has been done to each.
fn assert_alike<T: std::fmt::Debug + PartialEq>(
    state: &str,
    on: bool,
    prepare: Prepare<'_>,
    look: fn(&Driven<Switches>, &[&str]) -> T,
) {
    let real = seen(on, REAL, prepare, look);
    assert_eq!(seen(on, SCRATCH, prepare, look), real, "{state}");
}

/// The scratch switch paints what the real one does, which paints something.
fn assert_painted_alike(state: &str, on: bool, prepare: Prepare<'_>) {
    assert!(
        !seen(on, REAL, prepare, drawn).is_empty(),
        "{state}: the real switch paints"
    );
    assert_alike(state, on, prepare, drawn);
}

#[test]
fn a_scratch_switch_has_the_box_of_the_real_one() {
    for on in [false, true] {
        let app = switches(on);
        let [real, scratch] = [REAL, SCRATCH].map(|which| bounds(&app.context, PATHS[which]));
        assert_eq!(
            (scratch.x, scratch.width, scratch.height),
            (real.x, real.width, real.height),
            "on: {on}"
        );
    }
}

#[test]
fn a_scratch_switch_is_painted_like_the_real_one_on_and_off() {
    for on in [false, true] {
        assert_painted_alike(&format!("on: {on}"), on, &|_, _| ());
    }
    let [off, on] = [false, true].map(|on| seen(on, REAL, &|_, _| (), drawn));
    assert_ne!(off, on, "the switch shows whether it is on");
}

#[test]
fn a_scratch_switch_is_painted_like_the_real_one_under_the_pointer_pressed_and_focused() {
    let hovered: Prepare<'_> = &|app, which| hover(app, PATHS[which]);
    let pressed: Prepare<'_> = &|app, which| {
        press(app, PATHS[which]);
    };
    let focused: Prepare<'_> = &|app, which| focus(app, PATHS[which]);
    for (state, prepare) in [
        ("hovered", hovered),
        ("pressed", pressed),
        ("focused", focused),
    ] {
        assert_painted_alike(state, true, prepare);
    }
    // The real switch draws nothing for the pointer, so hovered and pressed
    // look as at rest; the focus ring is the kernel's, and shows.
    let rest = seen(true, REAL, &|_, _| (), drawn);
    assert_eq!(seen(true, REAL, hovered, drawn), rest, "hovered");
    assert_eq!(seen(true, REAL, pressed, drawn), rest, "pressed");
    assert_ne!(seen(true, REAL, focused, drawn), rest, "focused");
}

#[test]
fn a_disabled_scratch_switch_is_painted_like_the_real_one() {
    for on in [false, true] {
        assert_painted_alike(&format!("on: {on}"), on, &|app, _| {
            app.state_mut().enabled = false;
            app.frame();
        });
    }
}

#[test]
fn a_scratch_switch_is_mirrored_like_the_real_one_in_a_right_to_left_window() {
    for on in [false, true] {
        assert_painted_alike(&format!("on: {on}"), on, &|app, _| {
            app.context.set_direction(Direction::Rtl);
            app.set_view(switches_view);
            app.frame();
        });
    }
    // The mirror is seen: the thumb of an off switch is on the other side.
    let mirrored = |direction| {
        let mut app = switches(false);
        app.context.set_direction(direction);
        app.set_view(switches_view);
        app.frame();
        drawn(&app, PATHS[SCRATCH])
    };
    assert_ne!(mirrored(Direction::Ltr), mirrored(Direction::Rtl));
}

#[test]
fn a_scratch_switch_is_painted_like_the_real_one_while_its_thumb_moves() {
    let moving = |which: usize, milliseconds: u64| {
        let mut app = switches(false);
        app.context.set_now(Duration::ZERO);
        app.frame();
        // The change is declared at 0 ms, and the thumb is seen on its way.
        app.state_mut().on[which] = true;
        app.frame();
        app.context.set_now(Duration::from_millis(milliseconds));
        app.frame();
        drawn(&app, PATHS[which])
    };
    let [start, middle, end] = [0, 60, 240].map(|at| moving(REAL, at));
    assert_ne!(middle, start, "the thumb has left");
    assert_ne!(middle, end, "the thumb has not arrived");
    for (at, real) in [(0, start), (60, middle), (240, end)] {
        assert_eq!(moving(SCRATCH, at), real, "{at} ms");
    }
}

#[test]
fn turning_a_scratch_switch_on_changes_repaints_and_damages_what_it_does_to_the_real_one() {
    let turned_on = |which: usize| {
        let mut app = switches(false);
        let bounds = bounds(&app.context, PATHS[which]);
        app.state_mut().on[which] = true;
        let stats = app.frame();
        let details = app
            .context
            .details(app.context.find(PATHS[which]).unwrap())
            .unwrap();
        let damage = app.context.damage_regions().iter().map(|rect| {
            let (x, y) = (rect.x - bounds.x, rect.y - bounds.y);
            format!("{x:.2},{y:.2} {:.2}x{:.2}", rect.width, rect.height)
        });
        (
            damage.collect::<Vec<_>>(),
            details.changed,
            details.painted,
            stats.paint_nodes,
        )
    };
    let real = turned_on(REAL);
    assert!(!real.0.is_empty(), "turning the real switch on damages it");
    assert!(real.2, "and paints it again");
    assert_eq!(turned_on(SCRATCH), real);
}

#[test]
fn a_scratch_switch_is_in_the_tab_order_where_it_is_declared() {
    let mut app = switches(false);
    for path in PATHS {
        support::key(&mut app.context, Key::Tab);
        app.frame();
        assert_eq!(app.context.focused(), app.context.find(path), "{path:?}");
    }
}

#[test]
fn a_scratch_switch_is_described_like_the_real_one() {
    for on in [false, true] {
        let state = format!("on: {on}");
        assert_alike(&state, on, &|_, _| (), facts);
        assert_alike(&state, on, &|app, which| focus(app, PATHS[which]), facts);
        assert_alike(
            &state,
            on,
            &|app, _| {
                app.state_mut().enabled = false;
                app.frame();
            },
            facts,
        );
    }
}

#[test]
fn a_scratch_switch_is_a_switch_to_assistive_technology_and_a_check_box_is_not() {
    let app = switches(true);
    let [real, scratch, check] = [REAL, SCRATCH, CHECK].map(|which| {
        app.context
            .node(app.context.find(PATHS[which]).unwrap())
            .unwrap()
    });
    assert_eq!(scratch.semantics, real.semantics);
    assert!(scratch.semantics.switch && scratch.checked == Some(true));
    assert_eq!(scratch.semantics.role, check.semantics.role);
    assert!(!check.semantics.switch);
}

#[test]
fn the_inspector_calls_a_scratch_switch_by_the_name_it_gives_itself() {
    let app = switches(false);
    let id = app.context.find(PATHS[SCRATCH]).unwrap();
    assert_eq!(app.context.details(id).unwrap().kind, "Pill");
}

#[test]
fn a_click_space_and_enter_send_the_scratch_switch_message_as_they_do_the_real_ones() {
    for on in [false, true] {
        let mut app = switches(on);
        for which in [REAL, SCRATCH] {
            let path = PATHS[which];
            press(&mut app, path);
            release(&mut app);
            focus(&mut app, path);
            for key in [Key::Space, Key::Enter] {
                key_down(&mut app, key);
                key_up(&mut app, key);
            }
        }
        let [real, scratch] = [REAL, SCRATCH].map(|which| app.state().sent[which].clone());
        assert_eq!(real, [!on; 3], "on: {on}: a click, Space and Enter");
        assert_eq!(scratch, real, "on: {on}");
    }
}

#[test]
fn a_disabled_scratch_switch_ignores_a_click_and_the_keys_like_the_real_one() {
    let mut app = switches(false);
    app.state_mut().enabled = false;
    app.frame();
    for which in [REAL, SCRATCH] {
        let path = PATHS[which];
        press(&mut app, path);
        release(&mut app);
        let id = app.context.find(path).unwrap();
        assert!(!app.context.action(id, Action::Focus), "{path:?}");
        assert!(!app.context.action(id, Action::Activate), "{path:?}");
        for key in [Key::Space, Key::Enter] {
            key_down(&mut app, key);
            key_up(&mut app, key);
        }
    }
    assert_eq!(app.state().sent[REAL], app.state().sent[SCRATCH]);
    assert!(app.state().sent[REAL].is_empty());
}

#[test]
fn assistive_technology_activates_a_scratch_switch_as_it_does_the_real_one() {
    let mut app = switches(false);
    for which in [REAL, SCRATCH] {
        let id = app.context.find(PATHS[which]).unwrap();
        assert!(app.context.action(id, Action::Activate), "{which}");
        app.frame();
    }
    assert_eq!(app.state().sent[SCRATCH], app.state().sent[REAL]);
    assert_eq!(app.state().sent[REAL], [true]);
}

/// A press or a key that only takes hold of a control with a handler does not
/// declare the view until it is let go.
#[test]
fn a_press_on_a_scratch_switch_holds_the_frame_as_it_does_on_the_real_one() {
    let held = |which: usize| {
        let mut app = switches(false);
        let path = PATHS[which];
        let by_pointer = press(&mut app, path);
        let let_go = release(&mut app);
        focus(&mut app, path);
        let by_key = key_down(&mut app, Key::Space);
        let key_let_go = key_up(&mut app, Key::Space);
        [by_pointer, let_go, by_key, key_let_go].map(|stats| (stats.declared, stats.messages))
    };
    let real = held(REAL);
    assert!(!real[0].0 && !real[2].0, "the real switch holds the frame");
    assert_eq!(held(SCRATCH), real);
}

#[test]
fn the_pointer_over_a_scratch_switch_is_the_one_over_the_real_switch() {
    let cursor = |which: usize, enabled: bool| {
        let mut app = switches(false);
        app.state_mut().enabled = enabled;
        app.frame();
        let id = app.context.find(PATHS[which]).unwrap();
        (app.context.cursor(id), app.context.pressable_cursor())
    };
    let (real, pressable) = cursor(REAL, true);
    assert_eq!(real, pressable, "a switch takes a press");
    assert_eq!(cursor(SCRATCH, true).0, real);
    assert_eq!(cursor(SCRATCH, false).0, cursor(REAL, false).0);
    assert_ne!(cursor(REAL, false).0, pressable, "a disabled one does not");
}

// ---------------------------------------------------------------------------
// A finger.

const PAGE: [&[&str]; 2] = [&["page", "real"], &["page", "scratch"]];

struct Touched {
    taps: [u32; 2],
}

fn touched_view(_: &Touched, ui: &mut Ui<'_, Msg<Touched>>) {
    ui.keyed("page", |ui| {
        let style = Style::default()
            .width(Length::Px(600.0))
            .height(Length::Px(300.0));
        ui.scroll(style, |ui| {
            ui.keyed("real", |ui| {
                ui.switch(
                    "Wi-Fi",
                    false,
                    on(|s: &mut Touched, _: bool| s.taps[REAL] += 1),
                );
            });
            ui.keyed("scratch", |ui| {
                pill(
                    ui,
                    "Wi-Fi",
                    false,
                    on(|s: &mut Touched, _: bool| s.taps[SCRATCH] += 1),
                );
            });
            for index in 0..30 {
                ui.keyed(format!("row{index}"), |ui| ui.label("row"));
            }
        });
    });
}

fn touch(app: &mut Driven<Touched>, phase: TouchPhase, position: Point) {
    app.context.event(Event::Touch {
        id: 1,
        phase,
        position,
        force: None,
        pen: None,
    });
}

/// What a finger does that goes down on the node `which`, and either lifts
/// or is dragged up by 60 pixels: the messages it sent, and how far the
/// scroll area moved.
fn fingered(which: usize, drag: bool) -> (u32, f32) {
    let mut app = Driven::new(ROOT, Touched { taps: [0; 2] }, touched_view);
    let from = center(&app.context, PAGE[which]);
    let to = Point {
        x: from.x,
        y: from.y - if drag { 60.0 } else { 0.0 },
    };
    app.context.set_now(Duration::ZERO);
    touch(&mut app, TouchPhase::Started, from);
    for step in 1..=6u32 {
        app.context
            .set_now(Duration::from_millis(u64::from(step) * 10));
        let part = step as f32 / 6.0;
        let at = Point {
            x: from.x + (to.x - from.x) * part,
            y: from.y + (to.y - from.y) * part,
        };
        touch(&mut app, TouchPhase::Moved, at);
    }
    touch(&mut app, TouchPhase::Ended, to);
    app.frame();
    let page = app.context.find(&["page"]).unwrap();
    let offset = app.context.node(page).unwrap().scroll.unwrap().offset;
    (app.state().taps[which], offset)
}

#[test]
fn a_finger_taps_and_pans_over_a_scratch_switch_as_it_does_over_the_real_one() {
    for drag in [false, true] {
        let real = fingered(REAL, drag);
        assert_eq!(fingered(SCRATCH, drag), real, "drag: {drag}");
        // A tap sends one message and moves nothing, a pan the other way round.
        assert_eq!(real.0, u32::from(!drag), "drag: {drag}");
        assert_eq!(real.1 > 0.0, drag, "drag: {drag}");
    }
}

// ---------------------------------------------------------------------------
// The note of a form field.

struct Noted {
    error: Option<String>,
}

fn noted_view(state: &Noted, ui: &mut Ui<'_, Msg<Noted>>) {
    for (name, which) in [("real", REAL), ("scratch", SCRATCH)] {
        let note = FormField::new("Name")
            .help("Some help")
            .required(true)
            .error(state.error.clone());
        ui.keyed(name, |ui| {
            ui.form_field(note, |ui| {
                ui.keyed("control", |ui| {
                    // The control has no name of its own: the field names it.
                    if which == REAL {
                        ui.switch("", false, on(|_: &mut Noted, _: bool| ()));
                    } else {
                        pill(ui, "", false, on(|_: &mut Noted, _: bool| ()));
                    }
                });
            });
        });
    }
}

#[test]
fn a_form_field_gives_a_scratch_switch_its_note_as_it_does_the_real_one() {
    for error in [None, Some("Wrong".to_owned())] {
        let app = Driven::new(
            ROOT,
            Noted {
                error: error.clone(),
            },
            noted_view,
        );
        let path = |name| [name, "control"];
        let (real, scratch) = (path("real"), path("scratch"));
        let said = error.as_deref().unwrap_or("Some help");
        let snapshot = app.context.node(app.context.find(&real).unwrap()).unwrap();
        assert_eq!(snapshot.semantics.label, "Name", "{error:?}: named");
        assert!(snapshot.required, "{error:?}");
        assert_eq!(snapshot.invalid, error.is_some(), "{error:?}");
        assert_eq!(snapshot.description.as_deref(), Some(said), "{error:?}");
        assert_eq!(facts(&app, &scratch), facts(&app, &real), "{error:?}");
        let labelled = |path| {
            let node = app.context.find(path).unwrap();
            app.context.node(node).unwrap().labelled_by.is_some()
        };
        assert!(labelled(&real) && labelled(&scratch), "{error:?}");
        assert_eq!(drawn(&app, &scratch), drawn(&app, &real), "{error:?}");
    }
}

// ---------------------------------------------------------------------------
// Identity.

struct Swapped {
    scratch: bool,
}

fn swapped_view(state: &Swapped, ui: &mut Ui<'_, Msg<Swapped>>) {
    ui.keyed("x", |ui| {
        if state.scratch {
            pill(ui, "Same", false, on(|_: &mut Swapped, _: bool| ()));
        } else {
            ui.switch("Same", false, on(|_: &mut Swapped, _: bool| ()));
        }
    });
}

#[test]
fn the_scratch_switch_and_the_real_one_under_one_key_replace_each_other() {
    let mut app = Driven::new(ROOT, Swapped { scratch: false }, swapped_view);
    let mut last = app.context.find(&["x"]).unwrap();
    for scratch in [true, false, true] {
        app.state_mut().scratch = scratch;
        let stats = app.frame();
        let id = app.context.find(&["x"]).unwrap();
        assert_ne!(id, last, "scratch: {scratch}: a new node");
        assert_eq!((stats.created, stats.removed), (1, 1), "scratch: {scratch}");
        last = id;
        // Declared again as the same widget: the same node.
        app.state_mut().scratch = scratch;
        let stats = app.frame();
        assert_eq!(
            app.context.find(&["x"]),
            Some(id),
            "scratch: {scratch}: kept"
        );
        assert_eq!((stats.created, stats.removed), (0, 0), "scratch: {scratch}");
    }
}

struct Led {
    lead: bool,
}

/// Four widgets known by the lines that declare them, and a leading four that
/// come and go: with no key, a helper that is not `#[track_caller]` shows.
fn led_view(state: &Led, ui: &mut Ui<'_, Msg<Led>>) {
    if state.lead {
        ui.switch("Wi-Fi", false, on(|_: &mut Led, _: bool| ()));
        pill(ui, "Wi-Fi", false, on(|_: &mut Led, _: bool| ()));
        ui.slider(
            "Volume",
            50.0,
            LOW..=HIGH,
            STEP,
            on(|_: &mut Led, _: f64| ()),
        );
        rail(ui, "Volume", 50.0, on(|_: &mut Led, _: f64| ()));
    }
    ui.switch("Wi-Fi", false, on(|_: &mut Led, _: bool| ()));
    pill(ui, "Wi-Fi", false, on(|_: &mut Led, _: bool| ()));
    ui.slider(
        "Volume",
        50.0,
        LOW..=HIGH,
        STEP,
        on(|_: &mut Led, _: f64| ()),
    );
    rail(ui, "Volume", 50.0, on(|_: &mut Led, _: f64| ()));
}

#[test]
fn the_widgets_after_a_conditional_four_keep_their_nodes_as_the_real_ones_do() {
    let mut app = Driven::new(ROOT, Led { lead: false }, led_view);
    let declared = |app: &Driven<Led>| {
        app.context
            .node(app.context.root())
            .expect("the root is in the tree")
            .children
    };
    let before = declared(&app);
    assert_eq!(before.len(), 4);
    app.state_mut().lead = true;
    app.frame();
    let after = declared(&app);
    assert_eq!(after.len(), 8);
    for (index, name) in ["switch", "scratch switch", "slider", "scratch slider"]
        .into_iter()
        .enumerate()
    {
        assert_eq!(after[4 + index], before[index], "the {name} keeps its node");
    }
}

// ---------------------------------------------------------------------------
// A slider that the track engine serves.

const LOW: f64 = 0.0;
const HIGH: f64 = 100.0;
const STEP: f64 = 5.0;

/// What `Ui::slider` declares, written from the outside: a value on a track,
/// which the kernel moves through the two hooks that take and snap a number.
#[derive(Clone, Debug, PartialEq)]
struct Rail {
    label: String,
    value: f64,
}

impl WidgetKind for Rail {
    fn label(&self) -> Option<&str> {
        Some(&self.label)
    }

    fn numeric(&self) -> Option<NumericValue> {
        Some(NumericValue {
            value: self.value,
            min: LOW,
            max: HIGH,
            step: STEP,
        })
    }

    fn set_number(&mut self, number: f64) -> Option<f64> {
        let next = slider_value(number, LOW, HIGH, STEP);
        (next != self.value).then(|| {
            self.value = next;
            next
        })
    }

    fn paint(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        let theme = cx.theme();
        let track = slider_track(cx.bounds());
        let fraction = ((self.value - LOW) / (HIGH - LOW)) as f32;
        let rtl = cx.rtl();
        let thumb = if rtl { 1.0 - fraction } else { fraction };
        let enabled = cx.enabled();
        let (groove, fill) = if enabled {
            (theme.track, theme.accent)
        } else {
            (theme.control, theme.text_disabled)
        };
        scene.primitives.push(Primitive::Quad {
            rect: track,
            color: groove,
            radius: 2.0,
        });
        scene.primitives.push(Primitive::Quad {
            rect: Rect {
                x: if rtl {
                    track.x + track.width * thumb
                } else {
                    track.x
                },
                width: track.width * fraction,
                ..track
            },
            color: fill,
            radius: 2.0,
        });
        let centre = (track.x + track.width * thumb, track.y + track.height / 2.0);
        // Under the pointer the thumb grows a halo, a stronger one while dragged.
        let dragged = cx.captured();
        let hovered = cx.hovered();
        if dragged || hovered {
            let halo = 12.0;
            let accent = theme.accent;
            let bounds = cx.bounds();
            let left = (centre.0 - halo).max(bounds.x);
            let right = (centre.0 + halo).min(bounds.x + bounds.width);
            scene.primitives.push(Primitive::Quad {
                rect: Rect {
                    x: left,
                    y: centre.1 - halo,
                    width: right - left,
                    height: halo * 2.0,
                },
                color: Color(
                    accent.0,
                    accent.1,
                    accent.2,
                    if dragged { 0x59 } else { 0x33 },
                ),
                radius: halo,
            });
        }
        // It grows under the pointer and is pressed in while held.
        let size = if dragged {
            6.0
        } else if hovered {
            8.0
        } else {
            7.0
        };
        scene.primitives.push(Primitive::Quad {
            rect: Rect {
                x: centre.0 - size,
                y: centre.1 - size,
                width: size * 2.0,
                height: size * 2.0,
            },
            color: if enabled {
                theme.thumb
            } else {
                theme.text_muted
            },
            radius: size,
        });
    }
}

/// The slider `Ui::slider` builds, with the range and step above.
#[track_caller]
fn rail<M: 'static>(
    ui: &mut Ui<'_, M>,
    label: &str,
    value: f64,
    on_change: impl Fn(f64) -> M + 'static,
) {
    let key = ui.next_key();
    let value = slider_value(value, LOW, HIGH, STEP);
    ui.push(Element {
        text: format!("{label}: {value:.0}"),
        style: Style {
            width: Length::Px(280.0),
            max_width: Length::Percent(1.0),
            height: Length::Px(64.0),
            padding: SLIDER_INSET,
            ..Style::button()
        },
        enabled: ui.enabled,
        control: Control::Widget(Box::new(Rail {
            label: label.to_owned(),
            value,
        })),
        ..Element::new(key, Kind::Slider)
    });
    ui.set_handler(Handler::Map(Box::new(move |update| match update {
        ControlUpdate::Number(number) => Some(on_change(slider_value(number, LOW, HIGH, STEP))),
        _ => None,
    })));
}

/// What one of the two sliders holds and has sent.
struct Level {
    value: f64,
    said: Vec<f64>,
}

impl Level {
    fn set(&mut self, value: f64) {
        self.value = value;
        self.said.push(value);
    }
}

struct Dials {
    levels: [Level; 2],
    enabled: bool,
}

fn dials_view(state: &Dials, ui: &mut Ui<'_, Msg<Dials>>) {
    ui.enabled(state.enabled, |ui| {
        ui.keyed("real", |ui| {
            ui.slider(
                "Volume",
                state.levels[REAL].value,
                LOW..=HIGH,
                STEP,
                on(|s: &mut Dials, v| s.levels[REAL].set(v)),
            );
        });
        ui.keyed("scratch", |ui| {
            rail(
                ui,
                "Volume",
                state.levels[SCRATCH].value,
                on(|s: &mut Dials, v| s.levels[SCRATCH].set(v)),
            );
        });
    });
}

fn dials(direction: Direction) -> Driven<Dials> {
    let level = || Level {
        value: 50.0,
        said: Vec::new(),
    };
    let state = Dials {
        levels: [level(), level()],
        enabled: true,
    };
    let mut app = Driven::new(ROOT, state, dials_view);
    app.context.set_direction(direction);
    app.set_view(dials_view);
    app.frame();
    app
}

type Setup<'a> = &'a dyn Fn(&mut Driven<Dials>, &[&str]);

/// What the slider `which` answers, what it has sent, what it holds, what the
/// tree says of it and what it paints, in a fresh view of the two, once
/// `script` is done to it.
fn moved<T>(
    which: usize,
    direction: Direction,
    script: impl Fn(&mut Driven<Dials>, &[&str]) -> T,
) -> (T, Vec<f64>, f64, String, Vec<String>) {
    let mut app = dials(direction);
    let answered = script(&mut app, PATHS[which]);
    let level = &app.state().levels[which];
    (
        answered,
        level.said.clone(),
        level.value,
        facts(&app, PATHS[which]),
        drawn(&app, PATHS[which]),
    )
}

/// The scratch slider answers the way the real one does to `script`, in both
/// directions of writing, and the real one answers with something.
fn assert_moved_alike<T: std::fmt::Debug + PartialEq>(
    script: impl Fn(&mut Driven<Dials>, &[&str]) -> T,
) {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let real = moved(REAL, direction, &script);
        assert!(!real.1.is_empty(), "{direction:?}: the real slider sends");
        assert_eq!(moved(SCRATCH, direction, &script), real, "{direction:?}");
    }
}

/// The point on the track of the slider at `path`, `fraction` of the way along.
fn along(app: &Driven<Dials>, path: &[&str], fraction: f32) -> Point {
    let track = slider_track(bounds(&app.context, path));
    Point {
        x: track.x + track.width * fraction,
        y: track.y + track.height / 2.0,
    }
}

#[test]
fn a_press_and_a_drag_move_the_scratch_slider_as_they_move_the_real_one() {
    assert_moved_alike(|app, path| {
        let [start, middle, past] = [0.2, 0.7, 1.4].map(|fraction| along(app, path, fraction));
        app.context.event(Event::pointer_moved(start));
        app.context.event(Event::pointer_down());
        app.frame();
        for to in [middle, past] {
            app.context.event(Event::pointer_moved(to));
            app.frame();
        }
        release(app);
    });
}

#[test]
fn the_arrow_page_home_and_end_keys_move_the_scratch_slider_as_they_move_the_real_one() {
    assert_moved_alike(|app, path| {
        focus(app, path);
        for key in [
            Key::ArrowRight,
            Key::ArrowRight,
            Key::ArrowUp,
            Key::ArrowLeft,
            Key::ArrowDown,
            Key::PageUp,
            Key::PageDown,
            Key::Home,
            Key::ArrowRight,
            Key::End,
            Key::ArrowRight,
        ] {
            key_down(app, key);
            key_up(app, key);
        }
    });
}

#[test]
fn assistive_technology_sets_and_steps_the_scratch_slider_as_it_does_the_real_one() {
    assert_moved_alike(|app, path| {
        let id = app.context.find(path).unwrap();
        [
            Action::SetNumber(70.0),
            Action::SetNumber(72.0),
            Action::SetNumber(250.0),
            Action::SetNumber(f64::NAN),
            Action::Decrement,
            Action::Increment,
            Action::Increment,
            Action::SetNumber(-3.0),
            Action::Decrement,
        ]
        .map(|action| {
            let taken = app.context.action(id, action);
            app.frame();
            taken
        })
    });
}

#[test]
fn a_scratch_slider_is_painted_like_the_real_one_along_its_track() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let painted = |which: usize| {
            [0.0, 35.0, 100.0].map(|value| {
                let mut app = dials(direction);
                app.state_mut().levels[which].value = value;
                app.frame();
                drawn(&app, PATHS[which])
            })
        };
        let real = painted(REAL);
        assert_ne!(real[0], real[1], "{direction:?}: the thumb moves");
        assert_eq!(painted(SCRATCH), real, "{direction:?}");
    }
}

#[test]
fn a_scratch_slider_is_painted_like_the_real_one_under_the_pointer_and_disabled() {
    let states: [(&str, Setup<'_>); 4] = [
        ("at rest", &|_, _| ()),
        ("hovered", &|app, path| hover(app, path)),
        ("pressed", &|app, path| {
            press(app, path);
        }),
        ("disabled", &|app, _| {
            app.state_mut().enabled = false;
            app.frame();
        }),
    ];
    for direction in [Direction::Ltr, Direction::Rtl] {
        let painted = |which: usize, prepare: Setup<'_>| {
            let mut app = dials(direction);
            prepare(&mut app, PATHS[which]);
            drawn(&app, PATHS[which])
        };
        let mut seen = Vec::new();
        for (state, prepare) in states {
            let real = painted(REAL, prepare);
            assert!(
                !seen.contains(&real),
                "{direction:?}: {state} looks like another state"
            );
            assert_eq!(painted(SCRATCH, prepare), real, "{direction:?}: {state}");
            seen.push(real);
        }
    }
}
