//! The colour picker: swatches, sliders and the hex field send colours,
//! the hex field sends its text on Enter or when it is left and keeps
//! half-typed text until then, a grey keeps the hue it came from, and the
//! swatch button opens the picker in a popover.
#[path = "../../glassmere-core/tests/support/mod.rs"]
mod support;

use glassmere_core::app::Action as Msg;
use glassmere_core::{Action, Event, Key, Length, Modifiers, Role, Style, TextEdit, Ui};
use glassmere_scene::{Color, Size};
use glassmere_widgets::{ColorPicker, UiWidgets};
use support::{Driven, center, click, on};

const ROOT: Size = Size::new(600.0, 900.0);

struct State {
    color: Color,
    open: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            color: Color::rgb(255, 0, 0),
            open: false,
        }
    }
}

fn view(state: &State, ui: &mut Ui<'_, Msg<State>>) {
    ui.keyed("picker", |ui| {
        ui.color_picker(
            ColorPicker::new("Accent")
                .alpha(true)
                .swatches([Color::rgb(0, 0, 255), Color::rgb(0, 128, 0)]),
            state.color,
            on(|s: &mut State, color| s.color = color),
        );
    });
}

fn node(app: &Driven<State>, path: &[&str]) -> glassmere_core::NodeSnapshot {
    let id = app.context.find(path).unwrap();
    app.context.node(id).unwrap()
}

fn set(app: &mut Driven<State>, path: &[&str], value: f64) {
    let id = app.context.find(path).unwrap();
    assert!(app.context.action(id, Action::SetNumber(value)));
    app.frame();
}

#[test]
fn the_parts_are_named_and_show_the_colour() {
    let app = Driven::new(ROOT, State::default(), view);
    let picker = node(&app, &["picker"]);
    assert_eq!(picker.semantics.label, "Accent");
    let hue = node(&app, &["picker", "$hue"]);
    assert_eq!(hue.semantics.role, Role::Slider);
    assert_eq!(hue.semantics.label, "Hue");
    assert_eq!(
        node(&app, &["picker", "$saturation"])
            .numeric
            .unwrap()
            .value,
        100.0
    );
    assert_eq!(
        node(&app, &["picker", "$brightness"])
            .numeric
            .unwrap()
            .value,
        100.0
    );
    assert_eq!(
        node(&app, &["picker", "$opacity"]).numeric.unwrap().value,
        100.0
    );
    let hex = node(&app, &["picker", "$code", "$hex"]);
    assert_eq!(hex.semantics.label, "Hex code");
    assert_eq!(hex.value.as_deref(), Some("#ff0000"));
    let swatch = node(&app, &["picker", "$swatches", "0"]);
    assert_eq!(swatch.semantics.role, Role::Button);
    assert_eq!(swatch.semantics.label, "#0000ff");
}

#[test]
fn a_style_replaces_the_width_and_gap_of_the_default_column() {
    let gap = |app: &Driven<State>| {
        let (swatches, sliders) = (
            node(app, &["picker", "$swatches"]).bounds,
            node(app, &["picker", "$hue"]).bounds,
        );
        sliders.y - (swatches.y + swatches.height)
    };
    let app = Driven::new(ROOT, State::default(), view);
    assert_eq!(node(&app, &["picker"]).bounds.width, 280.0);
    assert_eq!(gap(&app), 8.0);

    let styled = Driven::new(ROOT, State::default(), |state: &State, ui| {
        ui.keyed("picker", |ui| {
            ui.color_picker(
                ColorPicker::new("Accent")
                    .alpha(true)
                    .swatches([Color::rgb(0, 0, 255)])
                    .style(Style {
                        width: Length::Px(200.0),
                        gap: 2.0,
                        ..Style::default()
                    }),
                state.color,
                on(|s: &mut State, color| s.color = color),
            );
        });
    });
    assert_eq!(node(&styled, &["picker"]).bounds.width, 200.0);
    assert_eq!(gap(&styled), 2.0);
}

