mod support;

use glassmere_core::app::Action as Msg;
use glassmere_core::kernel::SLIDER_INSET;
use glassmere_core::{
    Action, Button, Context, Cursor, Direction, Dirty, Event, Key, Label, Length, Link, Modifiers,
    MonospaceMeasurer, PointerButton, Role, Style, TextEdit, TextOverflow, TextWrap, Transition,
    Ui,
};
use glassmere_scene::{Color, Point, Primitive, Rect, Segment, Size};
use glassmere_widgets::{Collapsible, Progress, Slider, Spinner, Switch, UiWidgets};
use std::ops::RangeInclusive;
use std::time::Duration;
use support::{Driven, act, center, click, misuse_reported, on};

const ROOT: Size = Size::new(400.0, 300.0);

fn frame_at(context: &mut Context, milliseconds: u64, view: impl FnOnce(&mut Ui<'_>)) {
    context.set_now(Duration::from_millis(milliseconds));
    context.run(ROOT, &mut MonospaceMeasurer, view);
}

fn bounds(context: &Context, path: &[&str]) -> Rect {
    context.node(context.find(path).unwrap()).unwrap().bounds
}

/// The rectangles of the quads drawn in `color`.
fn quads(context: &Context, color: Color) -> Vec<Rect> {
    context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Quad {
                rect, color: shade, ..
            } if *shade == color => Some(*rect),
            _ => None,
        })
        .collect()
}

fn bar(ui: &mut Ui<'_>, name: &str, value: Option<f64>) {
    ui.keyed(name, |ui| ui.progress(Progress::new(name), value));
}

#[test]
fn a_progress_bar_reads_as_a_percentage_clamped_to_its_range() {
    let mut context = Context::new();
    frame_at(&mut context, 0, |ui| {
        ui.keyed("page", |ui| {
            ui.column(Style::default().gap(4.0), |ui| {
                bar(ui, "quarter", Some(0.25));
                bar(ui, "over", Some(3.0));
                bar(ui, "under", Some(-1.0));
                bar(ui, "nan", Some(f64::NAN));
                bar(ui, "infinite", Some(f64::INFINITY));
                bar(ui, "negative_infinite", Some(f64::NEG_INFINITY));
                bar(ui, "unknown", None);
            });
        });
    });
    let snapshot = |name: &str| {
        context
            .node(context.find(&["page", name]).unwrap())
            .unwrap()
    };
    let quarter = snapshot("quarter");
    assert_eq!(quarter.semantics.role, Role::ProgressBar);
    assert!(!quarter.semantics.busy);
    assert_eq!(quarter.semantics.label, "quarter");
    assert_eq!(quarter.value.as_deref(), Some("25%"));
    assert_eq!(
        quarter.numeric.map(|n| (n.value, n.min, n.max)),
        Some((25.0, 0.0, 100.0))
    );
    assert!(!quarter.semantics.focusable);
    assert_eq!(snapshot("over").value.as_deref(), Some("100%"));
    assert_eq!(snapshot("under").value.as_deref(), Some("0%"));
    // What is no number is no progress yet, and an infinity is a bound.
    for (name, percent) in [
        ("nan", 0.0),
        ("infinite", 100.0),
        ("negative_infinite", 0.0),
    ] {
        let node = snapshot(name);
        assert_eq!(node.value, Some(format!("{percent}%")), "{name}");
        assert_eq!(
            node.numeric.map(|n| (n.value, n.min, n.max)),
            Some((percent, 0.0, 100.0)),
            "{name}"
        );
    }
    let unknown = snapshot("unknown");
    assert_eq!(unknown.semantics.role, Role::ProgressBar);
    assert!(unknown.semantics.busy);
    assert_eq!((unknown.value, unknown.numeric), (None, None));
}

#[test]
fn a_progress_bar_fills_its_share_of_the_track_from_the_start_edge() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| bar(ui, "upload", Some(0.25));
    frame_at(&mut context, 0, view);
    let track = bounds(&context, &["upload"]);
    let accent = context.theme().accent;
    let fill = quads(&context, accent);
    assert_eq!(fill.len(), 1);
    assert_eq!((fill[0].x, fill[0].width), (track.x, track.width * 0.25));
    assert_eq!(quads(&context, context.theme().track), vec![track]);

    // Right to left starts at the other edge.
    let mut context = Context::new();
    frame_at(&mut context, 0, |ui| {
        ui.keyed("page", |ui| {
            ui.container(Style::default().direction(Direction::Rtl), |ui| {
                bar(ui, "upload", Some(0.25));
            });
        });
    });
    let track = bounds(&context, &["page", "upload"]);
    let fill = quads(&context, context.theme().accent);
    assert_eq!(fill[0].x + fill[0].width, track.x + track.width);
}

#[test]
fn a_disabled_progress_bar_is_dimmed_and_says_so() {
    let mut context = Context::new();
    frame_at(&mut context, 0, |ui| {
        ui.enabled(false, |ui| bar(ui, "upload", Some(0.5)));
    });
    let node = context.node(context.find(&["upload"]).unwrap()).unwrap();
    assert!(node.semantics.disabled);
    assert!(quads(&context, context.theme().accent).is_empty());
    assert_eq!(quads(&context, context.theme().text_disabled).len(), 1);
}

#[test]
fn an_unknown_progress_bar_moves_and_repaints_only_its_own_box() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("page", |ui| {
            ui.column(Style::default().gap(20.0), |ui| {
                ui.label("Static text above");
                bar(ui, "busy", None);
                bar(ui, "done", Some(1.0));
            });
        });
    };
    frame_at(&mut context, 0, view);
    assert!(context.animating());
    let track = bounds(&context, &["page", "busy"]);
    let segment = |context: &Context| quads(context, context.theme().accent)[0];
    let first = segment(&context);

    frame_at(&mut context, 400, view);
    assert_ne!(segment(&context), first, "the segment has moved");
    assert!(context.animating());
    let damage = context.damage_regions();
    assert!(!damage.is_empty());
    assert!(
        damage.iter().all(|region| {
            region.x >= track.x - 1.0
                && region.y >= track.y - 1.0
                && region.x + region.width <= track.x + track.width + 1.0
                && region.y + region.height <= track.y + track.height + 1.0
        }),
        "only the bar is damaged: {damage:?} outside {track:?}"
    );
}

#[test]
fn reduced_motion_keeps_an_unknown_progress_bar_still_and_the_window_idle() {
    let mut context = Context::new();
    context.set_reduced_motion(true);
    let view = |ui: &mut Ui<'_>| bar(ui, "busy", None);
    frame_at(&mut context, 0, view);
    let still = quads(&context, context.theme().accent);
    assert_eq!(still.len(), 1, "a segment is still drawn");
    assert!(!context.animating());
    frame_at(&mut context, 700, view);
    assert_eq!(quads(&context, context.theme().accent), still);
    assert!(!context.animating());
}

#[test]
fn a_known_progress_bar_and_a_window_without_one_stay_idle() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| {
        bar(ui, "done", Some(0.5));
        ui.label("text");
    };
    frame_at(&mut context, 0, view);
    assert!(!context.animating());
    frame_at(&mut context, 900, view);
    assert!(!context.animating());
    assert!(context.damage_regions().is_empty());
}

/// The dots a spinner draws, as (rectangle, opacity), in paint order.
fn dots(context: &Context) -> Vec<(Rect, u8)> {
    let accent = context.theme().accent;
    context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Quad { rect, color, .. }
                if (color.0, color.1, color.2) == (accent.0, accent.1, accent.2) =>
            {
                Some((*rect, color.3))
            }
            _ => None,
        })
        .collect()
}

fn spin(ui: &mut Ui<'_>) {
    ui.keyed("page", |ui| {
        ui.column(Style::default().gap(20.0), |ui| {
            ui.label("Static text above");
            ui.keyed("busy", |ui| ui.spinner("Loading"));
            ui.label("Static text below");
        });
    });
}

#[test]
fn a_spinner_is_a_busy_progress_bar_without_a_value_and_cannot_be_focused() {
    let mut context = Context::new();
    frame_at(&mut context, 0, spin);
    let node = context
        .node(context.find(&["page", "busy"]).unwrap())
        .unwrap();
    assert_eq!(node.semantics.role, Role::ProgressBar);
    assert!(node.semantics.busy);
    assert_eq!(node.semantics.label, "Loading");
    assert!(!node.semantics.focusable);
    assert_eq!((node.value, node.numeric), (None, None));
    let size = bounds(&context, &["page", "busy"]);
    assert_eq!((size.width, size.height), (24.0, 24.0));
    // The label is a name and is not drawn.
    assert!(!support::shows(&context, "Loading"));
}

#[test]
fn a_spinner_turns_and_repaints_only_its_own_box() {
    let mut context = Context::new();
    frame_at(&mut context, 0, spin);
    assert!(context.animating());
    let spinner = bounds(&context, &["page", "busy"]);
    let first = dots(&context);
    assert_eq!(first.len(), 10);
    assert!(first.iter().all(|(rect, _)| {
        rect.x >= spinner.x
            && rect.y >= spinner.y
            && rect.x + rect.width <= spinner.x + spinner.width
            && rect.y + rect.height <= spinner.y + spinner.height
    }));
    let strongest = |dots: &[(Rect, u8)]| {
        dots.iter()
            .enumerate()
            .max_by_key(|(_, (_, alpha))| *alpha)
            .unwrap()
            .0
    };
    frame_at(&mut context, 300, spin);
    let later = dots(&context);
    assert_ne!(strongest(&first), strongest(&later), "the trail has turned");
    let damage = context.damage_regions();
    assert!(!damage.is_empty());
    assert!(
        damage.iter().all(|region| {
            region.x >= spinner.x - 1.0
                && region.y >= spinner.y - 1.0
                && region.x + region.width <= spinner.x + spinner.width + 1.0
                && region.y + region.height <= spinner.y + spinner.height + 1.0
        }),
        "only the spinner is damaged: {damage:?} outside {spinner:?}"
    );
}

#[test]
fn reduced_motion_stops_a_spinner_and_the_window_goes_idle() {
    let mut context = Context::new();
    context.set_reduced_motion(true);
    frame_at(&mut context, 0, spin);
    let still = dots(&context);
    assert_eq!(still.len(), 10);
    assert!(!context.animating());
    frame_at(&mut context, 450, spin);
    assert_eq!(dots(&context), still);
    assert!(!context.animating());
    assert!(context.damage_regions().is_empty());
}

#[test]
fn a_spinner_that_is_removed_leaves_the_window_idle() {
    let mut context = Context::new();
    frame_at(&mut context, 0, spin);
    assert!(context.animating());
    let without = |ui: &mut Ui<'_>| {
        ui.keyed("page", |ui| ui.label("Done"));
    };
    frame_at(&mut context, 16, without);
    frame_at(&mut context, 32, without);
    assert!(!context.animating());
}

#[test]
fn a_disabled_spinner_is_dimmed_and_a_style_sizes_and_colors_it() {
    let mut context = Context::new();
    frame_at(&mut context, 0, |ui| {
        ui.enabled(false, |ui| ui.spinner("Loading"));
    });
    assert!(dots(&context).is_empty());
    assert_eq!(quads(&context, context.theme().text_disabled).len(), 1);

    let mut context = Context::new();
    let red = Color(200, 0, 0, 255);
    frame_at(&mut context, 0, |ui| {
        ui.keyed("big", |ui| {
            ui.spinner(Spinner::new("Loading").style(Style {
                width: Length::Px(48.0),
                height: Length::Px(48.0),
                foreground: Some(red),
                ..Style::default()
            }));
        });
    });
    assert_eq!(bounds(&context, &["big"]).width, 48.0);
    assert_eq!(
        quads(&context, red).len(),
        1,
        "only the head is at full strength"
    );
}

struct Toggles {
    on: bool,
    flips: u32,
}

fn toggles_view(state: &Toggles, ui: &mut Ui<'_, Msg<Toggles>>) {
    ui.keyed("page", |ui| {
        ui.column(Style::default().gap(12.0), |ui| {
            ui.keyed("wifi", |ui| {
                ui.switch(
                    "Wi-Fi",
                    state.on,
                    on(|s: &mut Toggles, on: bool| {
                        s.on = on;
                        s.flips += 1;
                    }),
                )
            });
            ui.enabled(false, |ui| {
                ui.keyed("locked", |ui| {
                    ui.switch(
                        "Locked",
                        true,
                        on(|s: &mut Toggles, _: bool| s.flips += 100),
                    )
                });
            });
        });
    });
}

fn toggles() -> Driven<Toggles> {
    Driven::new(
        ROOT,
        Toggles {
            on: false,
            flips: 0,
        },
        toggles_view,
    )
}

/// Moves to the middle of the node at `path` and presses and releases.
fn click_on(context: &mut Context, path: &[&str]) {
    let at = center(context, path);
    click(context, at);
}

