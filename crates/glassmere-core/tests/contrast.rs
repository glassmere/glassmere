//! `Color::contrast_ratio` and `Theme::contrast_issues`.

use glassmere_core::{ContrastIssue, MIN_NON_TEXT_CONTRAST, MIN_TEXT_CONTRAST, StyleSheet, Theme};
use glassmere_scene::Color;

/// Within the rounding of `f32` arithmetic.
fn close(actual: f32, expected: f32) -> bool {
    (actual - expected).abs() < 1e-4
}

#[test]
fn contrast_ratios_follow_wcag() {
    let black = Color::rgb(0, 0, 0);
    assert!(close(Color::WHITE.contrast_ratio(black), 21.0));
    assert!(close(black.contrast_ratio(Color::WHITE), 21.0));
    assert!(close(black.contrast_ratio(black), 1.0));
    // #767676 on white is the classic grey that just passes AA.
    let grey = Color::rgb(0x76, 0x76, 0x76);
    let ratio = grey.contrast_ratio(Color::WHITE);
    assert!((ratio - 4.54).abs() < 0.01, "{ratio}");
    assert!(close(Color::WHITE.relative_luminance(), 1.0));
    assert!(close(black.relative_luminance(), 0.0));
    // Alpha does not count.
    assert!(close(Color(0, 0, 0, 0).contrast_ratio(Color::WHITE), 21.0));
}

#[test]
fn the_built_in_themes_meet_the_minimums() {
    assert_eq!(Theme::dark().contrast_issues(), []);
    assert_eq!(Theme::light().contrast_issues(), []);
    assert_eq!(Theme::high_contrast().contrast_issues(), []);
    assert_eq!(Theme::high_contrast_light().contrast_issues(), []);
}

#[test]
fn the_accent_that_marks_a_selection_shows_on_the_rows_and_the_tab_strip() {
    for theme in [
        Theme::dark(),
        Theme::light(),
        Theme::high_contrast(),
        Theme::high_contrast_light(),
    ] {
        for (name, background) in [
            ("selection", theme.selection),
            ("row", theme.row),
            ("row-alternate", theme.row_alternate),
            ("surface", theme.surface),
            ("window", theme.window),
        ] {
            let ratio = theme.accent.contrast_ratio(background);
            assert!(
                ratio >= MIN_NON_TEXT_CONTRAST,
                "{} accent on {name}: {ratio:.2}",
                theme.name
            );
        }
    }
}

/// A focused button in the accent has the ring and the fill the same colour in
/// two of the themes; the ring is told from the fill by a gap in the window's
/// colour, which each of them has to stand 3:1 from.
#[test]
fn the_focus_ring_and_the_accent_fill_each_show_against_the_window() {
    for theme in [
        Theme::dark(),
        Theme::light(),
        Theme::high_contrast(),
        Theme::high_contrast_light(),
    ] {
        for (name, color) in [("focus", theme.focus), ("accent", theme.accent)] {
            let ratio = color.contrast_ratio(theme.window);
            assert!(
                ratio >= MIN_NON_TEXT_CONTRAST,
                "{} {name} on window: {ratio:.2}",
                theme.name
            );
        }
    }
}

#[test]
fn an_accent_the_colour_of_the_selection_or_a_row_is_reported() {
    for background in ["selection", "row", "row-alternate"] {
        let mut theme = Theme::light();
        theme.set_token("accent", theme.token(background).unwrap());
        let pairs: Vec<_> = theme
            .contrast_issues()
            .iter()
            .map(|issue| (issue.foreground, issue.background))
            .collect();
        assert!(pairs.contains(&("accent", background)), "{pairs:?}");
    }
}

#[test]
fn the_track_and_the_thumb_of_the_built_in_themes_show_on_the_window_and_surface() {
    for theme in [
        Theme::dark(),
        Theme::light(),
        Theme::high_contrast(),
        Theme::high_contrast_light(),
    ] {
        for (name, token) in [("track", theme.track), ("thumb", theme.thumb)] {
            for background in [theme.window, theme.surface] {
                let ratio = token.contrast_ratio(background);
                assert!(
                    ratio >= MIN_NON_TEXT_CONTRAST,
                    "{} {name}: {ratio:.2}",
                    theme.name
                );
            }
        }
    }
}

#[test]
fn a_track_or_thumb_the_colour_of_the_window_is_reported() {
    for token in ["track", "thumb"] {
        let mut theme = Theme::light();
        theme.set_token(token, theme.window);
        let pairs: Vec<_> = theme
            .contrast_issues()
            .iter()
            .map(|issue| (issue.foreground, issue.background))
            .collect();
        assert!(pairs.contains(&(token, "window")), "{pairs:?}");
        assert!(pairs.contains(&(token, "surface")), "{pairs:?}");
    }
}

