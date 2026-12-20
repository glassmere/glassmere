//! `Style::accent_color`: the colour a widget draws its state in, as CSS's
//! `accent-color` is. It replaces the theme's `accent` for the widget it is
//! set on and for nothing inside it, the mark drawn on it stays visible
//! whatever it is, a transparent one draws none of it, and a disabled widget
//! keeps its disabled colours.
use glassmere_core::{
    Context, Event, ItemId, Length, ListState, MonospaceMeasurer, Role, Style, StyleSheet, Theme,
    TreeItem, TreeModel, Ui, VirtualListOptions,
};
use glassmere_scene::{Color, Point, Primitive, Rect, Size};
use glassmere_widgets::{
    Checkbox, Progress, Radio, RangeSlider, Slider, Spinner, Switch, UiWidgets,
};

mod support;

/// Bright enough for the window's colour to be seen on it in the dark theme,
/// and nothing else of the theme.
const BRIGHT: Color = Color(250, 220, 60, 255);
/// A dark accent the dark theme's window is lost on, and the light theme's
/// text is seen on.
const DARK: Color = Color(20, 60, 50, 255);
/// A light accent the light theme's window is lost on.
const LIGHT: Color = Color(250, 235, 160, 255);
const SIZE: Size = Size::new(400.0, 400.0);

fn drawn(theme: Theme, view: impl FnOnce(&mut Ui<'_>)) -> Context {
    let mut context = Context::new();
    context.set_theme(theme);
    context.run(SIZE, &mut MonospaceMeasurer, view);
    context
}

fn quads(context: &Context, color: Color) -> Vec<Rect> {
    context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Quad { rect, color: c, .. } if *c == color => Some(*rect),
            _ => None,
        })
        .collect()
}

/// The colours of the lines and outlines drawn.
fn strokes(context: &Context) -> Vec<Color> {
    context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Path {
                stroke: Some(stroke),
                ..
            } => Some(stroke.color),
            _ => None,
        })
        .collect()
}

/// Whether anything drawn is in `color`, a quad of it or a stroke.
fn uses(context: &Context, color: Color) -> bool {
    !quads(context, color).is_empty() || strokes(context).contains(&color)
}

/// The style a progress bar has when it is given none.
fn bar_style() -> Style {
    Style::default()
        .width(Length::Px(280.0))
        .height(Length::Px(8.0))
        .radius(4.0)
}

fn toggle(color: Option<Color>) -> Style {
    Style {
        accent_color: color,
        ..Style::toggle()
    }
}

fn checked(color: Option<Color>) -> impl FnOnce(&mut Ui<'_>) {
    move |ui| {
        ui.checkbox_with(Checkbox::new("Notify").style(toggle(color)), true, |_| ());
    }
}

#[test]
fn the_property_is_a_field_a_setter_and_a_stylesheet_property() {
    assert_eq!(Style::default().accent_color, None);
    assert_eq!(
        Style::default().accent_color(BRIGHT).accent_color,
        Some(BRIGHT)
    );
    let mut style = Style::default();
    style.set_property("accent-color", "#fadc3c").unwrap();
    assert_eq!(style.accent_color, Some(BRIGHT));
    style.set_property("accent-color", "#00000000").unwrap();
    assert_eq!(style.accent_color, Some(Color::TRANSPARENT));
    // `auto` is the theme's accent again, as in CSS.
    style.set_property("accent-color", "auto").unwrap();
    assert_eq!(style.accent_color, None);
    assert!(Style::is_property("accent-color"));
    assert!(style.set_property("accent-color", "yellow").is_err());

    let sheet = StyleSheet::parse("class tint { accent-color: #fadc3c }").unwrap();
    assert_eq!(sheet.class("tint").unwrap().accent_color, Some(BRIGHT));
}

#[test]
fn a_check_box_is_filled_in_its_accent_color() {
    let theme = Theme::dark();
    let context = drawn(theme.clone(), checked(None));
    assert_eq!(quads(&context, theme.accent).len(), 1);

    let context = drawn(theme.clone(), checked(Some(BRIGHT)));
    assert_eq!(quads(&context, BRIGHT).len(), 1);
    assert!(!uses(&context, theme.accent));
    // The tick is the window's colour, as it always was.
    assert!(strokes(&context).contains(&theme.window));
}

