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
