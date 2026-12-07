//! The caret, the movements and the indentation that text editors share,
//! apart from the document that holds the text.
use alloc::string::String;
use core::ops::Range;

/// A caret (`anchor == cursor`) or a directed range, in chars.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// The end that stays put when the selection is extended, as a char offset.
    pub anchor: usize,
    /// The end that moves, where the caret is drawn, as a char offset.
    pub cursor: usize,
}

impl Selection {
    /// A caret at char offset `at`: a selection with nothing selected.
    #[must_use]
    pub fn caret(at: usize) -> Self {
        Self {
            anchor: at,
            cursor: at,
        }
    }
    /// The selected chars as a range, whichever end is the anchor.
    #[must_use]
    pub fn range(self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }
    /// Whether nothing is selected.
    #[must_use]
    pub fn is_caret(self) -> bool {
        self.anchor == self.cursor
    }
}

/// Where a cursor goes. A text area asks for these from the arrow keys, Home,
/// End, Page Up and Page Down, and for a word at a time from Ctrl+Left and
/// Ctrl+Right (Alt on macOS). Whether the move extends the selection or
/// collapses it is chosen where the motion is applied. Across a run of
/// vertical moves the cursor keeps the display column it started from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    /// One grapheme cluster back, across a line break onto the end of the line before.
    Left,
    /// One grapheme cluster forward, across a line break onto the start of the next line.
    Right,
    /// To the start of the word, or run of punctuation, before the cursor, skipping whitespace (line breaks included) first.
    WordLeft,
    /// Past the word, or run of punctuation, at the cursor, then past the whitespace (line breaks included) after it.
    WordRight,
    /// First non-blank character, or column zero when already there.
    LineStart,
    /// The end of the line, before its line break.
    LineEnd,
    /// One line up. From the first line it goes to the start of the document.
    Up,
    /// One line down. From the last line it goes to the end of the document.
    Down,
    /// Up or down by this many lines (up when negative), keeping the column. Past
    /// the first or last line it goes to the start or the end of the document.
    Lines(isize),
    /// The start of the document.
    DocumentStart,
    /// The end of the document.
    DocumentEnd,
}

/// What one level of indentation is, and where the tab stops are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Indentation {
    /// The text one level of indentation is made of. If a selection spans lines,
    /// Tab puts it at the start of each non-empty line the selections cover.
    /// Otherwise Tab replaces each selection with spaces up to the next multiple
    /// of as many columns as `unit` has chars, or with a tab character when
    /// `unit` is exactly `"\t"`. A new line after an opening bracket gets one more
    /// of it. Shift+Tab removes a leading tab character, or else up to as many
    /// leading spaces as `unit` has chars.
    pub unit: String,
    /// The distance between tab stops in display columns: a tab character moves to
    /// the next multiple of it. Display columns are measured this way where
    /// vertical moves keep their column and where Tab pads with spaces. A value of
    /// 0 counts as 1.
    pub tab_width: usize,
}

impl Default for Indentation {
    fn default() -> Self {
        Self {
            unit: "    ".into(),
            tab_width: 4,
        }
    }
}