#[test]
fn the_sliders_stop_at_280_and_the_hex_field_fills_the_column() {
    let widths = |column: f32| {
        let app = Driven::new(ROOT, State::default(), move |state: &State, ui| {
            ui.keyed("picker", |ui| {
                ui.color_picker(
                    ColorPicker::new("Accent").style(Style {
                        width: Length::Px(column),
                        ..Style::default()
                    }),
                    state.color,
                    on(|s: &mut State, color| s.color = color),
                );
            });
        });
        (
            node(&app, &["picker", "$hue"]).bounds.width,
            node(&app, &["picker", "$code", "$hex"]).bounds.width,
        )
    };
    // The preview is 44 wide and the gap 8.
    assert_eq!(widths(400.0), (280.0, 400.0 - 44.0 - 8.0));
    assert_eq!(widths(200.0), (200.0, 200.0 - 44.0 - 8.0));
}

#[test]
fn the_sliders_move_through_hue_saturation_brightness_and_opacity() {
    let mut app = Driven::new(ROOT, State::default(), view);
    set(&mut app, &["picker", "$hue"], 120.0);
    assert_eq!(app.state().color, Color::rgb(0, 255, 0));
    set(&mut app, &["picker", "$saturation"], 50.0);
    assert_eq!(app.state().color, Color::rgb(128, 255, 128));
    set(&mut app, &["picker", "$opacity"], 50.0);
    assert_eq!(app.state().color, Color(128, 255, 128, 128));
}

#[test]
fn black_keeps_the_hue_and_saturation_it_came_from() {
    let mut app = Driven::new(ROOT, State::default(), view);
    set(&mut app, &["picker", "$hue"], 200.0);
    set(&mut app, &["picker", "$saturation"], 60.0);
    let before = app.state().color;
    set(&mut app, &["picker", "$brightness"], 0.0);
    assert_eq!(app.state().color, Color::rgb(0, 0, 0));
    assert_eq!(
        node(&app, &["picker", "$hue"]).numeric.unwrap().value,
        200.0
    );
    assert_eq!(
        node(&app, &["picker", "$saturation"])
            .numeric
            .unwrap()
            .value,
        60.0
    );
    set(&mut app, &["picker", "$brightness"], 100.0);
    assert_eq!(app.state().color, before);
}

