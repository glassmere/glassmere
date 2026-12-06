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
