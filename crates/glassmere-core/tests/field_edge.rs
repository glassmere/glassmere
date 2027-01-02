//! The edge a text field, text area, combo box and rich editor have at rest,
//! and how a disabled one looks.

use glassmere_core::{
    Action, Button, CodeEditorOptions, ComboBox, Context, Date, Diagnostic, Event, FindState,
    FormField, MIN_NON_TEXT_CONTRAST, MonospaceMeasurer, NumberOptions, RichDocument,
    RichEditorOptions, Severity, Style, TextDocument, TextEdit, TextInput, TextMove, Theme, Time,
    Ui,
};
use glassmere_scene::{Color, Primitive, Size};
use glassmere_widgets::{ColorPicker, DatePicker, TimeInput, UiWidgets};

fn themes() -> [Theme; 4] {
    [
        Theme::dark(),
        Theme::light(),
        Theme::high_contrast(),
        Theme::high_contrast_light(),
    ]
}

/// A text field, a combo box, a text area and a rich editor, and a button
/// to show it is not outlined, enabled or not.
fn view(ui: &mut Ui<'_>, enabled: bool) {
    let text = TextDocument::from_text("Some text");
    let rich = RichDocument::from_markdown("Some text");
    ui.enabled(enabled, |ui| {
        ui.column(Style::default().gap(8.0), |ui| {
            ui.keyed("input", |ui| {
                ui.text_input(TextInput::new("Name").placeholder("Type"), "", |_| ());
            });
            ui.keyed("typed", |ui| {
                ui.text_input("Typed", "Ada", |_| ());
            });
            ui.keyed("combo", |ui| {
                ui.combo_box(ComboBox::new("Theme"), 0, &["Dark", "Light"], |_| ());
            });
            ui.keyed("area", |ui| {
                ui.text_area(&text, CodeEditorOptions::default(), |_| ());
            });
            ui.keyed("rich", |ui| {
                ui.rich_editor(
                    &rich,
                    RichEditorOptions {
                        toolbar: false,
                        ..RichEditorOptions::default()
                    },
                    |_| (),
                );
            });
            ui.keyed("button", |ui| ui.button(Button::new("Go")));
        });
    });
}

/// How many fields `view` declares.
const FIELDS: usize = 5;

fn context(theme: Theme, high_contrast: bool) -> Context {
    let mut context = Context::new();
    context.set_theme(theme);
    context.set_high_contrast(high_contrast);
    context
}

fn run(context: &mut Context, enabled: bool) {
    context.run(Size::new(400.0, 800.0), &mut MonospaceMeasurer, |ui| {
        view(ui, enabled);
    });
}

/// The width and colour of each stroked path, in drawing order.
fn strokes(context: &Context) -> Vec<(f32, Color)> {
    context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Path {
                stroke: Some(stroke),
                ..
            } => Some((stroke.width, stroke.color)),
            _ => None,
        })
        .collect()
}

fn drawn_in(context: &Context, color: Color) -> usize {
    strokes(context)
        .iter()
        .filter(|(_, stroke)| *stroke == color)
        .count()
}

/// The colours of the quads.
fn fills(context: &Context) -> Vec<Color> {
    context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Quad { color, .. } => Some(*color),
            _ => None,
        })
        .collect()
}

/// The colours text is drawn in.
fn inks(context: &Context) -> Vec<Color> {
    context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Text { color, .. }
            | Primitive::StyledText { color, .. }
            | Primitive::RichText { color, .. } => Some(*color),
            _ => None,
        })
        .collect()
}

#[test]
fn a_field_has_a_one_pixel_edge_that_shows_on_the_window_and_surface() {
    for theme in themes() {
        let mut context = context(theme.clone(), false);
        run(&mut context, true);
        let edges: Vec<_> = strokes(&context)
            .into_iter()
            .filter(|(_, color)| *color == theme.track)
            .collect();
        assert_eq!(edges.len(), FIELDS, "{}", theme.name);
        assert!(edges.iter().all(|(width, _)| *width == 1.0), "{edges:?}");
        // A field in a dialog or popover sits on the popup.
        for background in [theme.window, theme.surface, theme.popup] {
            let ratio = theme.track.contrast_ratio(background);
            assert!(
                ratio >= MIN_NON_TEXT_CONTRAST,
                "{}: the edge is {ratio:.2}:1",
                theme.name
            );
        }
    }
}