#[test]
fn a_status_colour_the_colour_of_its_background_is_reported() {
    for (token, background) in [
        ("success", "popup"),
        ("warning", "popup"),
        ("danger", "popup"),
        ("danger", "window"),
        ("focus", "row"),
    ] {
        let mut theme = Theme::dark();
        theme.set_token(token, theme.token(background).unwrap());
        let pairs: Vec<_> = theme
            .contrast_issues()
            .iter()
            .map(|issue| (issue.foreground, issue.background))
            .collect();
        assert!(pairs.contains(&(token, background)), "{pairs:?}");
    }
}

#[test]
fn a_token_too_close_to_its_background_is_reported() {
    let sheet =
        StyleSheet::parse("theme light\ntoken text-muted #b0b8c4\ntoken focus #eef0f3").unwrap();
    let theme = sheet.apply_to(&Theme::light());
    let issues = theme.contrast_issues();
    let pairs: Vec<_> = issues
        .iter()
        .map(|issue| (issue.foreground, issue.background))
        .collect();
    assert!(pairs.contains(&("text-muted", "surface")), "{pairs:?}");
    assert!(pairs.contains(&("focus", "window")), "{pairs:?}");
    assert!(pairs.iter().all(|(foreground, _)| *foreground != "text"));
    for ContrastIssue {
        ratio,
        minimum,
        foreground,
        ..
    } in &issues
    {
        assert!(ratio < minimum);
        let expected = if *foreground == "focus" {
            MIN_NON_TEXT_CONTRAST
        } else {
            MIN_TEXT_CONTRAST
        };
        assert_eq!(*minimum, expected);
    }
}

/// Inline code in a rich text and a rich editor, a code block, the header of
/// a property grid's group and the name on an image that failed to load:
/// text the built-in widgets draw on a fill of their own.
fn text_on_fills(ui: &mut glassmere_core::Ui<'_>, document: &glassmere_core::RichDocument) {
    use glassmere_core::{
        PropertyGridOptions, PropertyGridState, PropertyMsg, RichEditorOptions, RichText, Style,
    };
    ui.rich_text(
        &RichText::new().text("Call ").code("run()"),
        Style::default(),
        |_: String| (),
    );
    ui.rich_editor(
        document,
        RichEditorOptions {
            toolbar: false,
            ..RichEditorOptions::default()
        },
        |_| (),
    );
    ui.property_grid(
        &PropertyGridState::default(),
        PropertyGridOptions::new("Shape").filter(false),
        |_: PropertyMsg| (),
        |grid| grid.group("Layout", |grid| grid.text("Name", "Box")),
    );
    // Files need `std`.
    #[cfg(feature = "std")]
    ui.image_file(
        "missing.png",
        glassmere_core::ImageOptions::new("Photo").style(
            Style::default()
                .width(glassmere_core::Length::Px(120.0))
                .height(glassmere_core::Length::Px(40.0)),
        ),
    );
}

#[test]
fn text_on_a_fill_of_its_own_meets_the_text_minimum() {
    use glassmere_core::{Context, MonospaceMeasurer, RichDocument};
    use glassmere_scene::{Primitive, Size};
    let document = RichDocument::from_markdown("Use `run()` here.\n\n```\nlet a = 1;\n```");
    for theme in [
        Theme::dark(),
        Theme::light(),
        Theme::high_contrast(),
        Theme::high_contrast_light(),
    ] {
        // The high-contrast themes promise 7:1, WCAG AAA.
        let minimum = if theme.name.starts_with("high-contrast") {
            7.0
        } else {
            MIN_TEXT_CONTRAST
        };
        let mut context = Context::new();
        context.set_theme(theme.clone());
        let frame = |context: &mut Context| {
            context.run(Size::new(480.0, 900.0), &mut MonospaceMeasurer, |ui| {
                text_on_fills(ui, &document);
            });
        };
        frame(&mut context);
        #[cfg(feature = "std")]
        context.set_image_file(
            std::path::Path::new("missing.png"),
            Err("missing.png: not found".into()),
        );
        frame(&mut context);
        let primitives = &context.scene().primitives;
        let mut checked = 0;
        let mut low = Vec::new();
        for (at, primitive) in primitives.iter().enumerate() {
            let (Primitive::Text { rect, color, .. }
            | Primitive::StyledText { rect, color, .. }
            | Primitive::RichText { rect, color, .. }) = primitive
            else {
                continue;
            };
            // Every fill drawn before the text that it overlaps.
            for under in &primitives[..at] {
                let Primitive::Quad {
                    rect: fill,
                    color: under,
                    ..
                } = under
                else {
                    continue;
                };
                let overlap = rect.intersect(*fill);
                if overlap.width <= 0.0 || overlap.height <= 0.0 {
                    continue;
                }
                let ratio = color.contrast_ratio(*under);
                if ratio < minimum {
                    low.push(format!("{color:?} on {under:?}: {ratio:.2}"));
                }
                checked += 1;
            }
        }
        assert!(low.is_empty(), "{}: {low:#?}", theme.name);
        // The two code fills of the rich text and the editor, the code
        // block and the header at least, and the image with `std`.
        assert!(checked >= 4, "{}: {checked} fills checked", theme.name);
    }
}