fn press(context: &mut Context, key: Key) {
    context.event(Event::KeyDown {
        key,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    context.event(Event::KeyUp(key));
}

#[test]
fn a_switch_sends_the_opposite_of_what_it_shows_for_a_click() {
    let mut app = toggles();
    click_on(&mut app.context, &["page", "wifi"]);
    app.frame();
    assert!(app.state().on);
    assert_eq!(app.state().flips, 1);
    click_on(&mut app.context, &["page", "wifi"]);
    app.frame();
    assert!(!app.state().on);
    assert_eq!(app.state().flips, 2);
    app.frame();
    assert_eq!(app.state().flips, 2, "one message per click");
}

#[test]
fn a_switch_toggles_from_the_keyboard_and_from_assistive_technology() {
    let mut app = toggles();
    press(&mut app.context, Key::Tab);
    assert_eq!(app.context.focused(), app.context.find(&["page", "wifi"]));
    press(&mut app.context, Key::Space);
    app.frame();
    assert!(app.state().on);
    press(&mut app.context, Key::Enter);
    app.frame();
    assert!(!app.state().on);
    let wifi = app.context.find(&["page", "wifi"]).unwrap();
    assert!(app.context.action(wifi, Action::Activate));
    app.frame();
    assert!(app.state().on);
    assert_eq!(app.state().flips, 3);
}

#[test]
fn a_disabled_switch_cannot_be_focused_or_toggled_and_says_so() {
    let mut app = toggles();
    let locked = app.context.find(&["page", "locked"]).unwrap();
    assert!(!app.context.action(locked, Action::Activate));
    click_on(&mut app.context, &["page", "locked"]);
    press(&mut app.context, Key::Tab);
    press(&mut app.context, Key::Tab);
    assert_ne!(app.context.focused(), Some(locked));
    app.frame();
    assert_eq!(app.state().flips, 0);
    let node = app.context.node(locked).unwrap();
    assert!(node.semantics.disabled);
    assert!(!node.semantics.focusable);
    assert_eq!(node.checked, Some(true));
}

#[test]
fn a_switch_is_a_checkbox_flagged_as_a_switch_with_a_name_and_a_checked_state() {
    let mut app = toggles();
    let wifi = app.context.find(&["page", "wifi"]).unwrap();
    let node = app.context.node(wifi).unwrap();
    assert_eq!(node.semantics.role, Role::Checkbox);
    assert!(node.semantics.switch, "announced as a switch");
    assert_eq!(node.semantics.label, "Wi-Fi");
    assert!(node.semantics.focusable);
    assert_eq!(node.checked, Some(false));
    app.send(|s: &mut Toggles| s.on = true);
    app.frame();
    assert_eq!(app.context.node(wifi).unwrap().checked, Some(true));
}

/// The track and the thumb of the one switch drawn, in that order.
fn switch_parts(context: &Context) -> (Rect, Rect) {
    let sized = |size: (f32, f32)| -> Vec<Rect> {
        context
            .scene()
            .primitives
            .iter()
            .filter_map(|primitive| match primitive {
                Primitive::Quad { rect, .. } if (rect.width, rect.height) == size => Some(*rect),
                _ => None,
            })
            .collect()
    };
    let (track, thumb) = (sized((40.0, 22.0)), sized((16.0, 16.0)));
    assert_eq!((thumb.len(), track.len()), (1, 1), "one switch is drawn");
    (track[0], thumb[0])
}

fn one_switch(ui: &mut Ui<'_>, on: bool) {
    ui.keyed("wifi", |ui| ui.switch("Wi-Fi", on, |_| ()));
}

fn label_rect(context: &Context, label: &str) -> Rect {
    context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Text { rect, text, .. } | Primitive::StyledText { rect, text, .. }
                if text == label =>
            {
                Some(*rect)
            }
            _ => None,
        })
        .expect("the label is drawn")
}

#[test]
fn a_switch_puts_its_thumb_at_the_start_when_off_and_the_end_when_on() {
    let mut context = Context::new();
    frame_at(&mut context, 0, |ui| one_switch(ui, false));
    let (track, thumb) = switch_parts(&context);
    assert_eq!(thumb.x, track.x + 3.0);
    assert_eq!(thumb.y, track.y + 3.0);
    frame_at(&mut context, 1000, |ui| one_switch(ui, true));
    frame_at(&mut context, 2000, |ui| one_switch(ui, true));
    let (track, thumb) = switch_parts(&context);
    assert_eq!(thumb.x + thumb.width, track.x + track.width - 3.0);
    // The pill is the accent when on.
    assert_eq!(quads(&context, context.theme().accent), vec![track]);
}

#[test]
fn a_switch_thumb_eases_with_the_style_transition_and_only_its_box_is_repainted() {
    let mut context = Context::new();
    frame_at(&mut context, 0, |ui| one_switch(ui, false));
    let node = bounds(&context, &["wifi"]);
    let (_, start) = switch_parts(&context);
    frame_at(&mut context, 1000, |ui| one_switch(ui, true));
    frame_at(&mut context, 1050, |ui| one_switch(ui, true));
    let (track, middle) = switch_parts(&context);
    assert!(
        middle.x > start.x && middle.x + middle.width < track.x + track.width - 3.0,
        "the thumb is on its way: {middle:?}"
    );
    assert!(context.animating());
    assert!(!context.damage_regions().is_empty(), "the thumb moved");
    for region in context.damage_regions() {
        assert!(
            region.x >= node.x - 1.0
                && region.y >= node.y - 1.0
                && region.x + region.width <= node.x + node.width + 1.0
                && region.y + region.height <= node.y + node.height + 1.0,
            "{region:?} is outside the switch {node:?}"
        );
    }
    frame_at(&mut context, 1200, |ui| one_switch(ui, true));
    let (track, end) = switch_parts(&context);
    assert_eq!(end.x + end.width, track.x + track.width - 3.0);
    assert!(!context.animating());
}

#[test]
fn a_switch_without_a_transition_or_with_reduced_motion_jumps() {
    let plain = |ui: &mut Ui<'_>, on: bool| {
        ui.keyed("wifi", |ui| {
            ui.switch(Switch::new("Wi-Fi").style(Style::button()), on, |_| ())
        });
    };
    let mut context = Context::new();
    frame_at(&mut context, 0, |ui| plain(ui, false));
    frame_at(&mut context, 1000, |ui| plain(ui, true));
    let (track, thumb) = switch_parts(&context);
    assert_eq!(thumb.x + thumb.width, track.x + track.width - 3.0);
    assert!(!context.animating());

    let mut context = Context::new();
    context.set_reduced_motion(true);
    frame_at(&mut context, 0, |ui| one_switch(ui, false));
    frame_at(&mut context, 1000, |ui| one_switch(ui, true));
    let (track, thumb) = switch_parts(&context);
    assert_eq!(thumb.x + thumb.width, track.x + track.width - 3.0);
    assert!(!context.animating());
}

#[test]
fn a_switch_that_does_not_change_is_idle_whatever_its_transition() {
    let slow = |ui: &mut Ui<'_>| {
        ui.keyed("wifi", |ui| {
            ui.switch(
                Switch::new("Wi-Fi").style(Style {
                    transition: Some(Box::new(Transition::new(400))),
                    ..Style::button()
                }),
                false,
                |_| (),
            )
        });
    };
    let mut context = Context::new();
    frame_at(&mut context, 0, slow);
    frame_at(&mut context, 100, slow);
    assert!(!context.animating());
    assert!(context.damage_regions().is_empty());
}

#[test]
fn a_switch_is_mirrored_in_right_to_left_text() {
    let mut context = Context::new();
    context.set_direction(Direction::Rtl);
    frame_at(&mut context, 0, |ui| one_switch(ui, false));
    let node = bounds(&context, &["wifi"]);
    let (track, thumb) = switch_parts(&context);
    assert_eq!(
        track.x + track.width,
        node.x + node.width - Style::toggle().padding,
        "the pill is at the start edge, the right"
    );
    assert_eq!(thumb.x + thumb.width, track.x + track.width - 3.0);
    let text = label_rect(&context, "Wi-Fi");
    assert!(
        text.x + text.width <= track.x,
        "the label is beside the pill: {text:?}"
    );
    frame_at(&mut context, 1000, |ui| one_switch(ui, true));
    frame_at(&mut context, 2000, |ui| one_switch(ui, true));
    let (track, thumb) = switch_parts(&context);
    assert_eq!(thumb.x, track.x + 3.0, "on is at the far end, the left");
}

#[test]
fn a_switch_label_is_written_after_the_pill_inside_the_box() {
    let mut context = Context::new();
    frame_at(&mut context, 0, |ui| one_switch(ui, false));
    let node = bounds(&context, &["wifi"]);
    let (track, _) = switch_parts(&context);
    assert_eq!(track.x, node.x + Style::toggle().padding);
    let text = label_rect(&context, "Wi-Fi");
    assert!(text.x >= track.x + track.width, "{text:?} after {track:?}");
    assert!(
        text.x + text.width <= node.x + node.width,
        "the label fits the box"
    );
}

struct Sections {
    open: bool,
    toggles: Vec<bool>,
    resets: u32,
}

fn sections_view(state: &Sections, ui: &mut Ui<'_, Msg<Sections>>) {
    ui.keyed("advanced", |ui| {
        ui.collapsible(
            "Advanced",
            state.open,
            on(|s: &mut Sections, open: bool| {
                s.open = open;
                s.toggles.push(open);
            }),
            |ui| {
                ui.keyed("reset", |ui| {
                    ui.button(Button::new("Reset").on_click(act(|s: &mut Sections| s.resets += 1)))
                });
            },
        );
    });
}

fn sections(open: bool) -> Driven<Sections> {
    Driven::new(
        ROOT,
        Sections {
            open,
            toggles: Vec::new(),
            resets: 0,
        },
        sections_view,
    )
}

const HEADER: [&str; 2] = ["advanced", "$header"];
const RESET: [&str; 3] = ["advanced", "$content", "reset"];

#[test]
fn a_collapsible_declares_its_content_only_while_open() {
    let mut app = sections(false);
    assert!(app.context.find(&HEADER).is_some());
    assert!(app.context.find(&RESET).is_none());
    app.state_mut().open = true;
    app.frame();
    assert!(app.context.find(&RESET).is_some());
    assert!(support::shows(&app.context, "Reset"));
    app.state_mut().open = false;
    app.frame();
    assert!(app.context.find(&RESET).is_none());
    assert!(!support::shows(&app.context, "Reset"));
}

#[test]
fn a_collapsible_header_is_a_button_that_reports_whether_it_is_expanded() {
    let mut app = sections(false);
    let header = app.context.find(&HEADER).unwrap();
    let node = app.context.node(header).unwrap();
    assert_eq!(node.semantics.role, Role::Button);
    assert_eq!(node.semantics.label, "Advanced");
    assert!(node.semantics.focusable);
    assert_eq!(node.expanded, Some(false));
    app.state_mut().open = true;
    app.frame();
    assert_eq!(app.context.node(header).unwrap().expanded, Some(true));
    assert!(support::shows(&app.context, "Advanced"));
}

#[test]
fn clicking_the_header_sends_the_state_it_asks_for_once() {
    let mut app = sections(false);
    click_on(&mut app.context, &HEADER);
    app.frame();
    assert_eq!(app.state().toggles, [true]);
    assert!(app.context.find(&RESET).is_some());
    click_on(&mut app.context, &HEADER);
    app.frame();
    assert_eq!(app.state().toggles, [true, false]);
    assert!(app.context.find(&RESET).is_none());
    app.frame();
    assert_eq!(app.state().toggles.len(), 2);
}

#[test]
fn enter_and_space_toggle_and_the_content_is_reachable_by_tab_only_while_open() {
    let mut app = sections(false);
    press(&mut app.context, Key::Tab);
    assert_eq!(app.context.focused(), app.context.find(&HEADER));
    press(&mut app.context, Key::Space);
    app.frame();
    assert_eq!(app.state().toggles, [true]);
    press(&mut app.context, Key::Tab);
    assert_eq!(app.context.focused(), app.context.find(&RESET));
    press(&mut app.context, Key::Tab);
    assert_eq!(app.context.focused(), app.context.find(&HEADER));
    press(&mut app.context, Key::Enter);
    app.frame();
    assert_eq!(app.state().toggles, [true, false]);
    press(&mut app.context, Key::Tab);
    assert_eq!(app.context.focused(), app.context.find(&HEADER));
}

#[test]
fn right_opens_and_left_closes_and_the_other_arrow_does_nothing() {
    let mut app = sections(false);
    press(&mut app.context, Key::Tab);
    press(&mut app.context, Key::ArrowLeft);
    app.frame();
    assert!(app.state().toggles.is_empty(), "Left on a closed section");
    press(&mut app.context, Key::ArrowRight);
    app.frame();
    assert_eq!(app.state().toggles, [true]);
    press(&mut app.context, Key::ArrowRight);
    app.frame();
    assert_eq!(app.state().toggles, [true], "Right on an open section");
    press(&mut app.context, Key::ArrowLeft);
    app.frame();
    assert_eq!(app.state().toggles, [true, false]);
}

#[test]
fn the_arrows_are_not_mirrored_in_right_to_left_text() {
    let mut app = sections(false);
    app.context.set_direction(Direction::Rtl);
    app.frame();
    press(&mut app.context, Key::Tab);
    press(&mut app.context, Key::ArrowLeft);
    app.frame();
    assert!(app.state().toggles.is_empty());
    press(&mut app.context, Key::ArrowRight);
    app.frame();
    assert_eq!(app.state().toggles, [true]);
    press(&mut app.context, Key::ArrowLeft);
    app.frame();
    assert_eq!(app.state().toggles, [true, false]);
}

fn toolbar_sections_view(state: &Sections, ui: &mut Ui<'_, Msg<Sections>>) {
    ui.keyed("tools", |ui| {
        ui.toolbar(|ui| {
            ui.keyed("advanced", |ui| {
                ui.collapsible(
                    "Advanced",
                    state.open,
                    on(|s: &mut Sections, open: bool| {
                        s.open = open;
                        s.toggles.push(open);
                    }),
                    |ui| ui.label("Body"),
                );
            });
            ui.keyed("after", |ui| ui.button("After"));
        });
    });
}