#[test]
fn high_contrast_borders_every_control_two_pixels_wide() {
    for theme in [Theme::high_contrast(), Theme::high_contrast_light()] {
        let mut context = context(theme.clone(), true);
        run(&mut context, true);
        let edges: Vec<_> = strokes(&context)
            .into_iter()
            .filter(|(_, color)| *color == theme.track)
            .collect();
        // The fields and the button.
        assert_eq!(edges.len(), FIELDS + 1, "{}", theme.name);
        assert!(edges.iter().all(|(width, _)| *width == 2.0), "{edges:?}");
    }
}

#[test]
fn a_style_with_a_border_colour_has_no_edge_of_the_themes() {
    let mut context = Context::new();
    let track = context.theme().track;
    let own = Color::rgb(200, 0, 120);
    context.run(Size::new(400.0, 200.0), &mut MonospaceMeasurer, |ui| {
        ui.column(Style::default().gap(8.0), |ui| {
            // No border width: the colour alone leaves the field unframed.
            ui.keyed("plain", |ui| {
                ui.text_input(
                    TextInput::new("Plain").style(Style::button().border_color(own)),
                    "",
                    |_| (),
                );
            });
            ui.keyed("framed", |ui| {
                ui.text_input(
                    TextInput::new("Framed").style(Style::button().border(2.0).border_color(own)),
                    "",
                    |_| (),
                );
            });
        });
    });
    assert_eq!(drawn_in(&context, track), 0);
    assert_eq!(drawn_in(&context, own), 1);
}

#[test]
fn the_focus_ring_and_the_error_outline_are_drawn_over_the_edge() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut context = context(theme.clone(), false);
        let form = |ui: &mut Ui<'_>| {
            ui.keyed("page", |ui| {
                ui.column(Style::default().gap(8.0), |ui| {
                    ui.keyed("plain", |ui| {
                        ui.text_input("Plain", "", |_| ());
                    });
                    ui.keyed("email", |ui| {
                        ui.form_field(FormField::new("Email").error("Wrong".to_owned()), |ui| {
                            ui.keyed("input", |ui| {
                                ui.text_input("Email", "ada@", |_| ());
                            });
                        });
                    });
                });
            });
        };
        context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, form);
        // The error outline over the edge of the second field.
        let all = strokes(&context);
        let edge = all.iter().rposition(|(_, c)| *c == theme.track).unwrap();
        let outline = all.iter().position(|(_, c)| *c == theme.danger).unwrap();
        assert!(edge < outline, "{}: {all:?}", theme.name);
        assert_eq!(all[outline].0, 1.5);
        // The ring over the edge of the first, and the outline gives way.
        let plain = context.find(&["page", "plain"]).unwrap();
        context.action(plain, Action::Focus);
        context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, form);
        let all = strokes(&context);
        let edge = all.iter().position(|(_, c)| *c == theme.track).unwrap();
        let ring = all.iter().position(|(_, c)| *c == theme.focus).unwrap();
        assert!(edge < ring, "{}: {all:?}", theme.name);
        assert_eq!(all[ring].0, 2.0, "the ring is thicker than the edge");

        // The ring of the errored field takes the outline's place.
        let email = context.find(&["page", "email", "input"]).unwrap();
        context.action(email, Action::Focus);
        context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, form);
        let danger: Vec<f32> = strokes(&context)
            .into_iter()
            .filter(|(_, color)| *color == theme.danger)
            .map(|(width, _)| width)
            .collect();
        assert_eq!(danger, [2.0], "{}: the ring and no outline", theme.name);
    }
}

#[test]
fn the_error_outline_stays_while_a_focused_field_draws_no_ring() {
    let mut context = Context::new();
    let form = |ui: &mut Ui<'_, ()>| {
        ui.keyed("email", |ui| {
            ui.form_field(FormField::new("Email").error("Wrong".to_owned()), |ui| {
                ui.keyed("input", |ui| {
                    let bare = Style::button().no_focus_ring();
                    ui.text_input(TextInput::new("Email").style(bare), "ada@", |_| ());
                });
            });
        });
    };
    context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, form);
    let email = context.find(&["email", "input"]).unwrap();
    context.action(email, Action::Focus);
    context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, form);
    assert_eq!(context.focused(), Some(email));
    let danger = context.theme().danger;
    let outline = strokes(&context).into_iter().find(|(_, c)| *c == danger);
    assert_eq!(outline.map(|(width, _)| width), Some(1.5));
}