#[test]
fn what_is_drawn_on_the_accent_can_be_seen_on_it() {
    // A dark accent on the dark theme: the window's colour is lost on it, so
    // the tick is the text's.
    let theme = Theme::dark();
    let context = drawn(theme.clone(), checked(Some(DARK)));
    assert_eq!(quads(&context, DARK).len(), 1);
    assert!(strokes(&context).contains(&theme.text));
    assert!(!strokes(&context).contains(&theme.window));
    assert!(theme.text.contrast_ratio(DARK) >= 3.0);

    // The same the other way round.
    let theme = Theme::light();
    let context = drawn(theme.clone(), checked(Some(LIGHT)));
    assert_eq!(quads(&context, LIGHT).len(), 1);
    assert!(strokes(&context).contains(&theme.text));
    assert!(theme.text.contrast_ratio(LIGHT) >= 3.0);

    // A switch's knob, in the colour the tick has, when it is on.
    let theme = Theme::dark();
    let context = drawn(theme.clone(), |ui| {
        ui.switch(Switch::new("Wi-Fi").style(toggle(Some(DARK))), true, |_| ());
    });
    assert_eq!(quads(&context, DARK).len(), 1, "the track");
    assert_eq!(quads(&context, theme.text).len(), 1, "the knob");
    assert!(quads(&context, theme.window).is_empty());
}

#[test]
fn a_theme_accent_the_window_is_lost_on_gets_the_same_tick() {
    let mut theme = Theme::dark();
    theme.accent = DARK;
    let context = drawn(theme.clone(), checked(None));
    assert_eq!(quads(&context, DARK).len(), 1);
    assert!(strokes(&context).contains(&theme.text));
}

#[test]
fn the_built_in_themes_draw_their_ticks_in_the_windows_colour() {
    for theme in [
        Theme::dark(),
        Theme::light(),
        Theme::high_contrast(),
        Theme::high_contrast_light(),
    ] {
        let name = theme.name.clone();
        let context = drawn(theme.clone(), |ui| {
            ui.checkbox("Notify", true, |_| ());
            ui.switch("Wi-Fi", true, |_| ());
        });
        assert!(
            strokes(&context).contains(&theme.window),
            "{name}: the tick"
        );
        assert!(!strokes(&context).contains(&theme.text), "{name}: the tick");
        assert_eq!(quads(&context, theme.window).len(), 1, "{name}: the knob");
        assert!(quads(&context, theme.text).is_empty(), "{name}: the knob");
        // The fill is the accent.
        assert_eq!(quads(&context, theme.accent).len(), 2, "{name}");
    }
}

#[test]
fn a_radio_button_is_drawn_in_its_accent_color() {
    let theme = Theme::dark();
    let radio = |selected, color| {
        drawn(theme.clone(), move |ui| {
            ui.radio_with(
                Radio::new("Quiet").style(toggle(color)),
                selected,
                0,
                |_| (),
            );
        })
    };
    let context = radio(0, Some(BRIGHT));
    assert_eq!(quads(&context, BRIGHT).len(), 1, "the dot");
    assert!(strokes(&context).contains(&BRIGHT), "the ring");
    assert!(!uses(&context, theme.accent));
    // Not selected, it is a rim and no accent at all.
    let context = radio(1, Some(BRIGHT));
    assert!(!uses(&context, BRIGHT));
    // Without a colour of its own it is the theme's.
    let context = radio(0, None);
    assert_eq!(quads(&context, theme.accent).len(), 1);
}

#[test]
fn a_switch_that_is_on_is_filled_in_its_accent_color() {
    let theme = Theme::dark();
    let context = drawn(theme.clone(), |ui| {
        ui.switch(
            Switch::new("Wi-Fi").style(toggle(Some(BRIGHT))),
            true,
            |_| (),
        );
    });
    assert_eq!(quads(&context, BRIGHT).len(), 1);
    assert!(!uses(&context, theme.accent));
    assert_eq!(quads(&context, theme.window).len(), 1, "the knob");
}

/// A slider the pointer is over, and the halo it draws.
#[test]
fn a_slider_fills_and_glows_in_its_accent_color() {
    let theme = Theme::dark();
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("volume", |ui| {
            let style = Style {
                accent_color: Some(BRIGHT),
                width: Length::Px(280.0),
                height: Length::Px(64.0),
                padding: glassmere_core::kernel::SLIDER_INSET,
                ..Style::button()
            };
            ui.slider_with(
                Slider::new("Volume").style(style),
                50.0,
                0.0..=100.0,
                1.0,
                |_| (),
            );
        });
    };
    let mut context = drawn(theme.clone(), view);
    assert_eq!(quads(&context, BRIGHT).len(), 1, "the filled part");
    assert!(!uses(&context, theme.accent));
    let slider = support::labelled(&context, Role::Slider, "Volume");
    context.event(Event::pointer_moved(Point {
        x: slider.x + slider.width / 2.0,
        y: slider.y + slider.height - 15.0,
    }));
    context.run(SIZE, &mut MonospaceMeasurer, view);
    let halo = Color(BRIGHT.0, BRIGHT.1, BRIGHT.2, 0x33);
    assert_eq!(quads(&context, halo).len(), 1, "the halo");
}