#[test]
fn in_a_toolbar_the_arrow_a_header_takes_does_not_move_the_focus_and_the_others_do() {
    let mut app = Driven::new(
        ROOT,
        Sections {
            open: false,
            toggles: Vec::new(),
            resets: 0,
        },
        toolbar_sections_view,
    );
    let header = app.context.find(&["tools", "$row", "advanced", "$header"]);
    let after = app.context.find(&["tools", "$row", "after"]);
    assert!(app.context.action(header.unwrap(), Action::Focus));
    press(&mut app.context, Key::ArrowRight);
    app.frame();
    assert_eq!(app.state().toggles, [true], "Right on a closed section");
    assert_eq!(app.context.focused(), header, "the focus stays");
    press(&mut app.context, Key::ArrowRight);
    app.frame();
    assert_eq!(app.state().toggles, [true], "Right on an open section");
    assert_eq!(app.context.focused(), after, "the focus moves on");
    press(&mut app.context, Key::ArrowLeft);
    assert_eq!(app.context.focused(), header, "Left on the next one");
    press(&mut app.context, Key::ArrowLeft);
    app.frame();
    assert_eq!(
        app.state().toggles,
        [true, false],
        "Left on an open section"
    );
    assert_eq!(app.context.focused(), header, "the focus stays");
}

#[test]
fn a_key_held_down_toggles_a_section_as_often_as_it_repeats() {
    let mut app = sections(false);
    press(&mut app.context, Key::Tab);
    for repeat in [false, true, true] {
        app.context.event(Event::KeyDown {
            key: Key::ArrowRight,
            modifiers: Modifiers::default(),
            repeat,
        });
    }
    app.frame();
    assert_eq!(app.state().toggles, [true, true, true]);
}

#[test]
fn assistive_technology_expands_and_collapses_only_when_that_changes_something() {
    let mut app = sections(false);
    let header = app.context.find(&HEADER).unwrap();
    assert!(!app.context.action(header, Action::Collapse));
    assert!(app.context.action(header, Action::Expand));
    app.frame();
    assert!(!app.context.action(header, Action::Expand));
    assert!(app.context.action(header, Action::Collapse));
    app.frame();
    assert_eq!(app.state().toggles, [true, false]);
    assert!(app.context.action(header, Action::Activate));
    app.frame();
    assert_eq!(app.state().toggles, [true, false, true]);
}

#[test]
fn a_disabled_collapsible_cannot_be_toggled_and_disables_what_it_shows() {
    let mut app = Driven::new(
        ROOT,
        Sections {
            open: true,
            toggles: Vec::new(),
            resets: 0,
        },
        |state, ui| ui.enabled(false, |ui| sections_view(state, ui)),
    );
    let header = app.context.find(&HEADER).unwrap();
    let node = app.context.node(header).unwrap();
    assert!(node.semantics.disabled);
    assert!(!node.semantics.focusable);
    assert!(!app.context.action(header, Action::Collapse));
    click_on(&mut app.context, &HEADER);
    click_on(&mut app.context, &RESET);
    app.frame();
    assert!(app.state().toggles.is_empty());
    assert_eq!(app.state().resets, 0);
}

#[test]
fn the_content_keeps_working_while_the_section_is_open() {
    let mut app = sections(true);
    click_on(&mut app.context, &RESET);
    app.frame();
    assert_eq!(app.state().resets, 1);
}

/// The points of the chevron the header draws.
fn chevron(context: &Context) -> Vec<Point> {
    let paths: Vec<_> = context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Path { path, .. } => Some(path.segments().to_vec()),
            _ => None,
        })
        .collect();
    assert_eq!(paths.len(), 1, "one chevron is drawn");
    paths[0]
        .iter()
        .filter_map(|segment| match segment {
            Segment::Move(point) | Segment::Line(point) => Some(*point),
            _ => None,
        })
        .collect()
}

#[test]
fn the_chevron_points_along_the_line_when_closed_and_down_when_open() {
    let mut app = sections(false);
    let header = bounds(&app.context, &HEADER);
    let closed = chevron(&app.context);
    assert_eq!(closed.len(), 3);
    assert!(closed[1].x > closed[0].x, "the tip is toward the end");
    assert_eq!(closed[0].y + closed[2].y, closed[1].y * 2.0);
    assert!(closed.iter().all(|point| point.x < header.x + 20.0));
    app.state_mut().open = true;
    app.frame();
    let open = chevron(&app.context);
    assert!(open[1].y > open[0].y, "the tip is down");
    assert_eq!(open[0].x + open[2].x, open[1].x * 2.0);
}

#[test]
fn the_chevron_and_the_label_swap_sides_in_right_to_left_text() {
    let mut app = sections(false);
    app.context.set_direction(Direction::Rtl);
    app.frame();
    let header = bounds(&app.context, &HEADER);
    let closed = chevron(&app.context);
    assert!(
        closed[1].x < closed[0].x,
        "the tip is toward the end, the left"
    );
    assert!(
        closed
            .iter()
            .all(|point| point.x > header.x + header.width - 20.0)
    );
    let text = label_rect(&app.context, "Advanced");
    assert!(
        text.x + text.width <= header.x + header.width - 20.0,
        "the label is beside the chevron: {text:?}"
    );
}

#[test]
fn hovering_the_header_paints_a_background_and_a_header_style_replaces_the_default() {
    let mut app = sections(false);
    assert!(quads(&app.context, app.context.theme().control_hover).is_empty());
    let at = center(&app.context, &HEADER);
    app.context.event(Event::pointer_moved(at));
    app.frame();
    let header = bounds(&app.context, &HEADER);
    assert_eq!(
        quads(&app.context, app.context.theme().control_hover),
        [header]
    );

    let mut context = Context::new();
    frame_at(&mut context, 0, |ui| {
        ui.keyed("advanced", |ui| {
            ui.collapsible(
                Collapsible::new("Advanced").style(Style {
                    width: Length::Px(300.0),
                    padding: 20.0,
                    ..Style::default()
                }),
                false,
                |_| (),
                |_| (),
            );
        });
    });
    let header = bounds(&context, &HEADER);
    assert_eq!(header.width, 300.0);
}

struct Links {
    opened: u32,
}

fn links_view(_: &Links, ui: &mut Ui<'_, Msg<Links>>) {
    ui.keyed("page", |ui| links_column(ui));
}

fn links_column(ui: &mut Ui<'_, Msg<Links>>) {
    ui.column(Style::default().gap(12.0), |ui| {
        ui.keyed("docs", |ui| {
            ui.link(Link::new("Documentation").on_click(act(|s: &mut Links| s.opened += 1)))
        });
        ui.enabled(false, |ui| {
            ui.keyed("locked", |ui| {
                ui.link(Link::new("Locked").on_click(act(|s: &mut Links| s.opened += 100)))
            });
        });
        ui.keyed("off", |ui| {
            ui.link(
                Link::new("Off")
                    .enabled(false)
                    .on_click(act(|s: &mut Links| s.opened += 1000)),
            )
        });
        ui.keyed("quiet", |ui| ui.link("No message"));
    });
}

fn links() -> Driven<Links> {
    Driven::new(ROOT, Links { opened: 0 }, links_view)
}

#[test]
fn a_link_sends_its_message_for_a_click_and_for_assistive_technology() {
    let mut app = links();
    click_on(&mut app.context, &["page", "docs"]);
    app.frame();
    assert_eq!(app.state().opened, 1);
    let docs = app.context.find(&["page", "docs"]).unwrap();
    assert!(app.context.action(docs, Action::Activate));
    app.frame();
    assert_eq!(app.state().opened, 2);
    app.frame();
    assert_eq!(app.state().opened, 2, "one message per activation");
}

#[test]
fn enter_activates_a_focused_link_and_space_does_not() {
    let mut app = links();
    press(&mut app.context, Key::Tab);
    assert_eq!(app.context.focused(), app.context.find(&["page", "docs"]));
    press(&mut app.context, Key::Space);
    app.frame();
    assert_eq!(app.state().opened, 0);
    press(&mut app.context, Key::Enter);
    app.frame();
    assert_eq!(app.state().opened, 1);
}

#[test]
fn a_disabled_link_cannot_be_focused_or_activated_and_says_so() {
    let mut app = links();
    for name in ["locked", "off"] {
        let id = app.context.find(&["page", name]).unwrap();
        assert!(!app.context.action(id, Action::Activate));
        click_on(&mut app.context, &["page", name]);
        let node = app.context.node(id).unwrap();
        assert!(node.semantics.disabled, "{name}");
        assert!(!node.semantics.focusable, "{name}");
    }
    press(&mut app.context, Key::Tab);
    press(&mut app.context, Key::Tab);
    assert_eq!(
        app.context.focused(),
        app.context.find(&["page", "quiet"]),
        "Tab skips the disabled links"
    );
    app.frame();
    assert_eq!(app.state().opened, 0);
}

#[test]
fn a_link_is_a_link_with_a_name_and_takes_the_keyboard_and_the_pointing_hand() {
    let app = links();
    let docs = app.context.find(&["page", "docs"]).unwrap();
    let node = app.context.node(docs).unwrap();
    assert_eq!(node.semantics.role, Role::Link);
    assert_eq!(node.semantics.label, "Documentation");
    // The window shows the pointing hand over a link, and not over a disabled one.
    assert!(node.semantics.focusable);
    assert!(!node.semantics.disabled);
    assert_eq!(app.context.cursor(docs), Cursor::Pointer);
    let off = app.context.find(&["page", "off"]).unwrap();
    assert_eq!(app.context.cursor(off), Cursor::Default);
    // Without a message it is still a link: the application may only listen.
    let quiet = app.context.find(&["page", "quiet"]).unwrap();
    assert_eq!(app.context.node(quiet).unwrap().semantics.role, Role::Link);
    assert_eq!(app.context.cursor(quiet), Cursor::Pointer);
}

/// The color and the font size of the text drawn for `label`.
fn text_style(context: &Context, label: &str) -> (Color, f32) {
    context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Text {
                text,
                color,
                font_size,
                ..
            } if text == label => Some((*color, *font_size)),
            Primitive::StyledText {
                text, color, style, ..
            } if text == label => Some((*color, style.font_size)),
            _ => None,
        })
        .expect("the text is drawn")
}

/// The one-pixel rule drawn in `color`, which is how a link is underlined.
fn rule(context: &Context, color: Color) -> Rect {
    let rules: Vec<Rect> = quads(context, color)
        .into_iter()
        .filter(|rect| rect.height == 1.0)
        .collect();
    assert_eq!(rules.len(), 1, "one underline is drawn: {rules:?}");
    rules[0]
}

fn one_link(ui: &mut Ui<'_>, style: Option<Style>) {
    ui.keyed("docs", |ui| {
        let link = Link::new("Documentation");
        ui.link(match style {
            Some(style) => link.style(style),
            None => link,
        })
    });
}

#[test]
fn a_link_is_underlined_text_in_the_accent_color() {
    let mut context = Context::new();
    frame_at(&mut context, 0, |ui| one_link(ui, None));
    let accent = context.theme().accent;
    let (color, font_size) = text_style(&context, "Documentation");
    assert_eq!(color, accent);
    let text = label_rect(&context, "Documentation");
    let line = rule(&context, accent);
    let width = "Documentation".chars().count() as f32 * font_size * 0.6;
    assert_eq!(line.x, text.x);
    assert_eq!(line.width, width, "the rule is as wide as the text");
    assert!(
        line.y > text.y && line.y < text.y + text.height,
        "{line:?} is under the text {text:?}"
    );
    let node = bounds(&context, &["docs"]);
    assert!(
        line.x >= node.x && line.x + line.width <= node.x + node.width,
        "the underline stays inside the link's box {node:?}"
    );
}

#[test]
fn a_link_style_may_choose_the_color_and_never_wraps() {
    let mut context = Context::new();
    let green = Color::rgb(30, 160, 60);
    frame_at(&mut context, 0, |ui| {
        one_link(
            ui,
            Some(Style {
                foreground: Some(green),
                width: Length::Px(60.0),
                text_overflow: TextOverflow::Clip,
                ..Style::default()
            }),
        );
    });
    assert_eq!(text_style(&context, "Documentation").0, green);
    // In a box this narrow a wrapped text would take several lines.
    let mut plain = Context::new();
    frame_at(&mut plain, 0, |ui| one_link(ui, None));
    assert_eq!(
        label_rect(&context, "Documentation").height,
        label_rect(&plain, "Documentation").height,
        "one line"
    );
    let line = rule(&context, green);
    assert!(
        line.x + line.width <= bounds(&context, &["docs"]).x + 60.0,
        "{line:?} is cut to the box"
    );
    assert!(quads(&context, context.theme().accent).is_empty());
}

#[test]
fn a_disabled_link_is_dimmed_with_its_underline() {
    let mut context = Context::new();
    frame_at(&mut context, 0, |ui| {
        ui.keyed("off", |ui| ui.link(Link::new("Off").enabled(false)));
    });
    let dim = context.theme().text_disabled;
    assert_eq!(text_style(&context, "Off").0, dim);
    rule(&context, dim);
    assert!(quads(&context, context.theme().accent).is_empty());
}

#[test]
fn a_link_in_right_to_left_text_is_underlined_where_its_text_is_at_the_end_edge() {
    let mut context = Context::new();
    context.set_direction(Direction::Rtl);
    frame_at(&mut context, 0, |ui| {
        ui.keyed("page", |ui| {
            ui.column(Style::default().width(Length::Px(300.0)), |ui| {
                ui.keyed("docs", |ui| {
                    ui.link(Link::new("Documentation").style(Style {
                        width: Length::Px(200.0),
                        padding: 3.0,
                        ..Style::default()
                    }));
                });
            });
        });
    });
    let (_, font_size) = text_style(&context, "Documentation");
    let node = bounds(&context, &["page", "docs"]);
    let text = label_rect(&context, "Documentation");
    let line = rule(&context, context.theme().accent);
    let width = "Documentation".chars().count() as f32 * font_size * 0.6;
    assert_eq!(line.width, width);
    assert_eq!(line.x, text.x, "under the text");
    assert_eq!(
        line.x + line.width,
        node.x + node.width - 3.0,
        "the text ends at the end edge, the right"
    );
}