#[test]
fn a_disabled_field_has_the_disabled_fill_text_and_a_dimmer_edge() {
    for theme in themes() {
        let high_contrast = theme.name.starts_with("high-contrast");
        let mut live = context(theme.clone(), high_contrast);
        run(&mut live, true);
        let mut off = context(theme.clone(), high_contrast);
        run(&mut off, false);
        let name = &theme.name;
        // The fill: the controls' on a live field, the disabled one's here.
        let live_fills = fills(&live);
        let off_fills = fills(&off);
        let count = |fills: &[Color], color| fills.iter().filter(|c| **c == color).count();
        // The fields and the button.
        assert_eq!(count(&live_fills, theme.control), FIELDS + 1, "{name}");
        assert_eq!(
            count(&off_fills, theme.control_disabled),
            FIELDS + 1,
            "{name}"
        );
        // The high-contrast themes give both the one colour.
        if theme.control != theme.control_disabled {
            assert_eq!(count(&off_fills, theme.control), 0, "{name}");
        }
        // The text, the placeholder and the combo box's choice included.
        let ink = inks(&off);
        assert!(!ink.is_empty());
        assert!(
            ink.iter().all(|color| *color == theme.text_disabled),
            "{name}: {ink:?}"
        );
        // The edge is no longer the theme's but it is there, and fainter.
        let edges = strokes(&off);
        assert_eq!(
            drawn_in(&off, theme.track),
            usize::from(high_contrast),
            "{name}"
        );
        let dim = edges
            .iter()
            .map(|(_, color)| *color)
            .find(|color| *color != theme.track)
            .unwrap();
        assert!(
            dim.contrast_ratio(theme.window) < theme.track.contrast_ratio(theme.window),
            "{name}"
        );
        assert_eq!(
            edges.iter().filter(|(_, color)| *color == dim).count(),
            FIELDS,
            "{name}"
        );
    }
}

#[test]
fn a_disabled_field_shows_no_selection_or_caret() {
    let theme = Theme::dark();
    let mut context = context(theme.clone(), false);
    let declare = |context: &mut Context, enabled: bool| {
        context.run(Size::new(400.0, 200.0), &mut MonospaceMeasurer, |ui| {
            ui.enabled(enabled, |ui| {
                ui.keyed("input", |ui| {
                    ui.text_input("Name", "Ada Lovelace", |_| ());
                });
            });
        });
    };
    declare(&mut context, true);
    let input = context.find(&["input"]).unwrap();
    context.action(input, Action::Focus);
    context.event(Event::Text(TextEdit::SelectAll));
    declare(&mut context, true);
    let highlight = |context: &Context| {
        fills(context)
            .into_iter()
            .filter(|color| [theme.highlight, theme.selection_inactive].contains(color))
            .count()
    };
    assert_eq!(highlight(&context), 1, "a selection in the live field");
    let carets = |context: &Context| {
        fills(context)
            .into_iter()
            .filter(|color| *color == theme.text)
            .count()
    };
    // Collapsing the selection leaves the caret, drawn in the text colour.
    context.event(Event::Text(TextEdit::Move {
        direction: TextMove::End,
        select: false,
        word: false,
    }));
    declare(&mut context, true);
    assert_eq!(highlight(&context), 0, "no selection, only the caret");
    assert_eq!(carets(&context), 1, "a caret in the live field");
    context.event(Event::Text(TextEdit::SelectAll));
    declare(&mut context, true);
    declare(&mut context, false);
    assert_eq!(highlight(&context), 0, "none once it is disabled");
    assert_eq!(carets(&context), 0, "no caret");
}

