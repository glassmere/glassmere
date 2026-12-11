//! Text properties after inheritance: how a `Style` fills the ones it leaves
//! unset from its parent, and what measurement and paint read.

use super::*;

impl Style {
    /// Fills unset text properties from the parent's resolved values.
    #[must_use]
    #[inline]
    pub fn resolve_text(&self, inherited: &ResolvedText) -> ResolvedText {
        ResolvedText {
            foreground: self.foreground.unwrap_or(inherited.foreground),
            font_size: self.font_size.unwrap_or(inherited.font_size),
            font_family: self
                .font_family
                .clone()
                .unwrap_or_else(|| inherited.font_family.clone()),
            font_weight: self.font_weight.unwrap_or(inherited.font_weight),
            italic: self.italic.unwrap_or(inherited.italic),
            align: self.text_align.unwrap_or(inherited.align),
            line_height: self.line_height.unwrap_or(inherited.line_height),
            letter_spacing: self.letter_spacing.unwrap_or(inherited.letter_spacing),
            direction: self.direction.unwrap_or(inherited.direction),
            base_direction: self.base_direction.or(inherited.base_direction),
        }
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
            font_size: theme.font_size,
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