#[test]
fn a_slider_is_280_by_64_unless_its_builder_has_a_style() {
    let mut context = Context::new();
    frame_at(&mut context, 0, |ui| {
        ui.keyed("page", |ui| {
            ui.column(Style::default(), |ui| {
                ui.keyed("default", |ui| {
                    ui.slider("Volume", 5.0, 0.0..=10.0, 1.0, |_| ());
                });
                ui.keyed("named", |ui| {
                    ui.slider_with("Volume", 5.0, 0.0..=10.0, 1.0, |_| ());
                });
                ui.keyed("styled", |ui| {
                    ui.slider_with(
                        Slider::new("Volume").style(Style {
                            width: Length::Px(120.0),
                            height: Length::Px(40.0),
                            ..Style::button()
                        }),
                        5.0,
                        0.0..=10.0,
                        1.0,
                        |_| (),
                    );
                });
            });
        });
    });
    let size = |name| {
        let slider = bounds(&context, &["page", name]);
        (slider.width, slider.height)
    };
    assert_eq!(size("default"), (280.0, 64.0));
    assert_eq!(size("named"), (280.0, 64.0));
    assert_eq!(size("styled"), (120.0, 40.0));
}

struct Prices {
    low: f64,
    high: f64,
    changes: Vec<(f64, f64)>,
}

fn price_slider(state: &Prices, ui: &mut Ui<'_, Msg<Prices>>) {
    ui.keyed("price", |ui| {
        ui.range_slider(
            "Price",
            state.low..=state.high,
            0.0..=100.0,
            10.0,
            on(|s: &mut Prices, range: RangeInclusive<f64>| {
                (s.low, s.high) = (*range.start(), *range.end());
                s.changes.push((s.low, s.high));
            }),
        );
    });
}

fn prices(low: f64, high: f64) -> Driven<Prices> {
    Driven::new(
        ROOT,
        Prices {
            low,
            high,
            changes: Vec::new(),
        },
        price_slider,
    )
}

const MINIMUM: [&str; 2] = ["price", "$minimum"];
const MAXIMUM: [&str; 2] = ["price", "$maximum"];

/// Where the thumb for `fraction` of the range is, in a box that runs left to right.
fn along(context: &Context, fraction: f32) -> Point {
    let bounds = bounds(context, &["price"]);
    Point {
        x: bounds.x + 12.0 + 256.0 * fraction,
        y: bounds.y + 49.0,
    }
}

fn press_at(app: &mut Driven<Prices>, fraction: f32) {
    let at = along(&app.context, fraction);
    click(&mut app.context, at);
    app.frame();
}

fn pressed(app: &Driven<Prices>) -> (f64, f64) {
    (app.state().low, app.state().high)
}

#[test]
fn a_range_slider_is_two_sliders_named_after_the_label_with_their_own_values() {
    let app = prices(20.0, 80.0);
    let node = |path: &[&str]| app.context.node(app.context.find(path).unwrap()).unwrap();
    let (low, high) = (node(&MINIMUM), node(&MAXIMUM));
    for (thumb, label) in [(&low, "Price minimum"), (&high, "Price maximum")] {
        assert_eq!(thumb.semantics.role, Role::Slider);
        assert_eq!(thumb.semantics.label, label);
        assert!(thumb.semantics.focusable && !thumb.semantics.disabled);
    }
    // Each can go as far as the other: that is what its range is.
    let numeric = |n: Option<glassmere_core::NumericValue>| {
        n.map(|n| (n.value, n.min, n.max, n.step)).unwrap()
    };
    assert_eq!(numeric(low.numeric), (20.0, 0.0, 80.0, 10.0));
    assert_eq!(numeric(high.numeric), (80.0, 20.0, 100.0, 10.0));
    let group = node(&["price"]);
    assert_eq!(group.semantics.role, Role::Group);
    assert_eq!(group.semantics.label, "Price");
    assert!(!group.semantics.focusable);
    assert!(support::shows(&app.context, "Price: 20 \u{2013} 80"));
}

#[test]
fn a_value_outside_the_range_or_in_the_wrong_order_is_shown_clamped_and_ordered() {
    let app = prices(90.0, 10.0);
    let value = |path: &[&str]| {
        app.context
            .node(app.context.find(path).unwrap())
            .unwrap()
            .numeric
            .unwrap()
            .value
    };
    assert_eq!((value(&MINIMUM), value(&MAXIMUM)), (10.0, 90.0));
    let app = prices(-5.0, 500.0);
    let value = |path: &[&str]| {
        app.context
            .node(app.context.find(path).unwrap())
            .unwrap()
            .numeric
            .unwrap()
            .value
    };
    assert_eq!((value(&MINIMUM), value(&MAXIMUM)), (0.0, 100.0));
}

#[test]
fn each_thumb_takes_the_keyboard_in_turn_and_sends_the_whole_range() {
    let mut app = prices(20.0, 80.0);
    press(&mut app.context, Key::Tab);
    assert_eq!(app.context.focused(), app.context.find(&MINIMUM));
    press(&mut app.context, Key::ArrowRight);
    app.frame();
    assert_eq!(pressed(&app), (30.0, 80.0));
    press(&mut app.context, Key::Tab);
    assert_eq!(app.context.focused(), app.context.find(&MAXIMUM));
    press(&mut app.context, Key::ArrowLeft);
    app.frame();
    assert_eq!(pressed(&app), (30.0, 70.0));
    press(&mut app.context, Key::End);
    app.frame();
    assert_eq!(pressed(&app), (30.0, 100.0));
    press(&mut app.context, Key::PageDown);
    app.frame();
    assert_eq!(pressed(&app), (30.0, 30.0), "as low as the other thumb");
    assert_eq!(
        app.state().changes,
        [(30.0, 80.0), (30.0, 70.0), (30.0, 100.0), (30.0, 30.0)]
    );
}

struct Level {
    volume: f64,
}

/// A slider at the top of a page taller than the window.
fn level_page(state: &Level, ui: &mut Ui<'_, Msg<Level>>) {
    let page = Style {
        width: Length::Percent(1.0),
        height: Length::Percent(1.0),
        ..Style::default()
    };
    ui.keyed("page", |ui| {
        ui.scroll(page, |ui| {
            ui.keyed("volume", |ui| {
                ui.slider(
                    "Volume",
                    state.volume,
                    0.0..=100.0,
                    5.0,
                    on(|s: &mut Level, volume: f64| s.volume = volume),
                );
            });
            ui.container(Style::default().height(Length::Px(900.0)), |_| {});
        });
    });
}

/// What the scene draws in the theme's focus colour.
fn focus_marks(context: &Context) -> usize {
    let focus = context.theme().focus;
    context
        .scene()
        .primitives
        .iter()
        .filter(|primitive| match primitive {
            Primitive::Quad { color, .. } => *color == focus,
            Primitive::Path {
                stroke: Some(stroke),
                ..
            } => stroke.color == focus,
            _ => false,
        })
        .count()
}

/// The wheel steps a slider as it steps a number field: only while the
/// slider has the keyboard and the pointer, so scrolling a page never moves
/// one in passing. Either way the focus ring stays.
#[test]
fn the_wheel_steps_a_focused_slider_under_the_pointer_and_keeps_its_ring() {
    let mut app = Driven::new(ROOT, Level { volume: 50.0 }, level_page);
    let volume = app.context.find(&["page", "volume"]).unwrap();
    let top = bounds(&app.context, &["page", "volume"]).y;
    let over = center(&app.context, &["page", "volume"]);
    app.context.event(Event::pointer_moved(over));
    app.context.event(Event::scroll(0.0, 40.0));
    app.frame();
    assert_eq!(
        app.state().volume,
        50.0,
        "not focused: the wheel scrolls the page"
    );
    assert!(bounds(&app.context, &["page", "volume"]).y < top);

    // Back to the top, and the slider takes the keyboard after the page.
    app.context.event(Event::scroll(0.0, -400.0));
    app.frame();
    assert_eq!(bounds(&app.context, &["page", "volume"]).y, top);
    press(&mut app.context, Key::Tab);
    press(&mut app.context, Key::Tab);
    app.frame();
    assert_eq!(app.context.focused(), Some(volume));
    let ringed = focus_marks(&app.context);
    assert!(ringed > 0, "the ring shows");
    let over = center(&app.context, &["page", "volume"]);
    app.context.event(Event::pointer_moved(over));
    app.context.event(Event::scroll(0.0, -40.0));
    app.frame();
    assert_eq!(app.state().volume, 55.0, "up is a step up");
    app.context.event(Event::scroll(0.0, 40.0));
    app.context.event(Event::scroll(0.0, 40.0));
    app.frame();
    assert_eq!(
        app.state().volume,
        45.0,
        "down is a step down, each notch one"
    );
    assert_eq!(focus_marks(&app.context), ringed, "the ring stays");
    assert_eq!(
        bounds(&app.context, &["page", "volume"]).y,
        top,
        "the page did not scroll"
    );
    // At its end the slider keeps the wheel rather than scroll the page from
    // under the pointer.
    for _ in 0..12 {
        app.context.event(Event::scroll(0.0, 40.0));
    }
    app.frame();
    assert_eq!(app.state().volume, 0.0);
    assert_eq!(bounds(&app.context, &["page", "volume"]).y, top);
    // Off the slider the wheel scrolls the page, and the slider keeps its ring.
    app.context
        .event(Event::pointer_moved(Point { x: 200.0, y: 250.0 }));
    app.context.event(Event::scroll(0.0, 20.0));
    app.frame();
    assert_eq!(app.state().volume, 0.0);
    assert!(bounds(&app.context, &["page", "volume"]).y < top);
    assert_eq!(focus_marks(&app.context), ringed, "the ring stays");
}

#[test]
fn the_wheel_steps_the_focused_thumb_of_a_range_slider_under_the_pointer() {
    let mut app = prices(20.0, 80.0);
    press(&mut app.context, Key::Tab);
    assert_eq!(app.context.focused(), app.context.find(&MINIMUM));
    // The other thumb is on top where the pointer is: the wheel is still
    // the focused one's.
    let over = along(&app.context, 0.5);
    app.context.event(Event::pointer_moved(over));
    app.context.event(Event::scroll(0.0, -40.0));
    app.frame();
    assert_eq!(pressed(&app), (30.0, 80.0));
}

#[test]
fn the_thumbs_never_cross() {
    let mut app = prices(50.0, 60.0);
    press(&mut app.context, Key::Tab);
    press(&mut app.context, Key::PageUp);
    app.frame();
    assert_eq!(pressed(&app), (60.0, 60.0));
    press(&mut app.context, Key::ArrowRight);
    app.frame();
    assert_eq!(app.state().changes, [(60.0, 60.0)], "no further");
    press(&mut app.context, Key::Tab);
    press(&mut app.context, Key::ArrowLeft);
    app.frame();
    assert_eq!(app.state().changes.len(), 1, "the other does not pass it");
    press(&mut app.context, Key::ArrowRight);
    app.frame();
    assert_eq!(pressed(&app), (60.0, 70.0));
}

#[test]
fn a_press_takes_the_nearer_thumb_and_moves_it_to_the_press() {
    let mut app = prices(20.0, 80.0);
    press_at(&mut app, 0.1);
    assert_eq!(pressed(&app), (10.0, 80.0));
    assert_eq!(app.context.focused(), app.context.find(&MINIMUM));
    press_at(&mut app, 0.9);
    assert_eq!(pressed(&app), (10.0, 90.0));
    assert_eq!(app.context.focused(), app.context.find(&MAXIMUM));
    // Beyond the end of the track, still inside the slider, is the end.
    press_at(&mut app, 1.04);
    assert_eq!(pressed(&app), (10.0, 100.0));
    // Between them, the one that is nearer.
    press_at(&mut app, 0.3);
    assert_eq!(pressed(&app), (30.0, 100.0));
}

#[test]
fn halfway_between_the_thumbs_a_press_takes_the_greater_and_on_both_the_one_that_can_move() {
    let mut app = prices(20.0, 80.0);
    press_at(&mut app, 0.5);
    assert_eq!(pressed(&app), (20.0, 50.0));

    let mut app = prices(60.0, 60.0);
    press_at(&mut app, 0.9);
    assert_eq!(pressed(&app), (60.0, 90.0), "right of both: the greater");
    let mut app = prices(60.0, 60.0);
    press_at(&mut app, 0.2);
    assert_eq!(pressed(&app), (20.0, 60.0), "left of both: the lesser");
}

#[test]
fn a_drag_follows_the_pointer_and_stops_at_the_other_thumb() {
    let mut app = prices(20.0, 80.0);
    let (from, to) = (along(&app.context, 0.2), along(&app.context, 0.95));
    app.context.event(Event::pointer_moved(from));
    app.context.event(Event::pointer_down());
    app.context
        .event(Event::pointer_moved(along(&app.context, 0.5)));
    app.frame();
    assert_eq!(pressed(&app), (50.0, 80.0));
    app.context.event(Event::pointer_moved(to));
    app.frame();
    assert_eq!(pressed(&app), (80.0, 80.0));
    app.context.event(Event::pointer_up());
    app.frame();
    assert!(app.state().changes.iter().all(|(low, high)| low <= high));
    assert_eq!(app.state().changes.last(), Some(&(80.0, 80.0)));
    // The drag took the thumb it began on, and keeps it.
    assert_eq!(app.context.focused(), app.context.find(&MINIMUM));
}