#[test]
fn a_disabled_code_editor_paints_no_search_or_bracket_marks_but_keeps_its_diagnostics() {
    let theme = Theme::dark();
    let mut context = context(theme.clone(), false);
    let text = TextDocument::from_text("(Some) text, Some");
    let mut find = FindState::default();
    find.open = true;
    find.query = "Some".into();
    let diagnostics = [Diagnostic {
        range: 12..16,
        severity: Severity::Error,
        message: "oops".into(),
    }];
    let declare = |context: &mut Context, enabled: bool| {
        context.run(Size::new(400.0, 200.0), &mut MonospaceMeasurer, |ui| {
            ui.enabled(enabled, |ui| {
                ui.code_editor(
                    &text,
                    CodeEditorOptions {
                        find: Some(&find),
                        diagnostics: &diagnostics,
                        match_brackets: true,
                        ..CodeEditorOptions::default()
                    },
                    |_| (),
                );
            });
        });
    };
    let count = |context: &Context, color: Color| {
        fills(context).into_iter().filter(|c| *c == color).count()
    };
    let bracket = Color(theme.text.0, theme.text.1, theme.text.2, 28);
    let found = Color(theme.text.0, theme.text.1, theme.text.2, 24);
    let error = Color(229, 83, 75, 255);
    declare(&mut context, true);
    declare(&mut context, true);
    assert_eq!(count(&context, found), 2, "two matches");
    assert_eq!(count(&context, bracket), 2, "both brackets");
    let underlined = count(&context, error);
    assert!(underlined > 0, "the diagnostic is drawn");
    declare(&mut context, false);
    declare(&mut context, false);
    assert_eq!(count(&context, found), 0, "no matches");
    assert_eq!(count(&context, bracket), 0, "no bracket marks");
    assert_eq!(count(&context, error), underlined, "the diagnostic stays");
}

#[test]
fn a_disabled_rich_editor_washes_out_its_marks_and_keeps_its_code_readable() {
    let rich = RichDocument::from_markdown(
        "Some `inline` text\n\n- one\n- two\n\n1. first\n\n> quoted\n\n```\nlet code = 1;\n```\n",
    );
    for theme in themes() {
        let mut context = context(theme.clone(), theme.name.starts_with("high-contrast"));
        context.run(Size::new(400.0, 600.0), &mut MonospaceMeasurer, |ui| {
            ui.enabled(false, |ui| {
                ui.rich_editor(
                    &rich,
                    RichEditorOptions {
                        toolbar: false,
                        ..RichEditorOptions::default()
                    },
                    |_| (),
                );
            });
        });
        let name = &theme.name;
        // The text, the bullets and the numbers are all the disabled colour.
        let ink = inks(&context);
        assert!(ink.len() > 4, "{name}: {ink:?}");
        assert!(
            ink.iter().all(|color| *color == theme.text_disabled),
            "{name}: {ink:?}"
        );
        // The quote's bar is in the text's colour.
        let fills = fills(&context);
        assert!(!fills.contains(&theme.accent), "{name}: the quote bar");
        assert!(
            fills.contains(&theme.text_disabled),
            "{name}: the quote bar"
        );
        // What is behind the code is not the editor's fill, and the text on it shows.
        let panels: Vec<_> = fills
            .iter()
            .filter(|color| ![theme.control_disabled, theme.text_disabled].contains(color))
            .collect();
        assert_eq!(
            panels.len(),
            2,
            "{name}: the inline code and the code block"
        );
        for panel in panels {
            let ratio = theme.text_disabled.contrast_ratio(*panel);
            assert!(
                ratio >= 2.0,
                "{name}: disabled text is {ratio:.2}:1 on code"
            );
        }
    }
}

#[test]
fn the_fields_built_from_these_are_outlined_too() {
    let mut context = Context::new();
    let track = context.theme().track;
    let edges = |context: &mut Context, view: fn(&mut Ui<'_>)| {
        context.run(Size::new(400.0, 600.0), &mut MonospaceMeasurer, view);
        drawn_in(context, track)
    };
    let number = edges(&mut context, |ui| {
        ui.number_input("Count", 12.0, NumberOptions::default(), |_| ());
    });
    let date = edges(&mut context, |ui| {
        ui.date_picker(DatePicker::new("Date"), Date::new(2026, 9, 21), |_| ());
    });
    let typed_date = edges(&mut context, |ui| {
        ui.date_input(DatePicker::new("Date"), Date::new(2026, 9, 21), |_| ());
    });
    let time = edges(&mut context, |ui| {
        ui.time_input(TimeInput::new("Time"), Time::new(7, 30, 0), |_| ());
    });
    // The hex field, and nothing else of the picker.
    let colour = edges(&mut context, |ui| {
        ui.color_picker(ColorPicker::new("Accent"), Color::rgb(37, 99, 235), |_| ());
    });
    // The typed date's calendar button is a combo box, so it has one too.
    assert_eq!(
        [number, date, typed_date, time, colour],
        [1, 1, 2, 1, 1],
        "number, date picker, date field, time field and colour picker"
    );
}
