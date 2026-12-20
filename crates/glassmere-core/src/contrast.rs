//! Checking a theme's colours against the WCAG 2 contrast minimums, for the
//! token pairs the built-in controls draw one on the other.

use crate::Theme;
use crate::animation::lerp_color;
use alloc::vec::Vec;
use glassmere_scene::Color;

/// The least contrast text needs against what it is drawn on: WCAG 2,
/// success criterion 1.4.3, level AA.
pub const MIN_TEXT_CONTRAST: f32 = 4.5;

/// The least contrast the parts of a control that show its state need, such
/// as the focus ring: WCAG 2, success criterion 1.4.11.
pub const MIN_NON_TEXT_CONTRAST: f32 = 3.0;

/// The token pairs the built-in controls draw one on the other: the
/// foreground token, the background token and the contrast it needs.
const PAIRS: [(&str, &str, f32); 39] = [
    // The bar that marks a selected row, over the selection's fill and beside
    // the rows: the fill alone is under 3:1 against them. The underline of the
    // selected tab is the same colour on the surface and the window, which the
    // link pairs below hold to more.
    ("accent", "selection", MIN_NON_TEXT_CONTRAST),
    ("accent", "row", MIN_NON_TEXT_CONTRAST),
    ("accent", "row-alternate", MIN_NON_TEXT_CONTRAST),
    ("text", "window", MIN_TEXT_CONTRAST),
    ("text", "surface", MIN_TEXT_CONTRAST),
    ("text", "popup", MIN_TEXT_CONTRAST),
    ("text", "control", MIN_TEXT_CONTRAST),
    ("text", "control-hover", MIN_TEXT_CONTRAST),
    ("text", "control-pressed", MIN_TEXT_CONTRAST),
    ("text", "selection", MIN_TEXT_CONTRAST),
    ("text", "highlight", MIN_TEXT_CONTRAST),
    ("text", "selection-inactive", MIN_TEXT_CONTRAST),
    ("text", "row", MIN_TEXT_CONTRAST),
    ("text", "row-alternate", MIN_TEXT_CONTRAST),
    ("text-muted", "window", MIN_TEXT_CONTRAST),
    ("text-muted", "surface", MIN_TEXT_CONTRAST),
    ("text-muted", "popup", MIN_TEXT_CONTRAST),
    ("text-muted", "row", MIN_TEXT_CONTRAST),
    ("text-muted", "row-alternate", MIN_TEXT_CONTRAST),
    // A link's text.
    ("accent", "window", MIN_TEXT_CONTRAST),
    ("accent", "surface", MIN_TEXT_CONTRAST),
    ("accent", "popup", MIN_TEXT_CONTRAST),
    ("focus", "window", MIN_NON_TEXT_CONTRAST),
    ("focus", "surface", MIN_NON_TEXT_CONTRAST),
    ("focus", "control", MIN_NON_TEXT_CONTRAST),
    // The groove of a progress bar and a slider, the body of a switch that is
    // off and the edge of a field show what state a control is in. In the
    // light theme this puts the accent fill on the groove at about 1.7:1:
    // 3:1 on the window and 3:1 for the accent on the groove cannot both
    // hold, and the groove is what has to be found.
    ("track", "window", MIN_NON_TEXT_CONTRAST),
    ("track", "surface", MIN_NON_TEXT_CONTRAST),
    // The edge of a field in a dialog or a popover.
    ("track", "popup", MIN_NON_TEXT_CONTRAST),
    // The knob of a slider.
    ("thumb", "window", MIN_NON_TEXT_CONTRAST),
    ("thumb", "surface", MIN_NON_TEXT_CONTRAST),
    // The text of a grid cell whose edit was refused, over `danger`.
    ("window", "danger", MIN_TEXT_CONTRAST),
    // The focus ring on a popup and a row, and a control's text in its muted
    // colour.
    ("focus", "popup", MIN_NON_TEXT_CONTRAST),
    ("focus", "row", MIN_NON_TEXT_CONTRAST),
    ("text-muted", "control", MIN_TEXT_CONTRAST),
    // The mark beside a toast's text, over the popup it is on.
    ("success", "popup", MIN_NON_TEXT_CONTRAST),
    ("warning", "popup", MIN_NON_TEXT_CONTRAST),
    ("danger", "popup", MIN_NON_TEXT_CONTRAST),
    // A field's error message.
    ("danger", "window", MIN_TEXT_CONTRAST),
    ("danger", "surface", MIN_TEXT_CONTRAST),
];

/// A pair of theme tokens whose colours are too alike for one to be read on
/// the other. [`Theme::contrast_issues`] returns them.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct ContrastIssue {
    /// The token drawn on top, such as `text-muted`.
    pub foreground: &'static str,
    /// The token it is drawn on, such as `surface`.
    pub background: &'static str,
    /// Their contrast ratio, from 1 to 21.
    pub ratio: f32,
    /// The ratio the pair needs: [`MIN_TEXT_CONTRAST`] for text,
    /// [`MIN_NON_TEXT_CONTRAST`] for the focus ring and the parts of a
    /// control that show its state.
    pub minimum: f32,
}