#[test]
fn a_drag_repaints_only_the_slider() {
    let mut app = prices(20.0, 80.0);
    let node = bounds(&app.context, &["price"]);
    let from = along(&app.context, 0.2);
    app.context.event(Event::pointer_moved(from));
    app.context.event(Event::pointer_down());
    app.context
        .event(Event::pointer_moved(along(&app.context, 0.5)));
    app.frame();
    let regions = app.context.damage_regions();
    assert!(!regions.is_empty());
    for region in regions {
        assert!(
            region.x >= node.x - 1.0
                && region.y >= node.y - 1.0
                && region.x + region.width <= node.x + node.width + 1.0
                && region.y + region.height <= node.y + node.height + 1.0,
            "{region:?} is outside the slider {node:?}"
        );
    }
}

#[test]
fn a_disabled_range_slider_takes_neither_keys_nor_presses() {
    let mut app = Driven::new(
        ROOT,
        Prices {
            low: 20.0,
            high: 80.0,
            changes: Vec::new(),
        },
        |state, ui| ui.enabled(false, |ui| price_slider(state, ui)),
    );
    for path in [MINIMUM, MAXIMUM] {
        let id = app.context.find(&path).unwrap();
        let node = app.context.node(id).unwrap();
        assert!(node.semantics.disabled && !node.semantics.focusable);
        assert!(!app.context.action(id, Action::Increment));
    }
    press(&mut app.context, Key::Tab);
    assert_eq!(app.context.focused(), None);
    press_at(&mut app, 0.5);
    press_at(&mut app, 0.1);
    assert!(app.state().changes.is_empty());
}

#[test]
fn assistive_technology_steps_and_sets_each_thumb() {
    let mut app = prices(20.0, 80.0);
    let (low, high) = (
        app.context.find(&MINIMUM).unwrap(),
        app.context.find(&MAXIMUM).unwrap(),
    );
    assert!(app.context.action(low, Action::Increment));
    app.frame();
    assert_eq!(pressed(&app), (30.0, 80.0));
    assert!(app.context.action(high, Action::SetNumber(55.0)));
    app.frame();
    assert_eq!(pressed(&app), (30.0, 60.0), "snapped to the step");
    assert!(app.context.action(low, Action::SetNumber(95.0)));
    app.frame();
    assert_eq!(pressed(&app), (60.0, 60.0), "no further than the other");
    assert!(!app.context.action(high, Action::Decrement));
}

/// The centers of the two thumbs, minimum first.
fn thumb_centers(context: &Context) -> Vec<f32> {
    let thumbs = quads(context, context.theme().thumb);
    assert_eq!(thumbs.len(), 2, "two thumbs are drawn");
    thumbs
        .iter()
        .map(|rect| {
            assert_eq!((rect.width, rect.height), (14.0, 14.0));
            rect.x + rect.width / 2.0
        })
        .collect()
}

/// The halos drawn around a focused thumb.
fn rings(context: &Context) -> Vec<Rect> {
    quads(context, context.theme().focus)
        .into_iter()
        .filter(|rect| (rect.width, rect.height) == (18.0, 18.0))
        .collect()
}

#[test]
fn the_track_is_filled_between_the_thumbs_and_the_focused_thumb_has_a_ring() {
    let mut app = prices(20.0, 80.0);
    let node = bounds(&app.context, &["price"]);
    let centers = thumb_centers(&app.context);
    // The track is the 280 px of the box less the inset at both ends: 260 px,
    // and the thumbs are 20% and 80% along it.
    let (inset, run) = (SLIDER_INSET, node.width - 2.0 * SLIDER_INSET);
    assert_eq!(
        centers,
        [node.x + inset + run * 0.2, node.x + inset + run * 0.8]
    );
    let fill: Vec<Rect> = quads(&app.context, app.context.theme().accent)
        .into_iter()
        .filter(|rect| rect.height == 4.0)
        .collect();
    assert_eq!(fill.len(), 1);
    assert!((fill[0].x - centers[0]).abs() < 0.01);
    assert!((fill[0].x + fill[0].width - centers[1]).abs() < 0.01);
    assert!(rings(&app.context).is_empty());
    press(&mut app.context, Key::Tab);
    app.frame();
    let ring = rings(&app.context);
    assert_eq!(ring.len(), 1, "one ring, on the focused thumb");
    assert_eq!(
        ring[0].x + ring[0].width / 2.0,
        thumb_centers(&app.context)[0]
    );
    press(&mut app.context, Key::Tab);
    app.frame();
    let ring = rings(&app.context);
    assert_eq!(ring.len(), 1);
    assert_eq!(
        ring[0].x + ring[0].width / 2.0,
        thumb_centers(&app.context)[1]
    );
}

#[test]
fn in_right_to_left_text_the_minimum_is_at_the_right_and_the_arrows_follow_the_screen() {
    let mut app = prices(20.0, 80.0);
    app.context.set_direction(Direction::Rtl);
    app.frame();
    let node = bounds(&app.context, &["price"]);
    let centers = thumb_centers(&app.context);
    let (inset, run) = (SLIDER_INSET, node.width - 2.0 * SLIDER_INSET);
    assert_eq!(
        centers,
        [node.x + inset + run * 0.8, node.x + inset + run * 0.2]
    );
    let fill: Vec<Rect> = quads(&app.context, app.context.theme().accent)
        .into_iter()
        .filter(|rect| rect.height == 4.0)
        .collect();
    assert_eq!(fill.len(), 1);
    assert!((fill[0].x - centers[1]).abs() < 0.01);
    assert!((fill[0].x + fill[0].width - centers[0]).abs() < 0.01);
    press(&mut app.context, Key::Tab);
    press(&mut app.context, Key::ArrowLeft);
    app.frame();
    assert_eq!(pressed(&app), (30.0, 80.0), "Left goes toward the greater");
    // A press near the right edge is near the minimum.
    let at = Point {
        x: node.x + node.width - 14.0,
        y: node.y + 49.0,
    };
    click(&mut app.context, at);
    app.frame();
    assert_eq!(pressed(&app), (0.0, 80.0));
}

/// A context where a misuse is `panics`, which is what a debug build does, or
/// is reported and left out, which is what a release build does.
fn context_where_misuse_panics(panics: bool) -> Context {
    let mut context = Context::new();
    context.set_misuse_panics(panics);
    context
}

#[test]
#[should_panic(
    expected = "range_slider requires finite ordered bounds and a positive step (min 0, max 10, step 0)"
)]
fn a_range_slider_without_a_step_panics_where_misuse_panics() {
    frame_at(&mut context_where_misuse_panics(true), 0, |ui| {
        ui.range_slider("Price", 1.0..=2.0, 0.0..=10.0, 0.0, |_| ());
    });
}

#[test]
fn a_range_slider_without_a_step_is_misuse() {
    let mut context = context_where_misuse_panics(false);
    frame_at(&mut context, 0, |ui| {
        ui.range_slider("Price", 1.0..=2.0, 0.0..=10.0, 0.0, |_| ());
    });
    assert!(misuse_reported(&context, "(min 0, max 10, step 0)"));
}

#[test]
#[should_panic(expected = "range_slider requires")]
fn a_range_slider_over_an_empty_range_panics_where_misuse_panics() {
    frame_at(&mut context_where_misuse_panics(true), 0, |ui| {
        ui.range_slider("Price", 5.0..=5.0, 5.0..=5.0, 1.0, |_| ());
    });
}

#[test]
fn a_range_slider_over_an_empty_range_is_misuse() {
    let mut context = context_where_misuse_panics(false);
    frame_at(&mut context, 0, |ui| {
        ui.range_slider("Price", 5.0..=5.0, 5.0..=5.0, 1.0, |_| ());
    });
    assert!(misuse_reported(&context, "range_slider requires"));
}

#[test]
#[should_panic(
    expected = "slider requires finite ordered bounds and a positive step (min 1, max 1, step 0.1)"
)]
fn a_slider_over_an_empty_range_panics_where_misuse_panics() {
    frame_at(&mut context_where_misuse_panics(true), 0, |ui| {
        ui.slider("Volume", 0.0, 1.0..=1.0, 0.1, |_| ());
    });
}

#[test]
fn a_slider_over_an_empty_range_is_misuse() {
    let mut context = context_where_misuse_panics(false);
    frame_at(&mut context, 0, |ui| {
        ui.slider("Volume", 0.0, 1.0..=1.0, 0.1, |_| ());
    });
    assert!(misuse_reported(&context, "(min 1, max 1, step 0.1)"));
}

#[test]
#[should_panic(expected = "(min NaN, max 10, step 1)")]
fn a_slider_with_a_nan_bound_names_it_in_the_panic() {
    frame_at(&mut context_where_misuse_panics(true), 0, |ui| {
        ui.slider("Volume", 0.0, f64::NAN..=10.0, 1.0, |_| ());
    });
}

#[test]
fn a_slider_with_a_nan_bound_names_it_in_the_misuse() {
    let mut context = context_where_misuse_panics(false);
    frame_at(&mut context, 0, |ui| {
        ui.slider("Volume", 0.0, f64::NAN..=10.0, 1.0, |_| ());
    });
    assert!(misuse_reported(&context, "(min NaN, max 10, step 1)"));
}

const ORDER: &str = "Order 4711 shipped";
const LONG: &str = "alpha beta gamma delta epsilon";

fn notes(ui: &mut Ui<'_>) {
    ui.keyed("page", |ui| {
        ui.column(Style::default().gap(12.0), |ui| {
            ui.keyed("order", |ui| ui.label(Label::new(ORDER).selectable()));
            ui.keyed("plain", |ui| ui.label("Not selectable"));
            ui.keyed("long", |ui| {
                ui.label(
                    Label::new(LONG).selectable().style(
                        Style::default()
                            .width(Length::Px(120.0))
                            .wrap(TextWrap::Word),
                    ),
                );
            });
            ui.enabled(false, |ui| {
                ui.keyed("off", |ui| ui.label(Label::new("Unavailable").selectable()));
            });
        });
    });
}

fn shown_notes() -> Context {
    let mut context = Context::new();
    frame_at(&mut context, 0, notes);
    context
}

/// Where the character at `column` of line `line` of `label` starts, nudged
/// into it: the middle of the line's height, and just inside its left edge.
fn glyph(context: &Context, label: &str, line: usize, column: usize) -> Point {
    let rect = label_rect(context, label);
    let (_, size) = text_style(context, label);
    Point {
        x: rect.x + column as f32 * size * 0.6 + 1.0,
        y: rect.y + (line as f32 + 0.5) * size * 1.4,
    }
}

fn drag(context: &mut Context, from: Point, to: Point) {
    context.event(Event::pointer_moved(from));
    context.event(Event::pointer_down());
    context.event(Event::pointer_moved(to));
    context.event(Event::pointer_up());
}

fn drag_over(context: &mut Context, label: &str, from: (usize, usize), to: (usize, usize)) {
    let (from, to) = (
        glyph(context, label, from.0, from.1),
        glyph(context, label, to.0, to.1),
    );
    drag(context, from, to);
}

fn click_glyph(context: &mut Context, label: &str, line: usize, column: usize) {
    let at = glyph(context, label, line, column);
    click(context, at);
}

/// A click at the clock `milliseconds`. Two presses on one spot less than
/// 400 ms apart are a double click, and the clock of a test stands still
/// unless it is set.
fn click_at(context: &mut Context, at: Point, milliseconds: u64) {
    context.set_now(Duration::from_millis(milliseconds));
    click(context, at);
}

fn click_glyph_at(
    context: &mut Context,
    label: &str,
    line: usize,
    column: usize,
    milliseconds: u64,
) {
    let at = glyph(context, label, line, column);
    click_at(context, at, milliseconds);
}

/// Two clicks on one spot, a tenth of a second apart.
fn double_click(context: &mut Context, at: Point, milliseconds: u64) {
    click_at(context, at, milliseconds);
    click_at(context, at, milliseconds + 100);
}

fn double_click_glyph(
    context: &mut Context,
    label: &str,
    line: usize,
    column: usize,
    milliseconds: u64,
) {
    let at = glyph(context, label, line, column);
    double_click(context, at, milliseconds);
}

fn press_with_shift(context: &mut Context, key: Key) {
    context.event(Event::KeyDown {
        key,
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
        repeat: false,
    });
    context.event(Event::KeyUp(key));
}

fn selected(context: &Context) -> Option<String> {
    context.selected_text().map(str::to_owned)
}

#[test]
fn only_a_selectable_label_takes_focus_and_keeps_its_role() {
    let mut context = shown_notes();
    let node = |name: &str| {
        context
            .node(context.find(&["page", name]).unwrap())
            .unwrap()
    };
    for name in ["order", "plain", "long", "off"] {
        assert_eq!(node(name).semantics.role, Role::Label, "{name}");
    }
    assert!(node("order").semantics.focusable);
    assert_eq!(node("order").semantics.label, ORDER);
    assert!(!node("plain").semantics.focusable);
    assert!(node("off").semantics.disabled && !node("off").semantics.focusable);
    // Tab skips the text that cannot be selected.
    press(&mut context, Key::Tab);
    assert_eq!(context.focused(), context.find(&["page", "order"]));
    press(&mut context, Key::Tab);
    assert_eq!(context.focused(), context.find(&["page", "long"]));
}

#[test]
fn dragging_across_a_selectable_label_selects_that_text_and_it_is_copied() {
    let mut context = shown_notes();
    let (from, to) = (glyph(&context, ORDER, 0, 6), glyph(&context, ORDER, 0, 10));
    drag(&mut context, from, to);
    frame_at(&mut context, 1, notes);
    assert_eq!(context.focused(), context.find(&["page", "order"]));
    assert_eq!(selected(&context).as_deref(), Some("4711"));
    // The selection is drawn behind the text, as one rectangle.
    let (_, size) = text_style(&context, ORDER);
    let highlight = quads(&context, context.theme().highlight);
    let width: f32 = highlight.iter().map(|rect| rect.width).sum();
    assert_eq!(highlight.len(), 1);
    assert!((width - 4.0 * size * 0.6).abs() < 0.01, "{highlight:?}");
    // Dragging back past the anchor reverses it.
    drag(&mut context, to, from);
    assert_eq!(selected(&context).as_deref(), Some("4711"));
    // Text that cannot be selected stays as it is.
    drag_over(&mut context, "Not selectable", (0, 2), (0, 6));
    assert_eq!(context.focused(), None);
    assert_eq!(selected(&context), None);
}