#[test]
fn a_range_slider_and_its_thumbs_take_its_accent_color() {
    let theme = Theme::dark();
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("price", |ui| {
            let style = Style {
                accent_color: Some(BRIGHT),
                width: Length::Px(280.0),
                height: Length::Px(64.0),
                padding: glassmere_core::kernel::SLIDER_INSET,
                ..Style::button()
            };
            ui.range_slider(
                RangeSlider::new("Price").style(style),
                20.0..=60.0,
                0.0..=100.0,
                1.0,
                |_| (),
            );
        });
    };
    let mut context = drawn(theme.clone(), view);
    assert_eq!(quads(&context, BRIGHT).len(), 1, "between the thumbs");
    assert!(!uses(&context, theme.accent));
    let track = context
        .node(context.find(&["price"]).unwrap())
        .unwrap()
        .bounds;
    context.event(Event::pointer_moved(Point {
        x: track.x + track.width * 0.4,
        y: track.y + track.height - 15.0,
    }));
    context.run(SIZE, &mut MonospaceMeasurer, view);
    let halo = Color(BRIGHT.0, BRIGHT.1, BRIGHT.2, 0x33);
    assert_eq!(quads(&context, halo).len(), 1, "the halo of a thumb");
}

#[test]
fn a_progress_bar_is_drawn_in_its_accent_color() {
    let theme = Theme::dark();
    let bar = |style: Style| {
        drawn(theme.clone(), move |ui| {
            ui.progress(Progress::new("Upload").style(style), Some(0.5));
        })
    };
    let context = bar(bar_style().accent_color(BRIGHT));
    assert_eq!(quads(&context, BRIGHT).len(), 1);
    assert!(!uses(&context, theme.accent));
    // A foreground of its own is what it was.
    let ink = Color(10, 200, 10, 255);
    let context = bar(bar_style().accent_color(BRIGHT).foreground(ink));
    assert_eq!(quads(&context, ink).len(), 1);
    assert!(!uses(&context, BRIGHT));
}

#[test]
fn a_spinner_is_drawn_in_its_accent_color() {
    let theme = Theme::dark();
    let context = drawn(theme.clone(), |ui| {
        ui.spinner(
            Spinner::new("Loading").style(
                Style::default()
                    .width(Length::Px(24.0))
                    .height(Length::Px(24.0))
                    .accent_color(BRIGHT),
            ),
        );
    });
    // Ten dots, the head at full strength and the rest fading.
    let dots = context
        .scene()
        .primitives
        .iter()
        .filter(|primitive| {
            matches!(primitive, Primitive::Quad { color, .. }
                if (color.0, color.1, color.2) == (BRIGHT.0, BRIGHT.1, BRIGHT.2))
        })
        .count();
    assert_eq!(dots, 10);
    assert!(!uses(&context, theme.accent));
}

#[test]
fn a_disabled_widget_keeps_its_disabled_colours() {
    let theme = Theme::dark();
    let context = drawn(theme.clone(), |ui| {
        ui.enabled(false, |ui| {
            ui.checkbox_with(
                Checkbox::new("Notify").style(toggle(Some(BRIGHT))),
                true,
                |_| (),
            );
            ui.radio_with(
                Radio::new("Quiet").style(toggle(Some(BRIGHT))),
                0,
                0,
                |_| (),
            );
            ui.switch(
                Switch::new("Wi-Fi").style(toggle(Some(BRIGHT))),
                true,
                |_| (),
            );
            ui.progress(
                Progress::new("Upload").style(bar_style().accent_color(BRIGHT)),
                Some(0.5),
            );
            ui.spinner(
                Spinner::new("Loading").style(
                    Style::default()
                        .width(Length::Px(24.0))
                        .height(Length::Px(24.0))
                        .accent_color(BRIGHT),
                ),
            );
            ui.slider_with(
                Slider::new("Volume").style(
                    Style::button()
                        .height(Length::Px(64.0))
                        .accent_color(BRIGHT),
                ),
                50.0,
                0.0..=100.0,
                1.0,
                |_| (),
            );
        });
    });
    let dots = |color: Color| {
        context.scene().primitives.iter().any(|primitive| {
            matches!(primitive, Primitive::Quad { color: c, .. }
                if (c.0, c.1, c.2) == (color.0, color.1, color.2))
        })
    };
    assert!(!dots(BRIGHT));
    assert!(!dots(theme.accent));
    assert!(!uses(&context, BRIGHT));
    assert!(!uses(&context, theme.accent));
}