impl Theme {
    /// The token pairs the built-in controls draw one on the other whose
    /// contrast is below the WCAG 2 AA minimum: text on every background it
    /// appears on (4.5:1), a link's `accent` on the window, surfaces and
    /// popups (4.5:1), the accent bar of a selected row on the selection and
    /// on rows (3:1), the focus ring on the window, surfaces, controls,
    /// popups and rows (3:1), the `track` on the window, surfaces and popups
    /// and the `thumb` on the window and surfaces (3:1), the toast marks `success`, `warning` and `danger` on
    /// a popup (3:1), `danger` as an error message on the window and surfaces
    /// and `window` on `danger` (4.5:1). Empty for the built-in themes.
    /// Colours are compared as if opaque.
    ///
    /// Use it in a test of a custom theme or stylesheet, so that a token
    /// changed to a colour too close to its background fails there and not
    /// for the people who have to read it. Disabled text is not checked: WCAG
    /// asks no contrast of it.
    #[must_use]
    pub fn contrast_issues(&self) -> Vec<ContrastIssue> {
        PAIRS
            .iter()
            .filter_map(|&(foreground, background, minimum)| {
                let ratio = self
                    .token(foreground)?
                    .contrast_ratio(self.token(background)?);
                (ratio < minimum).then_some(ContrastIssue {
                    foreground,
                    background,
                    ratio,
                    minimum,
                })
            })
            .collect()
    }
}

/// What a mark drawn on the fill `accent` is drawn in, as the tick of a
/// check box or the knob of a switch that is on: the window's colour, which is
/// what the built-in themes have always drawn it in, unless that has less than
/// [`MIN_NON_TEXT_CONTRAST`] against `accent` and the theme's text colour is
/// better, as it is for a dark accent on a dark window.
pub(crate) fn on_accent(theme: &Theme, accent: Color) -> Color {
    let seen = |ink: Color| ink.contrast_ratio(accent);
    if seen(theme.window) >= MIN_NON_TEXT_CONTRAST || seen(theme.window) >= seen(theme.text) {
        theme.window
    } else {
        theme.text
    }
}

/// `top` blended over the opaque colour `under`, in linear light as the
/// renderers do: what shows where a translucent fill is drawn on another one.
pub(crate) fn over(top: Color, under: Color) -> Color {
    let (top, under) = (top.linear(), under.linear());
    let mix = |top_light: f32, under_light: f32| {
        encode(top_light * top[3] + under_light * (1.0 - top[3]))
    };
    Color(
        mix(top[0], under[0]),
        mix(top[1], under[1]),
        mix(top[2], under[2]),
        u8::MAX,
    )
}

/// The sRGB byte of a linear light.
fn encode(light: f32) -> u8 {
    let encoded = if light <= 0.003_130_8 {
        light * 12.92
    } else {
        1.055 * libm::powf(light, 1.0 / 2.4) - 0.055
    };
    libm::roundf(encoded * 255.0) as u8
}

/// `ink` taken toward white on a dark `under` and toward black on a light
/// one (the middle is where both reach [`MIN_TEXT_CONTRAST`] on any colour),
/// just far enough to be read on it at that contrast; `ink` itself when it
/// already can be. The step is found by bisection on the colour it gives, so
/// it holds for the rounded result. Syntax colours are chosen for the
/// background of their own theme and not for the fills a code editor draws
/// under text, so the editor passes each through this against what is under
/// it.
pub(crate) fn legible(ink: Color, under: Color) -> Color {
    if ink.contrast_ratio(under) >= MIN_TEXT_CONTRAST {
        return ink;
    }
    let to = if under.relative_luminance() < 0.18 {
        Color::WHITE
    } else {
        Color::rgb(0, 0, 0)
    };
    // The end of the range holds: white is 4.57:1 and black 4.6:1 from the
    // luminance 0.18, and each is farther from the colours on its side.
    let (mut near, mut far) = (0.0, 1.0);
    for _ in 0..8 {
        let step = (near + far) / 2.0;
        if lerp_color(ink, to, step).contrast_ratio(under) >= MIN_TEXT_CONTRAST {
            far = step;
        } else {
            near = step;
        }
    }
    let Color(r, g, b, _) = lerp_color(ink, to, far);
    Color(r, g, b, ink.3)
}

#[cfg(test)]
mod tests {
    use super::{MIN_NON_TEXT_CONTRAST, MIN_TEXT_CONTRAST, PAIRS};
    use crate::{TOKENS, Theme};

    /// WCAG 2 success criterion 1.4.6, level AAA: what the high-contrast
    /// themes give text instead of `MIN_TEXT_CONTRAST`.
    const ENHANCED_TEXT_CONTRAST: f32 = 7.0;