#[test]
fn a_press_selects_nothing_and_a_shifted_press_extends_the_selection() {
    let mut context = shown_notes();
    let start = glyph(&context, ORDER, 0, 6);
    click(&mut context, start);
    assert_eq!(selected(&context).as_deref(), Some(""));
    context.event(Event::pointer_moved(glyph(&context, ORDER, 0, 10)));
    context.event(shift_down());
    context.event(Event::pointer_up());
    assert_eq!(selected(&context).as_deref(), Some("4711"));
}

#[test]
fn the_keyboard_selects_with_shift_and_arrows_home_end_and_select_all() {
    let mut context = shown_notes();
    press(&mut context, Key::Tab);
    for _ in 0..3 {
        press_with_shift(&mut context, Key::ArrowRight);
    }
    assert_eq!(selected(&context).as_deref(), Some("Ord"));
    press_with_shift(&mut context, Key::End);
    assert_eq!(selected(&context).as_deref(), Some(ORDER));
    press(&mut context, Key::Home);
    assert_eq!(selected(&context).as_deref(), Some(""));
    press(&mut context, Key::ArrowRight);
    press_with_shift(&mut context, Key::ArrowRight);
    assert_eq!(selected(&context).as_deref(), Some("r"));
    context.event(Event::Text(TextEdit::SelectAll));
    assert_eq!(selected(&context).as_deref(), Some(ORDER));
}

#[test]
fn a_selectable_label_is_never_edited_and_never_asks_for_text() {
    let mut context = shown_notes();
    press(&mut context, Key::Tab);
    context.event(Event::Text(TextEdit::SelectAll));
    for edit in [
        TextEdit::Insert("x".into()),
        TextEdit::Commit("x".into()),
        TextEdit::Backspace { word: false },
        TextEdit::Delete { word: true },
        TextEdit::Undo,
        TextEdit::Redo,
        TextEdit::Preedit {
            text: "x".into(),
            selection: None,
        },
    ] {
        assert!(
            !context.event(Event::Text(edit.clone())),
            "{edit:?} changed a label"
        );
    }
    for key in [Key::Backspace, Key::Delete, Key::Enter, Key::Escape] {
        press(&mut context, key);
    }
    let order = context.find(&["page", "order"]).unwrap();
    assert!(!context.action(order, Action::SetText("changed".into())));
    frame_at(&mut context, 1, notes);
    assert_eq!(selected(&context).as_deref(), Some(ORDER));
    assert_eq!(context.node(order).unwrap().semantics.label, ORDER);
    // No soft keyboard or input method for it, and shortcuts keep working.
    assert!(!context.accepts_text());
    assert_eq!(context.ime_cursor_rect(), None);
}

#[test]
fn a_selectable_label_has_no_border_and_no_background() {
    let context = shown_notes();
    assert!(quads(&context, context.theme().control).is_empty());
    assert!(quads(&context, context.theme().highlight).is_empty());
    // Nothing but text is drawn, and no border or padding takes room from it.
    assert!(
        !context
            .scene()
            .primitives
            .iter()
            .any(|primitive| matches!(primitive, Primitive::Quad { .. } | Primitive::Path { .. }))
    );
    assert_eq!(
        label_rect(&context, ORDER),
        bounds(&context, &["page", "order"])
    );
}

#[test]
fn a_selection_dims_when_the_focus_leaves_the_label() {
    let mut context = shown_notes();
    let (from, to) = (glyph(&context, ORDER, 0, 0), glyph(&context, ORDER, 0, 5));
    drag(&mut context, from, to);
    frame_at(&mut context, 1, notes);
    assert_eq!(quads(&context, context.theme().highlight).len(), 1);
    press(&mut context, Key::Tab);
    frame_at(&mut context, 2, notes);
    assert!(quads(&context, context.theme().highlight).is_empty());
    assert_eq!(quads(&context, context.theme().selection_inactive).len(), 1);
    // Back at the label, the selection it kept is live again.
    press_with_shift(&mut context, Key::Tab);
    frame_at(&mut context, 3, notes);
    assert_eq!(selected(&context).as_deref(), Some("Order"));
    assert_eq!(quads(&context, context.theme().highlight).len(), 1);
}

#[test]
fn a_disabled_selectable_label_cannot_be_selected_and_is_dimmed() {
    let mut context = shown_notes();
    drag_over(&mut context, "Unavailable", (0, 0), (0, 5));
    assert_eq!(context.focused(), None);
    assert!(quads(&context, context.theme().highlight).is_empty());
    assert_eq!(
        text_style(&context, "Unavailable").0,
        context.theme().text_disabled
    );
}

#[test]
fn a_wrapped_label_selects_across_its_lines_and_home_and_end_follow_them() {
    let mut context = shown_notes();
    // The test font breaks the text every twelve characters.
    drag_over(&mut context, LONG, (0, 4), (2, 3));
    assert_eq!(selected(&context).as_deref(), Some(&LONG[4..27]));
    frame_at(&mut context, 1, notes);
    let mut rows: Vec<f32> = quads(&context, context.theme().highlight)
        .iter()
        .map(|rect| rect.y)
        .collect();
    rows.dedup();
    assert_eq!(rows.len(), 3, "one row of cells for each line");
    // End goes to the end of the line the caret is on, Home to its start.
    click_glyph(&mut context, LONG, 1, 3);
    press_with_shift(&mut context, Key::End);
    assert_eq!(selected(&context).as_deref(), Some(&LONG[15..24]));
    // Two presses on one spot at one clock are a double click.
    context.set_now(Duration::from_millis(1000));
    click_glyph(&mut context, LONG, 1, 3);
    press_with_shift(&mut context, Key::Home);
    assert_eq!(selected(&context).as_deref(), Some(&LONG[12..15]));
}

/// A selectable label of `text`, 120 px wide, that breaks lines every twelve
/// characters in the test font.
fn paragraphs(text: &'static str) -> impl Fn(&mut Ui<'_>) {
    move |ui| {
        ui.keyed("page", |ui| {
            ui.keyed("text", |ui| {
                ui.label(
                    Label::new(text).selectable().style(
                        Style::default()
                            .width(Length::Px(120.0))
                            .wrap(TextWrap::Word),
                    ),
                );
            });
        });
    }
}

fn shown_text(text: &'static str) -> Context {
    let mut context = Context::new();
    frame_at(&mut context, 0, paragraphs(text));
    context
}

/// The distinct rows of the cells the selection is drawn with.
fn highlighted_rows(context: &Context) -> usize {
    let mut rows: Vec<f32> = quads(context, context.theme().highlight)
        .iter()
        .map(|rect| rect.y)
        .collect();
    rows.dedup();
    rows.len()
}

#[test]
fn a_double_click_selects_the_word_under_the_pointer_in_a_selectable_label() {
    let mut context = shown_notes();
    let right_of_the_last_letter = Point {
        x: glyph(&context, ORDER, 0, 4).x + 7.6,
        ..glyph(&context, ORDER, 0, 4)
    };
    let cases = [
        (glyph(&context, ORDER, 0, 8), "4711"),
        (glyph(&context, ORDER, 0, 2), "Order"),
        // A space is a segment of its own.
        (glyph(&context, ORDER, 0, 5), " "),
        // The right half of a word's last letter is on the word, not on the
        // space after it.
        (right_of_the_last_letter, "Order"),
        // The left half of a word's first letter is on the word, not on the
        // space before it.
        (glyph(&context, ORDER, 0, 6), "4711"),
        (glyph(&context, ORDER, 0, 14), "shipped"),
    ];
    for (turn, (at, word)) in cases.into_iter().enumerate() {
        double_click(&mut context, at, turn as u64 * 1000);
        assert_eq!(selected(&context).as_deref(), Some(word), "case {turn}");
    }
    // Select All still takes the whole text after a double click.
    context.event(Event::Text(TextEdit::SelectAll));
    assert_eq!(selected(&context).as_deref(), Some(ORDER));
}

#[test]
fn presses_that_are_not_a_quick_row_on_one_spot_select_nothing() {
    let mut context = shown_notes();
    let word = glyph(&context, ORDER, 0, 8);
    // Too late.
    click_at(&mut context, word, 0);
    click_at(&mut context, word, 500);
    assert_eq!(selected(&context).as_deref(), Some(""));
    // Too far.
    click_at(&mut context, word, 1000);
    click_at(
        &mut context,
        Point {
            x: word.x + 5.0,
            ..word
        },
        1100,
    );
    assert_eq!(selected(&context).as_deref(), Some(""));
    // Something else pressed in between.
    click_at(&mut context, word, 2000);
    let plain = glyph(&context, "Not selectable", 0, 3);
    click_at(&mut context, plain, 2050);
    click_at(&mut context, word, 2100);
    assert_eq!(selected(&context).as_deref(), Some(""));
}

#[test]
fn a_press_on_the_label_next_to_the_one_just_pressed_does_not_follow_it_in_a_row() {
    let mut context = Context::new();
    // The labels meet, so the edges of the two are less than 4 px apart.
    frame_at(&mut context, 0, |ui| {
        ui.keyed("page", |ui| {
            ui.column(Style::default().gap(0.0), |ui| {
                ui.keyed("above", |ui| ui.label(Label::new("alpha").selectable()));
                ui.keyed("below", |ui| ui.label(Label::new("beta").selectable()));
            });
        });
    });
    let above = bounds(&context, &["page", "above"]);
    let below = bounds(&context, &["page", "below"]);
    let bottom_edge = Point {
        x: above.x + 3.0,
        y: above.y + above.height - 1.0,
    };
    let top_edge = Point {
        x: below.x + 3.0,
        y: below.y + 1.0,
    };
    click_at(&mut context, bottom_edge, 0);
    click_at(&mut context, top_edge, 100);
    assert_eq!(selected(&context).as_deref(), Some(""));
    // The next press on that label is the second of its own row.
    click_at(&mut context, top_edge, 200);
    assert_eq!(selected(&context).as_deref(), Some("beta"));
}

#[test]
fn a_triple_click_selects_the_paragraph_without_its_line_break_and_a_fourth_starts_again() {
    const TEXT: &str = "first line\nsecond line is long\nthird";
    let mut context = shown_notes();
    let line = glyph(&context, LONG, 1, 3);
    for milliseconds in [0, 100, 200] {
        click_at(&mut context, line, milliseconds);
    }
    assert_eq!(selected(&context).as_deref(), Some(LONG));
    click_at(&mut context, line, 300);
    assert_eq!(selected(&context).as_deref(), Some(""));

    // A paragraph is the text between line breaks, whatever it wraps to.
    let mut context = shown_text(TEXT);
    let triple = |context: &mut Context, at: Point, start: u64| {
        for step in 0..3 {
            click_at(context, at, start + step * 100);
        }
    };
    // Its visual lines: "first line", "second line ", "is long", "third".
    let second = glyph(&context, TEXT, 2, 1);
    triple(&mut context, second, 0);
    assert_eq!(selected(&context).as_deref(), Some("second line is long"));
    frame_at(&mut context, 1000, paragraphs(TEXT));
    assert_eq!(highlighted_rows(&context), 2);
    let third = glyph(&context, TEXT, 3, 1);
    triple(&mut context, third, 2000);
    assert_eq!(selected(&context).as_deref(), Some("third"));
    // A press right of the end of a line is at the end of that line.
    let past = glyph(&context, TEXT, 0, 11);
    triple(&mut context, past, 3000);
    assert_eq!(selected(&context).as_deref(), Some("first line"));
}

#[test]
fn a_word_that_ends_a_wrapped_line_keeps_the_end_of_the_selection_on_that_line() {
    const TEXT: &str = "aaaaaaaaaaaa bbb";
    let mut context = shown_text(TEXT);
    double_click_glyph(&mut context, TEXT, 0, 3, 0);
    assert_eq!(selected(&context).as_deref(), Some("aaaaaaaaaaaa"));
    // End goes to the end of the line the word is on, which is where the
    // word ends, not to the end of the next one.
    press_with_shift(&mut context, Key::End);
    assert_eq!(selected(&context).as_deref(), Some("aaaaaaaaaaaa"));
}

/// A double click on `at` whose second press is still held, at the clock 100.
fn hold_second_press(context: &mut Context, at: Point) {
    hold_second_press_at(context, at, 0);
}

/// The same, with the first press at the clock `milliseconds`.
fn hold_second_press_at(context: &mut Context, at: Point, milliseconds: u64) {
    click_at(context, at, milliseconds);
    context.set_now(Duration::from_millis(milliseconds + 100));
    context.event(Event::pointer_moved(at));
    context.event(Event::pointer_down());
}

#[test]
fn a_drag_after_a_double_click_keeps_the_word_and_extends_by_character_either_way() {
    let mut context = shown_notes();
    let word = glyph(&context, ORDER, 0, 8);
    hold_second_press(&mut context, word);
    assert_eq!(selected(&context).as_deref(), Some("4711"));
    // After the word: from its start to the character under the pointer.
    context.event(Event::pointer_moved(glyph(&context, ORDER, 0, 15)));
    assert_eq!(selected(&context).as_deref(), Some("4711 ship"));
    // Before the word: from that character to the end of the word.
    context.event(Event::pointer_moved(glyph(&context, ORDER, 0, 2)));
    assert_eq!(selected(&context).as_deref(), Some("der 4711"));
    // Back inside it: the word again.
    context.event(Event::pointer_moved(glyph(&context, ORDER, 0, 7)));
    assert_eq!(selected(&context).as_deref(), Some("4711"));
    context.event(Event::pointer_up());
    assert_eq!(selected(&context).as_deref(), Some("4711"));
}

