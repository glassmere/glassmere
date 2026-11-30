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
    pub fn caret(at: usize) -> Self {
        Self {
            anchor: at,
            cursor: at,
        }
    }
    /// The selected chars as a range, whichever end is the anchor.
    pub fn range(self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }
    /// Whether nothing is selected.
    pub fn is_caret(self) -> bool {
        self.anchor == self.cursor
    }
}

/// Where a cursor goes, for the arrow, Home, End and Ctrl+arrow keys. Whether
/// the move extends the selection or collapses it is chosen where the motion
/// is applied. Across a run of vertical moves the cursor keeps the display
/// column it started from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    /// One grapheme cluster back, across a line break onto the end of the line before.
    Left,
    /// One grapheme cluster forward, across a line break onto the start of the next line.
    Right,
    /// To the start of the word, or run of punctuation, before the cursor, skipping spaces first.
    WordLeft,
    /// Past the word, or run of punctuation, at the cursor and the spaces after it.
    WordRight,
    /// First non-blank character, or column zero when already there.
    LineStart,
    /// The end of the line, before its line break.
    LineEnd,
    /// One line up. From the first line it goes to the start of the document.
    Up,
    /// One line down. From the last line it goes to the end of the document.
    Down,
    /// Up or down by this many lines, keeping the column.
    Lines(isize),
    /// The start of the document.
    DocumentStart,
    /// The end of the document.
    DocumentEnd,
}

/// What Tab inserts and how wide a tab character counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Indentation {
    /// The text one level of indentation is made of: what Tab inserts, what a new
    /// line adds after an opening bracket, and what Shift+Tab removes at most one
    /// of from a line. A single tab character (`"\t"`) indents with tabs.
    pub unit: String,
    /// How many display columns a tab character counts as when columns are
    /// measured, as vertical moves do to keep their column. A value of 0 counts as 1.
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