fn press(app: &mut Driven<State>, key: Key) {
    app.context.event(Event::KeyDown {
        key,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    app.frame();
}

/// Types `text` one character at a time with a frame after each, as a person
/// does, into the hex field after selecting what it holds.
fn type_slowly(app: &mut Driven<State>, text: &str) {
    let point = center(&app.context, &["picker", "$code", "$hex"]);
    click(&mut app.context, point);
    app.frame();
    app.context.event(Event::Text(TextEdit::SelectAll));
    for c in text.chars() {
        app.context
            .event(Event::Text(TextEdit::Insert(c.to_string())));
        app.frame();
    }
}

#[test]
fn the_hex_field_sends_a_colour_on_enter_and_writes_it_in_full() {
    let mut app = Driven::new(ROOT, State::default(), view);
    type_slowly(&mut app, "#0");
    // Not a colour yet: nothing is sent and the typing stays.
    assert_eq!(app.state().color, Color::rgb(255, 0, 0));
    let hex = node(&app, &["picker", "$code", "$hex"]);
    assert_eq!(hex.value.as_deref(), Some("#0"));
    app.context
        .event(Event::Text(TextEdit::Insert("8f".into())));
    app.frame();
    // It reads as a colour now, and still waits for Enter.
    assert_eq!(app.state().color, Color::rgb(255, 0, 0));
    let hex = node(&app, &["picker", "$code", "$hex"]);
    assert_eq!(hex.value.as_deref(), Some("#08f"));
    press(&mut app, Key::Enter);
    assert_eq!(app.state().color, Color::rgb(0, 136, 255));
    // The field has focus still, and shows the colour as it writes it.
    let hex = node(&app, &["picker", "$code", "$hex"]);
    assert!(hex.focused);
    assert_eq!(hex.value.as_deref(), Some("#0088ff"));
    assert_eq!(
        node(&app, &["picker", "$hue"]).numeric.unwrap().value,
        208.0
    );
}

#[test]
fn the_hex_field_sends_a_colour_when_it_is_left() {
    let mut app = Driven::new(ROOT, State::default(), view);
    type_slowly(&mut app, "#00F");
    assert_eq!(app.state().color, Color::rgb(255, 0, 0));
    press(&mut app, Key::Tab);
    assert_eq!(app.state().color, Color::rgb(0, 0, 255));
    let hex = node(&app, &["picker", "$code", "$hex"]);
    assert_eq!(hex.value.as_deref(), Some("#0000ff"));
    // Leaving a field that was not typed in sends nothing.
    let mut app = Driven::new(ROOT, State::default(), view);
    let point = center(&app.context, &["picker", "$code", "$hex"]);
    click(&mut app.context, point);
    app.frame();
    press(&mut app, Key::Tab);
    assert_eq!(app.state().color, Color::rgb(255, 0, 0));
}

#[test]
fn a_hex_code_typed_key_by_key_that_is_no_colour_does_not_leave_a_prefix_behind() {
    // `#ff0` is yellow, and `#ff00z` is the first prefix that is not.
    for typed in ["#ff00zz", "#ff0000f", "orange"] {
        let mut app = Driven::new(ROOT, State::default(), view);
        type_slowly(&mut app, typed);
        assert_eq!(app.state().color, Color::rgb(255, 0, 0), "{typed} typing");
        let hex = node(&app, &["picker", "$code", "$hex"]);
        assert_eq!(hex.value.as_deref(), Some(typed));
        press(&mut app, Key::Enter);
        assert_eq!(app.state().color, Color::rgb(255, 0, 0), "{typed} enter");
        // The field shows the colour it had.
        let hex = node(&app, &["picker", "$code", "$hex"]);
        assert_eq!(hex.value.as_deref(), Some("#ff0000"), "{typed}");
        type_slowly(&mut app, typed);
        press(&mut app, Key::Tab);
        assert_eq!(app.state().color, Color::rgb(255, 0, 0), "{typed} left");
        let hex = node(&app, &["picker", "$code", "$hex"]);
        assert_eq!(hex.value.as_deref(), Some("#ff0000"), "{typed}");
    }
}

#[test]
fn a_swatch_and_a_slider_send_at_once_while_the_hex_field_holds_typing() {
    let mut app = Driven::new(ROOT, State::default(), view);
    type_slowly(&mut app, "#12");
    let point = center(&app.context, &["picker", "$swatches", "1"]);
    click(&mut app.context, point);
    app.frame();
    assert_eq!(app.state().color, Color::rgb(0, 128, 0));
    // The field is left by the click, so the swatch's colour is what it shows.
    let hex = node(&app, &["picker", "$code", "$hex"]);
    assert_eq!(hex.value.as_deref(), Some("#008000"));
    set(&mut app, &["picker", "$hue"], 240.0);
    assert_eq!(app.state().color, Color::rgb(0, 0, 128));
}

#[test]
fn an_opaque_picker_has_no_opacity_and_drops_alpha() {
    let view = |state: &State, ui: &mut Ui<'_, Msg<State>>| {
        ui.keyed("picker", |ui| {
            ui.color_picker(
                "Ink",
                state.color,
                on(|s: &mut State, color| s.color = color),
            );
        });
    };
    let mut app = Driven::new(ROOT, State::default(), view);
    assert!(app.context.find(&["picker", "$opacity"]).is_none());
    app.send(|s| s.color = Color(10, 20, 30, 40));
    app.frame();
    let hex = node(&app, &["picker", "$code", "$hex"]);
    assert_eq!(hex.value.as_deref(), Some("#0a141e"));
}

#[test]
fn the_swatch_button_opens_the_picker_in_a_popover() {
    let view = |state: &State, ui: &mut Ui<'_, Msg<State>>| {
        ui.keyed("button", |ui| {
            ui.color_button(
                "Accent",
                state.color,
                state.open,
                on(|s: &mut State, open| s.open = open),
                on(|s: &mut State, color| s.color = color),
            )
        });
    };
    let mut app = Driven::new(ROOT, State::default(), view);
    let button = node(&app, &["button"]);
    assert_eq!(button.semantics.role, Role::Button);
    assert_eq!(button.semantics.label, "Accent #ff0000");
    let point = center(&app.context, &["button"]);
    click(&mut app.context, point);
    app.frame();
    assert!(app.state().open);
    let swatches = app.context.snapshots();
    assert!(swatches.iter().any(|node| node.semantics.label == "Hue"));
    app.context.event(Event::KeyDown {
        key: glassmere_core::Key::Escape,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    app.frame();
    assert!(!app.state().open);
}

#[test]
fn a_styled_pickers_popover_is_as_wide_as_its_column_and_the_padding() {
    let popover_width = |picker: ColorPicker| {
        let view = move |state: &State, ui: &mut Ui<'_, Msg<State>>| {
            ui.keyed("button", |ui| {
                ui.color_button(
                    picker.clone(),
                    state.color,
                    true,
                    on(|s: &mut State, open| s.open = open),
                    on(|s: &mut State, color| s.color = color),
                )
            });
        };
        let app = Driven::new(ROOT, State::default(), view);
        let hue = app
            .context
            .snapshots()
            .into_iter()
            .find(|node| node.semantics.label == "Hue")
            .expect("the picker is open");
        let column = app.context.node(hue.parent.unwrap()).unwrap();
        app.context
            .node(column.parent.unwrap())
            .unwrap()
            .bounds
            .width
    };
    assert_eq!(popover_width(ColorPicker::new("Accent")), 304.0);
    let narrow = ColorPicker::new("Accent").style(Style {
        width: Length::Px(200.0),
        gap: 8.0,
        ..Style::default()
    });
    assert_eq!(popover_width(narrow), 224.0);
}

#[test]
fn the_hue_slider_picks_the_pure_colour_of_every_sector() {
    // The picker starts at hue 0; 360 is the same red again.
    for (hue, color) in [
        (60.0, Color::rgb(255, 255, 0)),
        (90.0, Color::rgb(128, 255, 0)),
        (120.0, Color::rgb(0, 255, 0)),
        (180.0, Color::rgb(0, 255, 255)),
        (210.0, Color::rgb(0, 128, 255)),
        (240.0, Color::rgb(0, 0, 255)),
        (270.0, Color::rgb(128, 0, 255)),
        (300.0, Color::rgb(255, 0, 255)),
        (330.0, Color::rgb(255, 0, 128)),
        (359.0, Color::rgb(255, 0, 4)),
        (360.0, Color::rgb(255, 0, 0)),
        (30.0, Color::rgb(255, 128, 0)),
    ] {
        let mut app = Driven::new(ROOT, State::default(), view);
        set(&mut app, &["picker", "$hue"], hue);
        assert_eq!(app.state().color, color, "hue {hue}");
    }
}

#[test]
fn a_colour_shows_its_hue_in_every_sector_including_the_wrap_below_red() {
    for (color, hue) in [
        (Color::rgb(255, 0, 0), 0.0),
        (Color::rgb(255, 255, 0), 60.0),
        (Color::rgb(0, 255, 0), 120.0),
        (Color::rgb(0, 255, 255), 180.0),
        (Color::rgb(0, 0, 255), 240.0),
        (Color::rgb(255, 0, 255), 300.0),
        // The red sector below the green one is where the hue wraps.
        (Color::rgb(255, 0, 128), 330.0),
        (Color::rgb(255, 0, 4), 359.0),
    ] {
        let app = Driven::new(ROOT, State { color, open: false }, view);
        let shown = node(&app, &["picker", "$hue"]).numeric.unwrap().value;
        assert_eq!(shown, hue, "{color:?}");
    }
}

#[test]
fn a_colour_survives_its_hue_slider_moved_away_and_back() {
    for color in [
        Color::rgb(0, 0, 0),
        Color::rgb(255, 255, 255),
        Color::rgb(18, 52, 86),
        Color::rgb(250, 128, 114),
        Color::rgb(0, 136, 255),
        Color::rgb(255, 0, 128),
        Color::rgb(200, 30, 180),
        Color::rgb(30, 200, 60),
    ] {
        let mut app = Driven::new(ROOT, State { color, open: false }, view);
        let hue = node(&app, &["picker", "$hue"]).numeric.unwrap().value;
        set(&mut app, &["picker", "$hue"], (hue + 7.0) % 360.0);
        set(&mut app, &["picker", "$hue"], hue);
        let back = app.state().color;
        for (a, b) in [(back.0, color.0), (back.1, color.1), (back.2, color.2)] {
            assert!(a.abs_diff(b) <= 3, "{color:?} came back as {back:?}");
        }
    }
}

#[test]
fn a_swatch_in_the_popover_sends_its_colour() {
    let view = |state: &State, ui: &mut Ui<'_, Msg<State>>| {
        ui.keyed("button", |ui| {
            ui.color_button(
                ColorPicker::new("Accent").swatches([Color::rgb(0, 0, 255)]),
                state.color,
                state.open,
                on(|s: &mut State, open| s.open = open),
                on(|s: &mut State, color| s.color = color),
            )
        });
    };
    let mut app = Driven::new(ROOT, State::default(), view);
    let point = center(&app.context, &["button"]);
    click(&mut app.context, point);
    app.frame();
    let swatch = app
        .context
        .snapshots()
        .into_iter()
        .find(|node| node.semantics.label == "#0000ff")
        .unwrap();
    let point = glassmere_scene::Point {
        x: swatch.bounds.x + swatch.bounds.width / 2.0,
        y: swatch.bounds.y + swatch.bounds.height / 2.0,
    };
    click(&mut app.context, point);
    app.frame();
    assert_eq!(app.state().color, Color::rgb(0, 0, 255));
    assert!(app.state().open);
}

