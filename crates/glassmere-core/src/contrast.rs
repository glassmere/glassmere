//! Checking a theme's colours against the WCAG 2 contrast minimums, for the
//! token pairs the built-in controls draw one on the other.

use crate::Theme;
use alloc::vec::Vec;

/// The least contrast text needs against what it is drawn on: WCAG 2,
/// success criterion 1.4.3, level AA.
pub const TEXT_CONTRAST: f32 = 4.5;

/// The least contrast the parts of a control that show its state need, such
/// as the focus ring: WCAG 2, success criterion 1.4.11.
pub const NON_TEXT_CONTRAST: f32 = 3.0;

/// The token pairs the built-in controls draw one on the other: the
/// foreground token, the background token and the contrast it needs.
const PAIRS: [(&str, &str, f32); 22] = [
    ("text", "window", TEXT_CONTRAST),
    ("text", "surface", TEXT_CONTRAST),
    ("text", "popup", TEXT_CONTRAST),
    ("text", "control", TEXT_CONTRAST),
    ("text", "control-hover", TEXT_CONTRAST),
    ("text", "control-pressed", TEXT_CONTRAST),
    ("text", "selection", TEXT_CONTRAST),
    ("text", "highlight", TEXT_CONTRAST),
    ("text", "selection-inactive", TEXT_CONTRAST),
    ("text", "row", TEXT_CONTRAST),
    ("text", "row-alternate", TEXT_CONTRAST),
    ("text-muted", "window", TEXT_CONTRAST),
    ("text-muted", "surface", TEXT_CONTRAST),
    ("text-muted", "popup", TEXT_CONTRAST),
    ("text-muted", "row", TEXT_CONTRAST),
    ("text-muted", "row-alternate", TEXT_CONTRAST),
    // A link's text.
    ("accent", "window", TEXT_CONTRAST),
    ("accent", "surface", TEXT_CONTRAST),
    ("accent", "popup", TEXT_CONTRAST),
    ("focus", "window", NON_TEXT_CONTRAST),
    ("focus", "surface", NON_TEXT_CONTRAST),
    ("focus", "control", NON_TEXT_CONTRAST),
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
    /// The ratio the pair needs: [`TEXT_CONTRAST`] for text,
    /// [`NON_TEXT_CONTRAST`] for the focus ring.
    pub minimum: f32,
}

impl Theme {
    /// The token pairs the built-in controls draw one on the other whose
    /// contrast is below the WCAG 2 AA minimum: text on every background it
    /// appears on (4.5:1), a link's `accent` on the window, surfaces and
    /// popups (4.5:1), and the focus ring on the window, surfaces and
    /// controls (3:1). Empty for the built-in themes. Colours are compared as
    /// if opaque.
    ///
    /// Use it in a test of a custom theme or stylesheet, so that a token
    /// changed to a colour too close to its background fails there and not
    /// for the people who have to read it. Disabled text is not checked: WCAG
    /// asks no contrast of it.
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