#[test]
fn a_small_move_while_the_second_press_is_held_keeps_the_whole_word() {
    for (turn, (dx, dy)) in [(0.0, 0.0), (1.0, 0.0), (3.0, 0.0), (-1.0, 1.0)]
        .into_iter()
        .enumerate()
    {
        let mut context = shown_notes();
        let word = glyph(&context, ORDER, 0, 8);
        hold_second_press(&mut context, word);
        context.event(Event::pointer_moved(Point {
            x: word.x + dx,
            y: word.y + dy,
        }));
        assert_eq!(selected(&context).as_deref(), Some("4711"), "case {turn}");
        context.event(Event::pointer_up());
        assert_eq!(selected(&context).as_deref(), Some("4711"), "case {turn}");
    }
}

#[test]
fn a_small_move_while_the_third_press_is_held_keeps_the_whole_paragraph() {
    const TEXT: &str = "first line\nsecond line is long\nthird";
    for (turn, dx) in [0.0, 1.0, 3.0].into_iter().enumerate() {
        let mut context = shown_text(TEXT);
        let at = glyph(&context, TEXT, 2, 1);
        click_at(&mut context, at, 0);
        click_at(&mut context, at, 100);
        context.set_now(Duration::from_millis(200));
        context.event(Event::pointer_moved(at));
        context.event(Event::pointer_down());
        context.event(Event::pointer_moved(Point { x: at.x + dx, ..at }));
        assert_eq!(
            selected(&context).as_deref(),
            Some("second line is long"),
            "case {turn}"
        );
        context.event(Event::pointer_up());
        assert_eq!(
            selected(&context).as_deref(),
            Some("second line is long"),
            "case {turn}"
        );
    }
}

#[test]
fn a_drag_held_past_the_end_of_a_label_keeps_the_word_it_started_in() {
    let mut context = shown_notes();
    let rect = label_rect(&context, ORDER);
    let first = glyph(&context, ORDER, 0, 2);
    hold_second_press(&mut context, first);
    context.event(Event::pointer_moved(Point {
        x: rect.x - 60.0,
        y: first.y,
    }));
    assert_eq!(selected(&context).as_deref(), Some("Order"));
    context.event(Event::pointer_up());
    let last = glyph(&context, ORDER, 0, 14);
    hold_second_press_at(&mut context, last, 1000);
    context.event(Event::pointer_moved(Point {
        x: rect.x + rect.width + 60.0,
        y: last.y,
    }));
    assert_eq!(selected(&context).as_deref(), Some("shipped"));
    context.event(Event::pointer_up());
}

#[test]
fn a_new_press_and_drag_after_a_double_click_extends_by_character_from_the_press() {
    let mut context = shown_notes();
    let word = glyph(&context, ORDER, 0, 8);
    hold_second_press(&mut context, word);
    context.event(Event::pointer_up());
    // Too late to be part of the row.
    context.set_now(Duration::from_millis(2000));
    context.event(Event::pointer_moved(glyph(&context, ORDER, 0, 12)));
    context.event(Event::pointer_down());
    context.event(Event::pointer_moved(glyph(&context, ORDER, 0, 14)));
    assert_eq!(selected(&context).as_deref(), Some("hi"));
    context.event(Event::pointer_moved(glyph(&context, ORDER, 0, 11)));
    assert_eq!(selected(&context).as_deref(), Some("s"));
    context.event(Event::pointer_up());
}

#[test]
fn a_press_on_another_label_does_not_inherit_the_word_of_a_double_click() {
    let mut context = shown_notes();
    let word = glyph(&context, ORDER, 0, 8);
    hold_second_press(&mut context, word);
    context.event(Event::pointer_up());
    context.set_now(Duration::from_millis(2000));
    context.event(Event::pointer_moved(glyph(&context, LONG, 0, 1)));
    context.event(Event::pointer_down());
    context.event(Event::pointer_moved(glyph(&context, LONG, 0, 3)));
    assert_eq!(selected(&context).as_deref(), Some("lp"));
    context.event(Event::pointer_up());
}

#[test]
fn a_drag_after_a_triple_click_keeps_the_paragraph_and_extends_by_character_either_way() {
    const TEXT: &str = "first line\nsecond line is long\nthird";
    let mut context = shown_text(TEXT);
    let paragraph = glyph(&context, TEXT, 2, 1);
    click_at(&mut context, paragraph, 0);
    click_at(&mut context, paragraph, 100);
    context.set_now(Duration::from_millis(200));
    context.event(Event::pointer_moved(paragraph));
    context.event(Event::pointer_down());
    assert_eq!(selected(&context).as_deref(), Some("second line is long"));
    // Back into the paragraph above, the end of the second is the anchor.
    context.event(Event::pointer_moved(glyph(&context, TEXT, 0, 3)));
    assert_eq!(
        selected(&context).as_deref(),
        Some("st line\nsecond line is long")
    );
    // And on into the one below.
    context.event(Event::pointer_moved(glyph(&context, TEXT, 3, 2)));
    assert_eq!(
        selected(&context).as_deref(),
        Some("second line is long\nth")
    );
    context.event(Event::pointer_up());
}

#[test]
fn a_shifted_press_in_a_quick_row_extends_the_selection_like_any_other() {
    let mut context = shown_notes();
    let word = glyph(&context, ORDER, 0, 8);
    click_glyph_at(&mut context, ORDER, 0, 2, 0);
    for (turn, milliseconds) in [1000, 1100, 1200].into_iter().enumerate() {
        context.set_now(Duration::from_millis(milliseconds));
        context.event(Event::pointer_moved(word));
        context.event(shift_down());
        assert_eq!(
            selected(&context).as_deref(),
            Some("der 47"),
            "press {turn}"
        );
        context.event(Event::pointer_up());
    }
    // A move while a shifted press of the row is held goes on from the
    // anchor by character.
    context.set_now(Duration::from_millis(1300));
    context.event(Event::pointer_moved(word));
    context.event(shift_down());
    context.event(Event::pointer_moved(glyph(&context, ORDER, 0, 12)));
    assert_eq!(selected(&context).as_deref(), Some("der 4711 s"));
    context.event(Event::pointer_up());
}

#[test]
fn a_shifted_press_after_a_double_click_extends_from_the_anchor_of_the_word() {
    let mut context = shown_notes();
    let word = glyph(&context, ORDER, 0, 8);
    double_click(&mut context, word, 0);
    assert_eq!(selected(&context).as_deref(), Some("4711"));
    let later = glyph(&context, ORDER, 0, 14);
    context.set_now(Duration::from_millis(200));
    context.event(Event::pointer_moved(later));
    context.event(shift_down());
    assert_eq!(selected(&context).as_deref(), Some("4711 shi"));
    // A drag from it extends by character from the same anchor, and nothing
    // of the word that was taken is held.
    context.event(Event::pointer_moved(glyph(&context, ORDER, 0, 8)));
    assert_eq!(selected(&context).as_deref(), Some("47"));
    context.event(Event::pointer_up());
}

#[test]
fn shift_with_up_and_down_moves_between_the_lines_of_a_wrapped_label_keeping_the_column() {
    let mut context = shown_notes();
    click_glyph_at(&mut context, LONG, 0, 8, 0);
    press_with_shift(&mut context, Key::ArrowDown);
    assert_eq!(selected(&context).as_deref(), Some(&LONG[8..20]));
    // The last line has six columns: it ends at the end of the text.
    press_with_shift(&mut context, Key::ArrowDown);
    assert_eq!(selected(&context).as_deref(), Some(&LONG[8..30]));
    // And back on a longer line the column is the first one again.
    press_with_shift(&mut context, Key::ArrowUp);
    assert_eq!(selected(&context).as_deref(), Some(&LONG[8..20]));
    press_with_shift(&mut context, Key::ArrowUp);
    assert_eq!(selected(&context).as_deref(), Some(""));
    // There is no line above the first.
    press_with_shift(&mut context, Key::ArrowUp);
    assert_eq!(selected(&context).as_deref(), Some(""));

    // Home and End still go by line from where it ended up.
    click_glyph_at(&mut context, LONG, 0, 8, 1000);
    press_with_shift(&mut context, Key::ArrowDown);
    press_with_shift(&mut context, Key::End);
    assert_eq!(selected(&context).as_deref(), Some(&LONG[8..24]));
    press_with_shift(&mut context, Key::Home);
    assert_eq!(selected(&context).as_deref(), Some(&LONG[8..12]));

    // Up and Down alone move nothing: a label draws no caret.
    click_glyph_at(&mut context, LONG, 0, 8, 2000);
    press_with_shift(&mut context, Key::ArrowDown);
    press(&mut context, Key::ArrowDown);
    assert_eq!(selected(&context).as_deref(), Some(&LONG[8..20]));
    press(&mut context, Key::ArrowUp);
    assert_eq!(selected(&context).as_deref(), Some(&LONG[8..20]));

    // A label of one line has no other line.
    click_glyph_at(&mut context, ORDER, 0, 3, 3000);
    press_with_shift(&mut context, Key::ArrowDown);
    press_with_shift(&mut context, Key::ArrowUp);
    assert_eq!(selected(&context).as_deref(), Some(""));
}

#[test]
fn shift_with_down_from_the_end_of_a_wrapped_line_goes_to_the_end_of_the_next_one() {
    let mut context = shown_notes();
    // The right half of the last cell of the first line is the end of that
    // line, not the start of the next.
    let last = glyph(&context, LONG, 0, 11);
    click_at(
        &mut context,
        Point {
            x: last.x + 7.6,
            ..last
        },
        0,
    );
    press_with_shift(&mut context, Key::ArrowDown);
    assert_eq!(selected(&context).as_deref(), Some(&LONG[12..24]));
    // The end of the second line is on the second line: one more press goes
    // to the third and not past it.
    press_with_shift(&mut context, Key::ArrowDown);
    assert_eq!(selected(&context).as_deref(), Some(&LONG[12..30]));
}

#[test]
fn shift_with_up_and_down_repaints_the_selection_and_the_semantics() {
    let mut context = shown_notes();
    click_glyph_at(&mut context, LONG, 0, 8, 0);
    frame_at(&mut context, 100, notes);
    assert!(quads(&context, context.theme().highlight).is_empty());
    press_with_shift(&mut context, Key::ArrowDown);
    frame_at(&mut context, 200, notes);
    // Four cells of the first line and eight of the second.
    let (_, size) = text_style(&context, LONG);
    let cells = quads(&context, context.theme().highlight);
    let mut widths: Vec<f32> = cells
        .iter()
        .map(|cell| (cell.width / (size * 0.6)).round())
        .collect();
    widths.sort_by(f32::total_cmp);
    assert_eq!(widths, [4.0, 8.0]);
    assert!(context.stats().dirty.contains(Dirty::ACCESSIBILITY));
    press_with_shift(&mut context, Key::ArrowUp);
    frame_at(&mut context, 300, notes);
    assert!(quads(&context, context.theme().highlight).is_empty());
    assert!(context.stats().dirty.contains(Dirty::ACCESSIBILITY));
}

#[test]
fn shift_with_up_and_down_visits_the_blank_line_between_two_paragraphs() {
    const TEXT: &str = "one\n\nthree";
    let mut context = shown_text(TEXT);
    click_glyph_at(&mut context, TEXT, 0, 2, 0);
    press_with_shift(&mut context, Key::ArrowDown);
    assert_eq!(selected(&context).as_deref(), Some("e\n"));
    press_with_shift(&mut context, Key::ArrowDown);
    assert_eq!(selected(&context).as_deref(), Some("e\n\nth"));
    press_with_shift(&mut context, Key::ArrowUp);
    assert_eq!(selected(&context).as_deref(), Some("e\n"));
    press_with_shift(&mut context, Key::ArrowUp);
    assert_eq!(selected(&context).as_deref(), Some(""));
}

/// A 300 by 140 view of two selectable labels, which fit in it, and a tall
/// spacer.
fn scrolled_notes(ui: &mut Ui<'_>) {
    ui.keyed("view", |ui| {
        ui.scroll(
            Style::default()
                .width(Length::Px(300.0))
                .height(Length::Px(140.0))
                .gap(0.0),
            |ui| {
                ui.keyed("one", |ui| ui.label(Label::new(ORDER).selectable()));
                ui.keyed("long", |ui| {
                    ui.label(
                        Label::new(LONG).selectable().style(
                            Style::default()
                                .width(Length::Px(120.0))
                                .wrap(TextWrap::Word),
                        ),
                    );
                });
                ui.keyed("tall", |ui| {
                    ui.label(
                        Label::new("").style(
                            Style::default()
                                .width(Length::Px(10.0))
                                .height(Length::Px(600.0)),
                        ),
                    );
                });
            },
        );
    });
}

fn scrolled(context: &Context) -> f32 {
    let view = context.find(&["view"]).unwrap();
    context.node(view).unwrap().scroll.unwrap().offset
}