#[test]
fn typing_survives_a_rebuild_for_another_reason() {
    let mut app = Driven::new(ROOT, State::default(), view);
    let point = center(&app.context, &["picker", "$code", "$hex"]);
    click(&mut app.context, point);
    app.frame();
    app.context.event(Event::Text(TextEdit::SelectAll));
    app.context
        .event(Event::Text(TextEdit::Insert("#0".into())));
    app.frame();
    app.send(|s| s.open = !s.open);
    app.frame();
    let hex = node(&app, &["picker", "$code", "$hex"]);
    assert_eq!(hex.value.as_deref(), Some("#0"));
}

#[test]
fn the_hue_of_a_grey_can_be_moved_before_it_has_any_colour() {
    let mut app = Driven::new(
        ROOT,
        State {
            color: Color::rgb(128, 128, 128),
            open: false,
        },
        view,
    );
    set(&mut app, &["picker", "$hue"], 200.0);
    assert_eq!(
        node(&app, &["picker", "$hue"]).numeric.unwrap().value,
        200.0
    );
    set(&mut app, &["picker", "$saturation"], 60.0);
    let (r, g, b) = (
        app.state().color.0,
        app.state().color.1,
        app.state().color.2,
    );
    assert!(
        b > g && g > r,
        "hue 200 is a blue, not {:?}",
        app.state().color
    );
}