    /// Pairs only the high-contrast themes are held to, on top of `PAIRS`:
    /// the border (`track`) on the control and the popup's own on the popup,
    /// which the other themes draw faint on purpose, the text a control shows
    /// in the accent colour, and the status colours as text on the window.
    const HIGH_CONTRAST_ONLY: [(&str, &str, f32); 5] = [
        ("track", "control", MIN_NON_TEXT_CONTRAST),
        ("popup-border", "popup", MIN_NON_TEXT_CONTRAST),
        ("accent", "control", MIN_TEXT_CONTRAST),
        ("success", "window", MIN_TEXT_CONTRAST),
        ("warning", "window", MIN_TEXT_CONTRAST),
    ];

    /// The tokens no pair covers: WCAG asks no contrast of disabled text and
    /// the disabled fill, the scrim and the shadow are translucent layers
    /// over other colours, and the scroll thumb only repeats the scroll
    /// position (2.4:1 on the light window).
    const EXEMPT: [&str; 5] = [
        "control-disabled",
        "text-disabled",
        "scrollbar",
        "scrim",
        "shadow",
    ];

    #[test]
    fn ink_is_moved_only_as_far_as_it_needs_to_be_readable() {
        use super::{legible, over};
        use glassmere_scene::Color;
        let dark = Theme::dark();
        let (ink, alpha) = (Color(101, 115, 126, 200), Color(226, 232, 240, 16));
        // Already readable: untouched.
        assert_eq!(legible(Color::WHITE, dark.window), Color::WHITE);
        // A grey comment on the dark control is lifted, keeping its alpha.
        let under = over(alpha, dark.control);
        let lifted = legible(ink, under);
        assert!(lifted.contrast_ratio(under) >= MIN_TEXT_CONTRAST);
        assert!(lifted.0 > ink.0 && lifted.3 == 200);
        assert!(lifted.contrast_ratio(under) < MIN_TEXT_CONTRAST + 0.3);
        // On a light background it goes the other way.
        let light = Theme::light().control;
        let darkened = legible(Color(153, 153, 136, 255), light);
        assert!(darkened.contrast_ratio(light) >= MIN_TEXT_CONTRAST && darkened.0 < 153);
        // Even a mid grey on its own colour gets there.
        let mid = Color(120, 120, 120, 255);
        assert!(legible(mid, mid).contrast_ratio(mid) >= MIN_TEXT_CONTRAST);
        // A translucent fill is blended opaque, in linear light: half white
        // over black is 188 and not 128.
        assert_eq!(over(Color(255, 255, 255, 128), Color::rgb(0, 0, 0)).0, 188);
        assert_eq!(
            over(Color(255, 255, 255, 0), Color(10, 20, 30, 255)),
            Color(10, 20, 30, 255)
        );
        assert_eq!(
            over(Color(255, 255, 255, 255), Color(10, 20, 30, 255)),
            Color::WHITE
        );
    }

    #[test]
    fn text_on_a_row_under_the_pointer_is_as_readable_as_on_the_row() {
        for theme in [
            Theme::dark(),
            Theme::light(),
            Theme::high_contrast(),
            Theme::high_contrast_light(),
        ] {
            let high = theme.name.starts_with("high");
            for rest in [theme.row, theme.row_alternate] {
                let hover = crate::tree::row_hover(&theme, rest);
                assert_ne!(hover, rest, "{}: the hover shows", theme.name);
                for (ink, minimum) in [
                    (
                        theme.text,
                        if high {
                            ENHANCED_TEXT_CONTRAST
                        } else {
                            MIN_TEXT_CONTRAST
                        },
                    ),
                    (theme.text_muted, MIN_TEXT_CONTRAST),
                ] {
                    let ratio = ink.contrast_ratio(hover);
                    assert!(ratio >= minimum, "{}: {ratio:.2}", theme.name);
                }
            }
        }
    }

    #[test]
    fn every_colour_token_is_in_a_pair_or_exempt() {
        for token in TOKENS {
            let paired = PAIRS
                .iter()
                .chain(&HIGH_CONTRAST_ONLY)
                .any(|&(foreground, background, _)| token == foreground || token == background);
            assert!(
                paired != EXEMPT.contains(&token),
                "{token} must be in a pair or in EXEMPT, not both or neither"
            );
        }
    }

    #[test]
    fn the_high_contrast_themes_meet_the_enhanced_ratios() {
        for theme in [Theme::high_contrast(), Theme::high_contrast_light()] {
            for (foreground, background, minimum) in PAIRS.into_iter().chain(HIGH_CONTRAST_ONLY) {
                let minimum = if minimum == MIN_TEXT_CONTRAST {
                    ENHANCED_TEXT_CONTRAST
                } else {
                    minimum
                };
                let ratio = theme
                    .token(foreground)
                    .unwrap()
                    .contrast_ratio(theme.token(background).unwrap());
                assert!(
                    ratio >= minimum,
                    "{} {foreground} on {background}: {ratio:.2}, needs {minimum}",
                    theme.name
                );
            }
        }
    }
}