#[test]
fn up_and_down_scroll_the_view_where_the_label_cannot_move_and_shift_selects_where_it_can() {
    let mut context = Context::new();
    frame_at(&mut context, 0, scrolled_notes);
    click_glyph_at(&mut context, LONG, 0, 8, 0);
    assert_eq!(scrolled(&context), 0.0);
    // Without Shift a key scrolls, and the selection stays.
    press(&mut context, Key::ArrowDown);
    assert_eq!(
        (scrolled(&context), selected(&context).as_deref()),
        (40.0, Some(""))
    );
    press(&mut context, Key::ArrowUp);
    assert_eq!(scrolled(&context), 0.0);
    // With it, where there is a line to go to, the selection moves.
    press_with_shift(&mut context, Key::ArrowDown);
    assert_eq!(selected(&context).as_deref(), Some(&LONG[8..20]));
    press_with_shift(&mut context, Key::ArrowDown);
    assert_eq!(selected(&context).as_deref(), Some(&LONG[8..30]));
    assert_eq!(scrolled(&context), 0.0);
    // Below the last line there is nothing to select: the view scrolls.
    press_with_shift(&mut context, Key::ArrowDown);
    assert_eq!(selected(&context).as_deref(), Some(&LONG[8..30]));
    assert_eq!(scrolled(&context), 40.0);
    press(&mut context, Key::ArrowUp);
    assert_eq!(scrolled(&context), 0.0);

    // A label of one line has no line to go to either way.
    frame_at(&mut context, 1000, scrolled_notes);
    click_glyph_at(&mut context, ORDER, 0, 3, 2000);
    press_with_shift(&mut context, Key::ArrowDown);
    assert_eq!(
        (scrolled(&context), selected(&context).as_deref()),
        (40.0, Some(""))
    );
    press_with_shift(&mut context, Key::ArrowUp);
    assert_eq!(scrolled(&context), 0.0);

    // The page keys scroll as they did, with Shift or without, from a line
    // that has others on both sides.
    frame_at(&mut context, 3000, scrolled_notes);
    click_glyph_at(&mut context, LONG, 1, 3, 4000);
    let before = selected(&context);
    press(&mut context, Key::PageDown);
    assert_eq!(
        (scrolled(&context), selected(&context)),
        (126.0, before.clone())
    );
    press(&mut context, Key::PageUp);
    assert_eq!(scrolled(&context), 0.0);
    press_with_shift(&mut context, Key::PageDown);
    assert_eq!(
        (scrolled(&context), selected(&context)),
        (126.0, before.clone())
    );
    press_with_shift(&mut context, Key::PageUp);
    assert_eq!((scrolled(&context), selected(&context)), (0.0, before));
}

#[test]
fn multi_clicks_leave_other_labels_alone() {
    let mut context = shown_notes();
    for (turn, label) in ["Not selectable", "Unavailable"].into_iter().enumerate() {
        let at = glyph(&context, label, 0, 3);
        for step in 0..3 {
            click_at(&mut context, at, turn as u64 * 1000 + step * 100);
            assert_eq!(context.focused(), None, "{label}");
            assert_eq!(selected(&context), None, "{label}");
        }
    }
}

#[test]
fn a_label_changing_its_text_or_its_selectability_keeps_up() {
    let mut context = Context::new();
    let view = |text: &'static str, selectable: bool| {
        move |ui: &mut Ui<'_>| {
            ui.keyed("note", |ui| {
                let label = Label::new(text);
                ui.label(if selectable {
                    label.selectable()
                } else {
                    label
                });
            });
        }
    };
    frame_at(&mut context, 0, view(ORDER, true));
    let note = context.find(&["note"]).unwrap();
    drag_over(&mut context, ORDER, (0, 0), (0, 18));
    assert_eq!(selected(&context).as_deref(), Some(ORDER));
    // A shorter text keeps what still fits of the selection.
    frame_at(&mut context, 1, view("Order", true));
    assert_eq!(selected(&context).as_deref(), Some("Order"));
    frame_at(&mut context, 2, view("Order", false));
    assert!(!context.node(note).unwrap().semantics.focusable);
    assert_eq!(selected(&context), None);
    frame_at(&mut context, 3, view("Order", true));
    assert!(context.node(note).unwrap().semantics.focusable);
    // Plain again, and plain once more with another text: nothing is left
    // of the selection, and the text is the one declared last.
    frame_at(&mut context, 4, view("Order", false));
    assert!(!context.node(note).unwrap().semantics.focusable);
    frame_at(&mut context, 5, view("Order again", false));
    let node = context.node(note).unwrap();
    assert!(!node.semantics.focusable);
    assert_eq!(node.semantics.label, "Order again");
    assert_eq!(selected(&context), None);
    frame_at(&mut context, 6, view("Order again", true));
    assert!(context.node(note).unwrap().semantics.focusable);
    drag_over(&mut context, "Order again", (0, 0), (0, 18));
    assert_eq!(selected(&context).as_deref(), Some("Order again"));
}

#[test]
fn a_disabled_scope_and_a_disabled_widget_disable_every_kind_of_widget() {
    let names = [
        "label", "button", "off", "link", "checkbox", "radio", "slider", "input", "row", "box",
        "scroll",
    ];
    for scope in [true, false] {
        let mut context = Context::new();
        frame_at(&mut context, 0, |ui| {
            ui.enabled(scope, |ui| {
                ui.keyed("page", |ui| {
                    ui.column(Style::default(), |ui| {
                        ui.keyed("label", |ui| ui.label("note"));
                        ui.keyed("button", |ui| {
                            ui.button("Save");
                        });
                        ui.keyed("off", |ui| {
                            ui.button(Button::new("Off").enabled(false));
                        });
                        ui.keyed("link", |ui| {
                            ui.link("Docs");
                        });
                        ui.keyed("checkbox", |ui| {
                            ui.checkbox("Agree", false, |_| ());
                        });
                        ui.keyed("radio", |ui| {
                            ui.radio("One", 0, 0, |_| ());
                        });
                        ui.keyed("slider", |ui| {
                            ui.slider("Volume", 5.0, 0.0..=10.0, 1.0, |_| ());
                        });
                        ui.keyed("input", |ui| {
                            ui.text_input("Name", "ada", |_| ());
                        });
                        ui.keyed("row", |ui| {
                            ui.row(Style::default(), |ui| ui.label("in a row"));
                        });
                        ui.keyed("box", |ui| ui.container(Style::default(), |_| {}));
                        ui.keyed("scroll", |ui| {
                            ui.scroll(Style::default().height(Length::Px(40.0)), |_| {});
                        });
                    });
                });
            });
        });
        let disabled = |path: &[&str]| {
            context
                .node(context.find(path).unwrap())
                .unwrap()
                .semantics
                .disabled
        };
        assert_eq!(disabled(&["page"]), !scope);
        for name in names {
            // Only the button that was declared disabled is so in an enabled
            // scope.
            assert_eq!(
                disabled(&["page", name]),
                !scope || name == "off",
                "{name} with the scope enabled: {scope}"
            );
        }
    }
}

#[test]
fn selectable_text_in_right_to_left_text_selects_from_its_start_edge() {
    let mut context = Context::new();
    let hebrew = "\u{5e9}\u{5dc}\u{5d5}\u{5dd}";
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("page", |ui| {
            ui.column(Style::default().width(Length::Px(300.0)), |ui| {
                ui.keyed("note", |ui| {
                    ui.label(
                        Label::new(hebrew)
                            .selectable()
                            .style(Style::default().wrap(TextWrap::None)),
                    );
                });
            });
        });
    };
    context.set_direction(Direction::Rtl);
    frame_at(&mut context, 0, view);
    let (_, size) = text_style(&context, hebrew);
    let advance = size * 0.6;
    let text = label_rect(&context, hebrew);
    // The first letter is at the right: dragging from the text's right end
    // two letters toward the left selects the first two.
    let y = text.y + 0.7 * size;
    drag(
        &mut context,
        Point {
            x: text.x + 4.0 * advance - 1.0,
            y,
        },
        Point {
            x: text.x + 2.0 * advance + 1.0,
            y,
        },
    );
    assert_eq!(selected(&context).as_deref(), Some(&hebrew[..4]));
    frame_at(&mut context, 1, view);
    let cells = quads(&context, context.theme().highlight);
    assert_eq!(cells.len(), 1);
    assert!((cells[0].width - 2.0 * advance).abs() < 0.01);
    assert!(
        cells
            .iter()
            .all(|cell| cell.x >= text.x + 2.0 * advance - 0.01),
        "{cells:?} is at the right of the text {text:?}"
    );
}

/// A fill shorter than its round end is that much of the track's round end: a
/// squared-off sliver would stick out of the track.
#[test]
fn a_fill_narrower_than_its_round_end_is_cut_from_it() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let mut context = Context::new();
        context.run(ROOT, &mut MonospaceMeasurer, |ui| {
            ui.keyed("page", |ui| {
                ui.container(Style::default().direction(direction), |ui| {
                    ui.keyed("upload", |ui| {
                        let style = Style::default()
                            .width(Length::Px(200.0))
                            .height(Length::Px(8.0))
                            .radius(4.0);
                        ui.progress(Progress::new("upload").style(style), Some(0.01));
                    });
                });
            });
        });
        let track = bounds(&context, &["page", "upload"]);
        let accent = context.theme().accent;
        let primitives = &context.scene().primitives;
        let at = primitives
            .iter()
            .position(|p| matches!(p, Primitive::Quad { color, .. } if *color == accent))
            .expect("a fill");
        let Primitive::Quad { rect, radius, .. } = &primitives[at] else {
            unreachable!()
        };
        // The whole round end, cut to the two pixels that are filled.
        assert_eq!((rect.width, *radius), (8.0, 4.0));
        let Primitive::PushClip(clip) = &primitives[at - 1] else {
            panic!("a clip, got {:?}", primitives[at - 1]);
        };
        assert_eq!(clip.width, 2.0);
        let start = |part: &Rect| match direction {
            Direction::Rtl => part.x + part.width,
            _ => part.x,
        };
        assert_eq!(start(clip), start(&track));
        assert_eq!(start(rect), start(&track));
        assert!(matches!(primitives[at + 1], Primitive::PopClip));
    }
}

/// The segment of an unknown bar is cut from the track's round ends as it comes
/// in and goes out, never drawn past them for the node's square clip to cut.
#[test]
fn an_unknown_progress_bar_draws_nothing_past_its_track() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| bar(ui, "busy", None);
    for milliseconds in (0..1400).step_by(25) {
        frame_at(&mut context, milliseconds, view);
        let track = bounds(&context, &["busy"]);
        for fill in quads(&context, context.theme().accent) {
            assert!(
                fill.x >= track.x - 0.01 && fill.x + fill.width <= track.x + track.width + 0.01,
                "at {milliseconds} ms: {fill:?} outside {track:?}"
            );
        }
    }
}

/// The caption shows as many decimals as the step has.
#[test]
fn a_slider_caption_shows_the_steps_decimals() {
    let mut context = Context::new();
    frame_at(&mut context, 0, |ui| {
        ui.slider("Whole", 50.0, 0.0..=100.0, 1.0, |_| ());
        ui.slider("Half", 2.5, 0.0..=10.0, 0.5, |_| ());
        ui.slider("Fine", 0.35, 0.0..=1.0, 0.05, |_| ());
    });
    assert!(support::shows(&context, "Whole: 50"));
    assert!(!support::shows(&context, "Whole: 50."));
    assert!(support::shows(&context, "Half: 2.5"));
    assert!(support::shows(&context, "Fine: 0.35"));
}

/// The thumb grows a halo in the accent under the pointer and a stronger one
/// while dragged; a disabled slider fills its track in the disabled colour.
#[test]
fn a_slider_answers_the_pointer_and_mutes_when_disabled() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("on", |ui| {
            ui.slider("On", 50.0, 0.0..=100.0, 1.0, |_| ());
        });
        ui.keyed("off", |ui| {
            ui.enabled(false, |ui| {
                ui.slider("Off", 50.0, 0.0..=100.0, 1.0, |_| ());
            });
        });
    };
    frame_at(&mut context, 0, view);
    let accent = context.theme().accent;
    let halo =
        |context: &Context, alpha| quads(context, Color(accent.0, accent.1, accent.2, alpha)).len();
    assert_eq!(halo(&context, 0x33), 0);
    let disabled = context.theme().text_disabled;
    assert_eq!(quads(&context, disabled).len(), 1, "the disabled fill");
    // The accent fills only the enabled slider's track.
    assert_eq!(quads(&context, accent).len(), 1);
    let slider = support::labelled(&context, Role::Slider, "On");
    let thumb = Point {
        x: slider.x + slider.width / 2.0,
        y: slider.y + slider.height - 15.0,
    };
    // The enabled thumb is the widest quad in the thumb's colour.
    let knob = |context: &Context| {
        quads(context, context.theme().thumb)
            .iter()
            .map(|rect| rect.width)
            .fold(0.0, f32::max)
    };
    let resting = knob(&context);
    context.event(Event::pointer_moved(thumb));
    frame_at(&mut context, 16, view);
    assert_eq!(halo(&context, 0x33), 1, "hovered");
    let hovered = knob(&context);
    assert!(hovered > resting, "{hovered} over {resting}");
    context.event(Event::pointer_down());
    frame_at(&mut context, 32, view);
    assert_eq!(halo(&context, 0x59), 1, "dragged");
    // Held down, the thumb is pressed in: smaller than at rest, so the
    // press never reads as the hover.
    let pressed = knob(&context);
    assert!(pressed < resting, "{pressed} under {resting}");
    context.event(Event::pointer_up());
    context.event(Event::PointerLeft);
    frame_at(&mut context, 48, view);
    assert_eq!(halo(&context, 0x33) + halo(&context, 0x59), 0);
}

/// In the light theme `thumb` is the accent, so an off switch's knob takes
/// the window's colour rather than reading as on.
#[test]
fn a_light_switch_that_is_off_has_no_accent_knob() {
    let mut context = Context::new();
    context.set_theme(glassmere_core::Theme::light());
    frame_at(&mut context, 0, |ui| {
        ui.switch("Wi-Fi", false, |_| ());
    });
    let theme = context.theme().clone();
    assert_eq!(theme.thumb, theme.accent);
    assert!(quads(&context, theme.accent).is_empty());
    assert_eq!(quads(&context, theme.window).len(), 1);
}

/// A press of the primary button with Shift held.
fn shift_down() -> Event {
    Event::PointerDown {
        button: PointerButton::Primary,
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    }
}