#[test]
fn a_hex_code_without_alpha_keeps_the_opacity() {
    let mut app = Driven::new(
        ROOT,
        State {
            color: Color(255, 0, 0, 128),
            open: false,
        },
        view,
    );
    let point = center(&app.context, &["picker", "$code", "$hex"]);
    click(&mut app.context, point);
    app.frame();
    app.context.event(Event::Text(TextEdit::SelectAll));
    app.context
        .event(Event::Text(TextEdit::Insert("#00ff00".into())));
    press(&mut app, Key::Enter);
    assert_eq!(app.state().color, Color(0, 255, 0, 128));
    app.context.event(Event::Text(TextEdit::SelectAll));
    app.context
        .event(Event::Text(TextEdit::Insert("#0000ff40".into())));
    press(&mut app, Key::Enter);
    assert_eq!(app.state().color, Color(0, 0, 255, 64));
}

#[test]
fn the_hue_slider_stays_at_the_end_it_is_dragged_to() {
    let mut app = Driven::new(ROOT, State::default(), view);
    set(&mut app, &["picker", "$hue"], 360.0);
    assert_eq!(app.state().color, Color::rgb(255, 0, 0));
    assert_eq!(
        node(&app, &["picker", "$hue"]).numeric.unwrap().value,
        360.0
    );
}

