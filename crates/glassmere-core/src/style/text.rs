//! Text properties after inheritance: how a `Style` fills the ones it leaves
//! unset from its parent, and what measurement and paint read.

use super::*;

impl Style {
    /// Fills unset text properties from the parent's resolved values.
    #[must_use]
    #[inline]
    pub fn resolve_text(&self, inherited: &ResolvedText) -> ResolvedText {
        // A size that is not finite, as a division by zero gives, is not one,
        // and a huge one is held where text still has finite bounds.
        let usable = |value: Option<f32>| {
            value
                .filter(|value| value.is_finite())
                .map(|value| value.clamp(-1e6, 1e6))
        };
        ResolvedText {
            foreground: self.foreground.unwrap_or(inherited.foreground),
            font_size: usable(self.font_size).unwrap_or(inherited.font_size),
            font_family: self
                .font_family
                .clone()
                .unwrap_or_else(|| inherited.font_family.clone()),
            font_weight: self.font_weight.unwrap_or(inherited.font_weight),
            italic: self.italic.unwrap_or(inherited.italic),
            align: self.text_align.unwrap_or(inherited.align),
            line_height: usable(self.line_height).unwrap_or(inherited.line_height),
            letter_spacing: usable(self.letter_spacing).unwrap_or(inherited.letter_spacing),
            direction: self.direction.unwrap_or(inherited.direction),
            base_direction: self.base_direction.or(inherited.base_direction),
        }
    }

    /// A number for the text properties a child inherits through this style,
    /// made from `above`, the number for what this style inherits itself. It
    /// is the same while the text properties set on the way down are, and a
    /// style that sets none, as most do, passes `above` on. Its lowest bit
    /// says whether the child is read from the right, as `resolve_text`
    /// will find: the number for the root says it of the window.
    #[inline]
    pub(crate) fn inherited_text(&self, above: u64) -> u64 {
        use core::hash::{Hash, Hasher};
        if self.foreground.is_none()
            && self.font_size.is_none()
            && self.font_family.is_none()
            && self.font_weight.is_none()
            && self.italic.is_none()
            && self.text_align.is_none()
            && self.line_height.is_none()
            && self.letter_spacing.is_none()
            && self.direction.is_none()
            && self.base_direction.is_none()
        {
            return above;
        }
        let bits = |value: Option<f32>| value.map(f32::to_bits);
        let rtl = |direction: Option<Direction>| direction.map(|d| d == Direction::Rtl);
        let mut hasher = crate::collections::StableHasher::new();
        (above, self.foreground.map(|Color(r, g, b, a)| [r, g, b, a])).hash(&mut hasher);
        (bits(self.font_size), &self.font_family, self.font_weight).hash(&mut hasher);
        (self.italic, self.text_align, bits(self.line_height)).hash(&mut hasher);
        (bits(self.letter_spacing), rtl(self.direction)).hash(&mut hasher);
        rtl(self.base_direction).hash(&mut hasher);
        let from_right = rtl(self.direction).map_or(above & 1, u64::from);
        hasher.finish() & !1 | from_right
    }
}

/// Concrete text properties after inheritance; what measurement and paint use.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct ResolvedText {
    /// The text colour.
    pub foreground: Color,
    /// The text size in logical pixels.
    pub font_size: f32,
    /// The font family.
    pub font_family: FontFamily,
    /// The font weight on the usual 100 to 900 scale; 400 is regular, 700 bold.
    pub font_weight: u16,
    /// Whether the text is italic.
    pub italic: bool,
    /// Where lines of text sit between the edges of their box; see
    /// `Style::text_align`.
    pub align: TextAlign,
    /// The height of a line as a multiple of the font size.
    pub line_height: f32,
    /// Extra advance after every character in logical pixels; negative
    /// tightens.
    pub letter_spacing: f32,
    /// The reading direction, left to right or right to left.
    pub direction: Direction,
    /// A paragraph direction the application forced.
    pub base_direction: Option<Direction>,
}

impl ResolvedText {
    /// The text properties at the top of the tree: the theme's text colour,
    /// font size and family, regular weight, no italic, aligned to the start, a
    /// line height of 1.4, no letter spacing, left to right and no forced
    /// paragraph direction.
    #[must_use]
    pub fn from_theme(theme: &Theme) -> Self {
        Self {
            foreground: theme.text,
            font_size: match theme.font_size {
                size if size.is_finite() => size.clamp(-1e6, 1e6),
                _ => Theme::light().font_size,
            },
            font_family: theme.font_family.clone(),
            font_weight: 400,
            italic: false,
            align: TextAlign::Start,
            line_height: 1.4,
            letter_spacing: 0.0,
            direction: Direction::Ltr,
            base_direction: None,
        }
    }

    /// Whether the reading direction is right to left.
    #[must_use]
    pub fn rtl(&self) -> bool {
        self.direction == Direction::Rtl
    }

    /// The direction a paragraph reads in: the forced one, else the node's.
    pub(crate) fn paragraph_rtl(&self) -> bool {
        self.base_direction
            .map_or_else(|| self.rtl(), |base| base == Direction::Rtl)
    }

    /// The text style for shaping a run with these properties, wrapped as
    /// `wrap` says.
    #[must_use]
    pub fn text_style(&self, wrap: TextWrap) -> TextStyle {
        TextStyle {
            font_size: self.font_size,
            family: self.font_family.clone(),
            weight: self.font_weight,
            italic: self.italic,
            align: self.align,
            line_height: self.line_height,
            letter_spacing: self.letter_spacing,
            wrap,
            rtl: self.rtl(),
            base: self.base_direction.map(|base| base == Direction::Rtl),
        }
    }
}