#[test]
fn it_is_not_inherited() {
    let theme = Theme::dark();
    let context = drawn(theme.clone(), |ui| {
        ui.column(Style::default().accent_color(BRIGHT), |ui| {
            ui.checkbox("Notify", true, |_| ());
        });
    });
    assert_eq!(quads(&context, theme.accent).len(), 1);
    assert!(!uses(&context, BRIGHT));
}

fn people() -> TreeModel {
    TreeModel::new(
        (0..3)
            .map(|id| TreeItem::new(ItemId(id), format!("Row {id}")))
            .collect(),
    )
    .unwrap()
}

fn options(accent: Option<Color>) -> VirtualListOptions {
    VirtualListOptions {
        style: Style {
            accent_color: accent,
            ..Style::default()
        },
        ..VirtualListOptions::default()
    }
}

/// The bars drawn: two pixels wide quads, which nothing else of a list is.
fn bars(context: &Context) -> Vec<(Rect, Color)> {
    context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Quad {
                rect,
                color,
                radius,
            } if rect.width == 2.0 && *radius == 1.0 => Some((*rect, *color)),
            _ => None,
        })
        .collect()
}

fn selected() -> ListState {
    let mut state = ListState::default();
    state.select(Some(ItemId(1)));
    state
}

#[test]
fn the_bar_of_a_selected_row_is_drawn_in_the_accent_color_of_the_list() {
    let theme = Theme::dark();
    let model = people();
    let state = selected();
    let list = |accent| {
        let (model, state) = (&model, &state);
        drawn(theme.clone(), move |ui| {
            ui.keyed("list", |ui| {
                ui.virtual_list(model, state, options(accent), |_| ());
            });
        })
    };
    let at_rest = bars(&list(None));
    assert_eq!(at_rest.len(), 1);
    assert_eq!(at_rest[0].1, theme.accent);
    let tinted = bars(&list(Some(BRIGHT)));
    assert_eq!(tinted, [(at_rest[0].0, BRIGHT)]);
    // Transparent, it is not drawn at all.
    let context = list(Some(Color::TRANSPARENT));
    assert!(bars(&context).is_empty());
    assert!(!uses(&context, theme.accent));
    assert!(quads(&context, Color::TRANSPARENT).is_empty());
}

#[test]
fn the_bar_of_a_tree_and_of_a_grid_takes_the_accent_color_too() {
    let theme = Theme::dark();
    let model = people();
    let state = selected();
    let tree = |accent| {
        let (model, state) = (&model, &state);
        drawn(theme.clone(), move |ui| {
            ui.keyed("tree", |ui| {
                ui.tree_view(model, state, options(accent), |_| ());
            });
        })
    };
    assert_eq!(bars(&tree(Some(BRIGHT))).len(), 1);
    assert_eq!(bars(&tree(Some(BRIGHT)))[0].1, BRIGHT);
    assert!(bars(&tree(Some(Color::TRANSPARENT))).is_empty());
}

/// The check boxes in the rows of a list that shows no bar keep the accent.
#[test]
fn a_list_that_hides_its_bar_does_not_hide_the_ticks_in_its_rows() {
    let theme = Theme::dark();
    let model = people();
    let state = selected();
    let context = drawn(theme.clone(), |ui| {
        ui.keyed("list", |ui| {
            ui.virtual_list_with(
                &model,
                &state,
                options(Some(Color::TRANSPARENT)),
                |_| (),
                |ui, _, _, _| {
                    ui.checkbox("Done", true, |_| ());
                },
            );
        });
    });
    assert!(bars(&context).is_empty());
    assert_eq!(
        quads(&context, theme.accent).len(),
        3,
        "one fill in each row"
    );
}

#[test]
fn a_thumb_that_is_the_themes_accent_takes_the_accent_color() {
    // The thumb of the light theme is its accent; the dark theme's is white.
    for (theme, follows) in [(Theme::light(), true), (Theme::dark(), false)] {
        let name = theme.name.clone();
        let context = drawn(theme.clone(), |ui| {
            let style = Style {
                accent_color: Some(BRIGHT),
                width: Length::Px(280.0),
                height: Length::Px(64.0),
                padding: glassmere_core::kernel::SLIDER_INSET,
                ..Style::button()
            };
            ui.slider_with(
                Slider::new("Volume").style(style),
                50.0,
                0.0..=100.0,
                1.0,
                |_| (),
            );
        });
        let (thumb, filled) = if follows { (0, 2) } else { (1, 1) };
        assert_eq!(quads(&context, theme.thumb).len(), thumb, "{name}");
        assert_eq!(quads(&context, BRIGHT).len(), filled, "{name}");
    }
}
