//! Checking a theme's colours against the WCAG 2 contrast minimums, for the
//! token pairs the built-in controls draw one on the other.

use crate::Theme;
use alloc::vec::Vec;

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