#[test]
fn a_drag_of_brightness_through_dark_values_keeps_hue_and_saturation() {
    let color = Color::rgb(37, 99, 235);
    let mut app = Driven::new(ROOT, State { color, open: false }, view);
    let numeric = |app: &Driven<State>, part| node(app, &["picker", part]).numeric.unwrap().value;
    let (hue, saturation) = (numeric(&app, "$hue"), numeric(&app, "$saturation"));
    for brightness in [50.0, 4.0, 3.0, 2.0, 1.0, 0.0, 1.0, 40.0, 92.0] {
        set(&mut app, &["picker", "$brightness"], brightness);
        assert_eq!(numeric(&app, "$hue"), hue, "at {brightness}");
        assert_eq!(numeric(&app, "$saturation"), saturation, "at {brightness}");
    }
    let back = app.state().color;
    for (a, b) in [(back.0, color.0), (back.1, color.1), (back.2, color.2)] {
        assert!(a.abs_diff(b) <= 3, "{color:?} came back as {back:?}");
    }
}

#[test]
fn a_swatch_button_of_an_opaque_picker_shows_the_colour_opaque() {
    let app = Driven::new(ROOT, State::default(), |_: &State, ui| {
        ui.keyed("button", |ui| {
            ui.color_button(
                "Accent",
                Color(255, 0, 0, 128),
                false,
                on(|s: &mut State, open| s.open = open),
                on(|s: &mut State, color| s.color = color),
            )
        });
    });
    let button = node(&app, &["button"]);
    assert_eq!(button.semantics.label, "Accent #ff0000");
    let id = app.context.find(&["button"]).unwrap();
    assert_eq!(
        app.context.details(id).unwrap().style.background,
        Some(Color::rgb(255, 0, 0))
    );
}

/// Assistive technology may move more than one slider before the next frame.
/// Each message is a whole colour, so a later one has to know of the earlier.
#[test]
fn sliders_moved_before_a_frame_all_count() {
    let mut app = Driven::new(ROOT, State::default(), view);
    for (part, number) in [("$hue", 120.0), ("$brightness", 50.0), ("$opacity", 0.0)] {
        let id = app.context.find(&["picker", part]).unwrap();
        assert!(app.context.action(id, Action::SetNumber(number)));
    }
    app.frame();
    assert_eq!(app.state().color, Color(0, 128, 0, 0));
}

/// A press on a slider leaves the hex field, which sends what was typed, and
/// moves the slider before the next frame.
#[test]
fn a_press_on_a_slider_keeps_the_hex_code_typed_before_it() {
    let mut app = Driven::new(ROOT, State::default(), view);
    type_slowly(&mut app, "#0000ff");
    let point = center(&app.context, &["picker", "$opacity"]);
    click(&mut app.context, point);
    app.frame();
    let Color(r, g, b, alpha) = app.state().color;
    assert_eq!((r, g, b), (0, 0, 255));
    assert!(alpha < 255, "the slider has moved too: {alpha}");
}

/// `#rgba` is to `#rrggbbaa` what `#rgb` is to `#rrggbb`.
#[test]
fn the_short_form_with_alpha_reads_where_the_long_one_does() {
    assert_eq!(
        glassmere_core::kernel::parse_hex("#f0a8", true, 255),
        Some(Color(255, 0, 170, 136))
    );
    assert_eq!(glassmere_core::kernel::parse_hex("#f0a8", false, 255), None);
}
