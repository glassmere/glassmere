//! Editing state of a single-line text field, and the selection of a
//! selectable label: text, selection, input-method composition, undo history
//! and the shaped geometry the caret moves in. The public types are the edits
//! a host sends ([`TextEdit`], [`TextMove`]); `Editor` applies them. Offsets
//! are byte offsets, kept on grapheme boundaries. Multi-line editing is in
//! `document` and `text_area`.
use alloc::borrow::ToOwned;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use core::ops::Range;
use glassmere_scene::{Affinity, Point, Rect, TextGeometry, TextMeasurer, TextStyle, TextWrap};
use unicode_segmentation::UnicodeSegmentation;

/// What the Left and Right arrow keys mean in bidirectional text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum CaretMovement {
    /// Left is left on screen, across direction boundaries.
    #[default]
    Visual,
    /// Left is backward in the text, whichever way that looks.
    Logical,
}

/// Where a caret goes in a text field, for [`TextEdit::Move`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TextMove {
    /// One step to the left: over a grapheme cluster, or, when the field is shaped and [`CaretMovement`] is `Visual`, to the next cluster on the left of the screen, which can be later or earlier in the text in bidirectional text.
    Left,
    /// One step to the right, with the same rule as `Left`.
    Right,
    /// The start of the line the caret is on, which in a single-line input is the start of the text. A text area goes to the first non-blank character of the line, or to column zero when it is there already.
    Start,
    /// The end of the line the caret is on, which in a single-line input is the end of the text.
    End,
    /// The start of the text. In single-line inputs it is the same as `Start`.
    DocumentStart,
    /// The end of the text. In single-line inputs it is the same as `End`.
    DocumentEnd,
}

/// One edit of a text field, as a host sends it to the field that has the keyboard
/// focus. The offsets of `Select` are byte offsets into the field's text. A single-line
/// input turns line breaks and tabs in the text it takes (typed, committed or
/// composed) into spaces and drops other control characters.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum TextEdit {
    /// Type this text, replacing the selection. A text input also ends any composition.
    Insert(String),
    /// Paste this text, replacing the selection. Every field takes it as it takes [`Insert`](Self::Insert), but a code editor with auto-close does not close a bracket or a quote that is all of it, as it does one that is typed.
    Paste(String),
    /// Delete the selection, or else the grapheme before the caret.
    Backspace {
        /// Delete back to the start of the word before the caret instead of one grapheme. What counts as a word depends on the field.
        word: bool,
    },
    /// Delete the selection, or else the grapheme after the caret.
    Delete {
        /// Delete forward to the end of the word after the caret instead of one grapheme. What counts as a word depends on the field.
        word: bool,
    },
    /// Move the caret.
    Move {
        /// Where to move.
        direction: TextMove,
        /// Keep the anchor and extend the selection to the new caret place, instead of collapsing the selection there. Without it, Left and Right collapse a selection to its edge on that side.
        select: bool,
        /// Move by a word instead of a grapheme. Only `Left` and `Right` take it.
        word: bool,
    },
    /// Select the whole text.
    SelectAll,
    /// Select from `anchor` to `cursor`, byte offsets that are moved back to a grapheme boundary when they are not on one, and to the end of the text when they are past it. Only text inputs act on it.
    Select {
        /// The end of the selection that stays put.
        anchor: usize,
        /// The end of the selection that holds the caret.
        cursor: usize,
    },
    /// Undo the latest change of the text.
    Undo,
    /// Redo the change that was last undone.
    Redo,
    /// The text an input method is composing. A text input shows it in place of the selection; a text area shows it at the caret. It is not part of the text until [`Commit`](Self::Commit). Empty `text` ends the composition.
    Preedit {
        /// The composition so far.
        text: String,
        /// The input method's selection inside `text`, as byte offsets into it, or `None`. A text input draws the caret at the second offset; text areas ignore it.
        selection: Option<(usize, usize)>,
    },
    /// Finish a composition with this text, which replaces the selection and becomes part of the text.
    Commit(String),
    /// Drop the composition without inserting anything.
    CancelComposition,
}

/// A selection in a text field: a caret when `anchor` and `cursor` are equal,
/// otherwise the text between them. Both are byte offsets into the field's text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextSelection {
    /// The end of the selection that stays put when it is extended.
    pub anchor: usize,
    /// The end of the selection that moves, where the caret is.
    pub cursor: usize,
}

impl TextSelection {
    /// The selected bytes as a range, whichever end is the anchor.
    #[must_use]
    pub fn range(self) -> Range<usize> {
        self.anchor.min(self.cursor)..self.anchor.max(self.cursor)
    }
}

/// One undo or redo step: the whole text and selection as they were.
#[derive(Clone)]
struct Snapshot {
    text: String,
    selection: TextSelection,
}

/// The text an input method is composing: shown in place of the selection,
/// not part of the text until it is committed.
#[derive(Clone, Debug, PartialEq)]
struct Composition {
    text: String,
    selection: Option<(usize, usize)>,
}

/// What `prepare` read when it last found everything in place: floats by
/// their bits, so that equal means the same.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Settled {
    selection: TextSelection,
    affinity: Affinity,
    width: u32,
    rtl: bool,
    scroll_x: u32,
    align_x: u32,
}

/// The editing state a text field's node keeps between frames. A selectable
/// label has one too, for its selection, and never edits it.
pub(crate) struct Editor {
    pub text: String,
    pub selection: TextSelection,
    composition: Option<Composition>,
    undo: VecDeque<Snapshot>,
    redo: VecDeque<Snapshot>,
    /// Where the run of typed characters ends: one typed there belongs to the
    /// same undo step.
    typed_to: Option<usize>,
    /// The text and selection before the edits the application has not
    /// declared a text for yet.
    unanswered: Option<(String, TextSelection)>,
    /// What the application answered with the old text, and its selection:
    /// one that takes an edit some frames later declares it then.
    refused: Option<(String, TextSelection)>,
    pub geometry: TextGeometry,
    pub scroll_x: f32,
    /// The room a field keeps for the caret after its text.
    pub caret_room: f32,
    geometry_key: Option<(String, TextStyle)>,
    /// The width the geometry wraps at, for text that wraps.
    geometry_limit: Option<f32>,
    /// The declaration epoch at which `geometry_key`'s style was last known to
    /// be the node's text style. The style changes only while a declaration
    /// reconciles, so in the same epoch it need not be built or compared.
    style_epoch: Option<u64>,
    /// The inputs of the last `prepare` that found the geometry current and
    /// moved nothing. The same inputs move nothing again. Whatever writes
    /// `geometry` outside `prepare` must clear it.
    settled: Option<Settled>,
    /// The text of a label: it keeps its line breaks and wraps at its box
    /// as drawn, instead of being one line that scrolls.
    pub wrapped: bool,
    /// Which neighbour the caret belongs to at a direction boundary.
    pub affinity: Affinity,
    /// The x a run of Shift + Up and Shift + Down keeps, in geometry
    /// coordinates: where the first of them started.
    goal_x: Option<f32>,
    /// Left and Right move on screen instead of in reading order.
    pub visual: bool,
    /// Shift that right-aligns text shorter than a right-to-left field.
    pub align_x: f32,
    /// A password field: every character is drawn as a bullet, and the
    /// geometry, so every offset into it, is of the bullets.
    pub masked: bool,
    /// A label cut at the start shows `…` and the text from this byte on, and
    /// the geometry is of that.
    pub cut: Option<usize>,
    /// A password field whose text the user asked to see. It is the field's
    /// own state, like the caret: the application does not hear of it.
    pub revealed: bool,
}

/// What a password field draws for each character of its text.
const BULLET: char = '\u{2022}';

/// What stands for the hidden start of a label that is cut there.
const CUT: &str = "\u{2026}";

pub(crate) fn single_line(text: &str) -> String {
    text.chars().filter_map(single_line_char).collect()
}

/// What `single_line` makes of one character.
fn single_line_char(ch: char) -> Option<char> {
    match ch {
        '\n' | '\r' | '\t' => Some(' '),
        ch if ch.is_control() => None,
        ch => Some(ch),
    }
}

/// Whether `single_line(text)` is `text`: it holds no control character,
/// which `single_line` turns into a space or drops.
fn is_single_line(text: &str) -> bool {
    !text.chars().any(char::is_control)
}

/// Writes `single_line(text)` over what `line` holds, into the room it has,
/// copied whole when there is nothing to strip.
pub(crate) fn single_line_into(text: &str, line: &mut String) {
    line.clear();
    if is_single_line(text) {
        line.push_str(text);
    } else {
        line.extend(text.chars().filter_map(single_line_char));
    }
}

/// The last grapheme boundary of `text` at or before `byte`.
fn boundary(text: &str, byte: usize) -> usize {
    text.grapheme_indices(true)
        .map(|(index, _)| index)
        .chain(core::iter::once(text.len()))
        .take_while(|index| *index <= byte)
        .last()
        .unwrap_or(0)
}

/// The first grapheme boundary of `text` at or after `byte`.
pub(crate) fn boundary_after(text: &str, byte: usize) -> usize {
    text.grapheme_indices(true)
        .map(|(index, _)| index)
        .find(|index| *index >= byte)
        .unwrap_or(text.len())
}

/// The word, run of spaces or symbol of `text` that a pointer which hit
/// `byte` is on. `upstream` is the side `TextGeometry::hit_affinity` reported:
/// the pointer is on the character before `byte`. A line break gives the empty
/// range at `byte`. Words are UAX 29 segments, as in Ctrl + arrows and the
/// rich editor, so a CJK ideograph is a word of its own.
pub(crate) fn word_around(text: &str, byte: usize, upstream: bool) -> Range<usize> {
    let byte = boundary(text, byte);
    let before = text[..byte].char_indices().next_back().map(|(at, _)| at);
    let probe = match before {
        Some(before) if upstream || byte == text.len() => before,
        _ => byte,
    };
    for (start, segment) in text.split_word_bound_indices() {
        let end = start + segment.len();
        if probe < end {
            let breaks = segment.chars().all(|ch| ch == '\n' || ch == '\r');
            // Word rules split some graphemes, such as Thai sara am.
            let whole = boundary(text, start)..boundary_after(text, end);
            return if breaks { byte..byte } else { whole };
        }
    }
    byte..byte
}

/// The text between hard line breaks that `byte` is in, without the break. A
/// byte at the end of a line belongs to that line, one right after a break to
/// the next. A wrapped paragraph is one piece. A line feed and a carriage
/// return each break, alone or in a pair, as they do in shaped text; U+2028
/// does not.
pub(crate) fn paragraph_around(text: &str, byte: usize) -> Range<usize> {
    let byte = boundary(text, byte);
    let breaks = |ch: char| ch == '\n' || ch == '\r';
    let start = text[..byte].rfind(breaks).map_or(0, |at| at + 1);
    let end = text[byte..].find(breaks).map_or(text.len(), |at| byte + at);
    start..end
}

impl Editor {
    pub fn new(text: &str) -> Self {
        let text = single_line(text);
        let end = text.len();
        Self {
            text,
            selection: TextSelection {
                anchor: end,
                cursor: end,
            },
            composition: None,
            undo: VecDeque::new(),
            redo: VecDeque::new(),
            typed_to: None,
            unanswered: None,
            refused: None,
            geometry: TextGeometry::default(),
            scroll_x: 0.0,
            caret_room: 2.0,
            geometry_key: None,
            geometry_limit: None,
            style_epoch: None,
            settled: None,
            wrapped: false,
            affinity: Affinity::Downstream,
            goal_x: None,
            visual: true,
            align_x: 0.0,
            masked: false,
            cut: None,
            revealed: false,
        }
    }

    /// An editor over the text of a label, with the selection at its start.
    pub fn block(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            selection: TextSelection::default(),
            wrapped: true,
            ..Self::new("")
        }
    }

    pub fn synchronize(&mut self, text: &str) {
        let stripped;
        let text: &str = if self.wrapped || is_single_line(text) {
            text
        } else {
            stripped = single_line(text);
            &stripped
        };
        let unanswered = self.unanswered.take();
        if text == self.text {
            if unanswered.is_some() {
                self.refused = None;
            }
        } else {
            // An application that declares what was there before the edits
            // has not taken them, and the caret stays where it was.
            let selection = match (unanswered, self.refused.take()) {
                (Some((before, selection)), _) if before == text => {
                    self.refused = Some((self.text.clone(), self.selection));
                    Some(selection)
                }
                (_, Some((refused, selection))) if refused == text => Some(selection),
                _ => None,
            };
            if let Some(selection) = selection {
                self.selection = selection;
            }
            #[expect(
                clippy::assigning_clones,
                reason = "a new string gives back the room the old text had"
            )]
            {
                self.text = text.to_owned();
            }
            self.goal_x = None;
            self.cut = None;
            self.selection = TextSelection {
                anchor: boundary(&self.text, self.selection.anchor),
                cursor: boundary(&self.text, self.selection.cursor),
            };
            self.composition = None;
            self.undo.clear();
            self.redo.clear();
            self.typed_to = None;
        }
    }

    /// What a copy takes, which a password field never gives.
    pub fn selected_text(&self) -> Option<&str> {
        (!self.masked).then(|| &self.text[self.selection.range()])
    }
    pub fn composing(&self) -> bool {
        self.composition.is_some()
    }

    pub fn display(&self) -> String {
        let Some(composition) = &self.composition else {
            return self.text.clone();
        };
        let range = self.selection.range();
        format!(
            "{}{}{}",
            &self.text[..range.start],
            composition.text,
            &self.text[range.end..]
        )
    }

    /// The text as drawn and shaped: `display`, or its bullets.
    pub(crate) fn shown(&self) -> String {
        let display = self.display();
        if let Some(kept) = self.cut {
            format!("{CUT}{}", display.get(kept..).unwrap_or_default())
        } else if self.masked {
            display.graphemes(true).map(|_| BULLET).collect()
        } else {
            display
        }
    }

    /// Where an offset into `display` falls in what is shown.
    pub(crate) fn shown_offset(&self, byte: usize) -> usize {
        if let Some(kept) = self.cut {
            byte.checked_sub(kept).map_or(0, |past| past + CUT.len())
        } else if self.masked {
            self.display()[..byte].graphemes(true).count() * BULLET.len_utf8()
        } else {
            byte
        }
    }

    pub(crate) fn shown_range(&self, range: Range<usize>) -> Range<usize> {
        let mut end = self.shown_offset(range.end);
        // A selection of hidden text alone is shown on the `…`.
        if self.cut.is_some_and(|kept| range.start < kept) && !range.is_empty() {
            end = end.max(CUT.len());
        }
        self.shown_offset(range.start)..end
    }

    /// The offset into `display` of an offset into what is shown.
    pub(crate) fn display_offset(&self, byte: usize) -> usize {
        if let Some(kept) = self.cut {
            return byte
                .checked_sub(CUT.len())
                .map_or(0, |past| (kept + past).min(self.display().len()));
        }
        if !self.masked {
            return byte;
        }
        let display = self.display();
        display
            .grapheme_indices(true)
            .map(|(index, _)| index)
            .nth(byte / BULLET.len_utf8())
            .unwrap_or(display.len())
    }

    /// The offset into `text` of an offset into `display`.
    pub(crate) fn text_offset(&self, byte: usize) -> usize {
        let Some(composition) = &self.composition else {
            return byte;
        };
        let range = self.selection.range();
        if byte <= range.start {
            byte
        } else {
            range.end + byte.saturating_sub(range.start + composition.text.len())
        }
    }

    pub fn composition_range(&self) -> Option<Range<usize>> {
        self.composition.as_ref().map(|composition| {
            let start = self.selection.range().start;
            start..start + composition.text.len()
        })
    }

    /// What assistive technology reads: the text as shown, its shaping and
    /// the selection in the offsets of that text. A password gives nothing, a
    /// label cut at the start leaves its whole text to the node's name,
    /// and so does a field that has not been shaped for what it shows.
    pub(crate) fn readable(&self) -> Option<(String, &TextGeometry, TextSelection)> {
        let shown = self.shown();
        if self.masked
            || self.cut.is_some()
            || self.geometry_key.as_ref().is_none_or(|key| key.0 != shown)
        {
            return None;
        }
        let selection = match self.composition_range() {
            Some(range) => {
                let caret = self.display_cursor().unwrap_or(range.end);
                TextSelection {
                    anchor: caret,
                    cursor: caret,
                }
            }
            None => self.selection,
        };
        Some((shown, &self.geometry, selection))
    }

    pub fn display_cursor(&self) -> Option<usize> {
        match &self.composition {
            Some(composition) => composition.selection.map(|(_, cursor)| {
                self.selection.range().start + boundary(&composition.text, cursor)
            }),
            None => Some(self.selection.cursor),
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            text: self.text.clone(),
            selection: self.selection,
        }
    }

    fn push_history(history: &mut VecDeque<Snapshot>, snapshot: Snapshot) {
        history.push_back(snapshot);
        // Keep editing history bounded even for unusually long single-line fields.
        while history.len() > 128
            || history.iter().map(|entry| entry.text.len()).sum::<usize>() > 1024 * 1024
        {
            history.pop_front();
        }
    }

    fn replace(&mut self, replacement: &str, pasted: bool) {
        let replacement = single_line(replacement);
        let range = self.selection.range();
        let mut text = self.text.clone();
        text.replace_range(range.clone(), &replacement);
        let typed = !pasted && replacement.chars().count() == 1;
        let continues = typed && range.is_empty() && self.typed_to == Some(range.start);
        if text != self.text {
            if !continues {
                let snapshot = self.snapshot();
                Self::push_history(&mut self.undo, snapshot);
            }
            self.redo.clear();
            self.text = text;
        }
        // Text that joins with what follows leaves the caret after the whole
        // grapheme, not before what was typed.
        let cursor = boundary_after(&self.text, range.start + replacement.len());
        self.selection = TextSelection {
            anchor: cursor,
            cursor,
        };
        self.typed_to = typed.then_some(cursor);
    }

    fn adjacent(&self, right: bool, word: bool) -> usize {
        let cursor = self.selection.cursor;
        // Word steps in a password would tell where its spaces are.
        if word && self.masked {
            return if right { self.text.len() } else { 0 };
        }
        if word {
            let words = self.text.unicode_word_indices();
            if right {
                words
                    .map(|(start, word)| start + word.len())
                    .find(|end| *end > cursor)
                    .map_or(self.text.len(), |end| boundary_after(&self.text, end))
            } else {
                words
                    .map(|(start, _)| start)
                    .take_while(|start| *start < cursor)
                    .last()
                    .map_or(0, |start| boundary(&self.text, start))
            }
        } else if right {
            self.text
                .grapheme_indices(true)
                .map(|(byte, _)| byte)
                .find(|byte| *byte > cursor)
                .unwrap_or(self.text.len())
        } else {
            self.text
                .grapheme_indices(true)
                .map(|(byte, _)| byte)
                .take_while(|byte| *byte < cursor)
                .last()
                .unwrap_or(0)
        }
    }

    /// Whether the geometry was shaped for the text as it is now.
    fn shaped(&self) -> bool {
        self.geometry_key
            .as_ref()
            .is_some_and(|(text, _)| *text == self.text)
    }

    /// One visual step, when the shaped geometry still matches the text.
    fn visual_step(&self, right: bool) -> Option<Option<(usize, Affinity)>> {
        (self.visual && self.shaped()).then(|| {
            self.geometry
                .visual_step(self.selection.cursor, self.affinity, right)
        })
    }

    /// What `apply(TextEdit::CancelComposition)` does, without the copies of
    /// the text and the composition `apply` makes to tell whether anything
    /// changed. True when the composition or the caret's affinity changed.
    /// Like every edit, it forgets the column a run of vertical moves keeps.
    pub fn cancel_composition(&mut self) -> bool {
        self.goal_x = None;
        let composing = self.composition.take().is_some();
        let moved = self.affinity != Affinity::Downstream;
        self.affinity = Affinity::Downstream;
        composing || moved
    }

    /// Moves the active end of the selection one visual line up or down,
    /// keeping the column of the run of moves (`goal_x`). `select` keeps the
    /// anchor; otherwise the selection collapses there. False, with nothing
    /// changed, when the geometry is not that of the text, a composition is
    /// on, the active end has no place in the geometry, there is no line on
    /// that side, the move would end inside a grapheme, or the geometry has
    /// no place on that line to land on.
    pub(crate) fn move_vertically(&mut self, down: bool, select: bool) -> bool {
        if self.composition.is_some() || !self.shaped() {
            return false;
        }
        // A measurer may leave out the spaces that end a line too narrow to
        // show them. A byte among them has no place, `caret_at` answers with
        // the last caret of the text, and the move would start from that line.
        let cursor = self.selection.cursor;
        if !self.geometry.carets.iter().any(|stop| stop.byte == cursor)
            && !self
                .geometry
                .clusters
                .iter()
                .any(|cluster| cluster.bytes.start == cursor || cluster.bytes.end == cursor)
        {
            return false;
        }
        let lines = &self.geometry.lines;
        let caret = self.geometry.caret_at(cursor, self.affinity);
        let Some(from) = lines.iter().position(|line| (line.y - caret.y).abs() < 0.5) else {
            return false;
        };
        let to = if down {
            from.checked_add(1)
        } else {
            from.checked_sub(1)
        };
        let Some(target) = to.and_then(|to| lines.get(to)) else {
            return false;
        };
        let x = self.goal_x.unwrap_or(caret.x);
        // A blank line has no cluster for a hit to land on: `hit` would pick
        // the nearest line.
        let (byte, affinity) = if target.bytes.is_empty() {
            (target.bytes.start, Affinity::Downstream)
        } else {
            self.geometry.hit_affinity(Point {
                x,
                y: target.y + target.height / 2.0,
            })
        };
        // A measurer may report a blank line before a CR LF as starting
        // between the CR and the LF. No caret is there and a selection must
        // not end there: the key scrolls, as it does with no line to move to.
        if boundary(&self.text, byte) != byte {
            return false;
        }
        // A line can have no clusters and still not be blank, when a measurer
        // leaves out an overlong word in a right-to-left layout. The hit then
        // lands on a neighbouring line and the selection would jump there: the
        // key scrolls instead.
        if (self.geometry.caret_at(byte, affinity).y - target.y).abs() >= 0.5 {
            return false;
        }
        self.selection.cursor = byte;
        if !select {
            self.selection.anchor = byte;
        }
        self.affinity = affinity;
        self.goal_x = Some(x);
        true
    }

    /// Applies one edit. True when the text, the selection, the composition or
    /// the caret's affinity changed; false when it left all four as they were.
    /// `CancelComposition` returns at once through
    /// [`cancel_composition`](Self::cancel_composition), without the copies
    /// of the text and the composition that this makes to tell. Every other
    /// edit forgets the column a run of vertical moves keeps.
    pub fn apply(&mut self, edit: TextEdit) -> bool {
        if matches!(edit, TextEdit::CancelComposition) {
            return self.cancel_composition();
        }
        self.goal_x = None;
        let before = (
            self.text.clone(),
            self.selection,
            self.composition.clone(),
            self.affinity,
        );
        let moving = matches!(edit, TextEdit::Move { .. });
        if matches!(
            edit,
            TextEdit::Move { .. }
                | TextEdit::Select { .. }
                | TextEdit::SelectAll
                | TextEdit::Undo
                | TextEdit::Redo
        ) {
            self.typed_to = None;
        }
        let typed = matches!(
            edit,
            TextEdit::Insert(_) | TextEdit::Paste(_) | TextEdit::Commit(_)
        );
        match edit {
            TextEdit::Preedit { text, selection } => {
                self.composition = (!text.is_empty()).then(|| Composition {
                    text: single_line(&text),
                    selection,
                });
            }
            // `cancel_composition` handles this edit before the match.
            TextEdit::CancelComposition => self.composition = None,
            TextEdit::Insert(text) | TextEdit::Commit(text) => {
                self.composition = None;
                self.replace(&text, false);
            }
            TextEdit::Paste(text) => {
                self.composition = None;
                self.replace(&text, true);
            }
            TextEdit::SelectAll => {
                self.composition = None;
                self.selection = TextSelection {
                    anchor: 0,
                    cursor: self.text.len(),
                };
            }
            TextEdit::Select { anchor, cursor } => {
                self.composition = None;
                self.selection = TextSelection {
                    anchor: boundary(&self.text, anchor),
                    cursor: boundary(&self.text, cursor),
                };
            }
            TextEdit::Move {
                direction,
                select,
                word,
            } => {
                self.composition = None;
                self.move_caret(direction, select, word);
            }
            TextEdit::Backspace { word } | TextEdit::Delete { word } => {
                self.composition = None;
                if self.selection.range().is_empty() {
                    self.selection.anchor =
                        self.adjacent(matches!(edit, TextEdit::Delete { .. }), word);
                }
                self.replace("", false);
            }
            TextEdit::Undo => {
                self.composition = None;
                if let Some(snapshot) = self.undo.pop_back() {
                    let current = self.snapshot();
                    Self::push_history(&mut self.redo, current);
                    self.text = snapshot.text;
                    self.selection = snapshot.selection;
                }
            }
            TextEdit::Redo => {
                self.composition = None;
                if let Some(snapshot) = self.redo.pop_back() {
                    let current = self.snapshot();
                    Self::push_history(&mut self.undo, current);
                    self.text = snapshot.text;
                    self.selection = snapshot.selection;
                }
            }
        }
        self.note_edit(&before.0, before.1, typed, moving);
        before
            != (
                self.text.clone(),
                self.selection,
                self.composition.clone(),
                self.affinity,
            )
    }

    /// Notes what an edit of `text` and `selection` leaves behind it: what the
    /// application has yet to answer, and the side of the caret.
    fn note_edit(&mut self, text: &str, selection: TextSelection, typed: bool, moving: bool) {
        if self.text != text || self.selection != selection {
            self.refused = None;
        }
        if self.text != text && self.unanswered.is_none() {
            self.unanswered = Some((text.to_owned(), selection));
        }
        if !moving {
            // Typed text keeps the caret with the character just entered.
            self.affinity = if typed && self.selection.cursor > 0 {
                Affinity::Upstream
            } else {
                Affinity::Downstream
            };
        }
    }

    /// Moves the caret as `direction` says, selecting from the anchor when
    /// `select` is set, by a word when `word` is.
    fn move_caret(&mut self, direction: TextMove, select: bool, word: bool) {
        let range = self.selection.range();
        let right = direction == TextMove::Right;
        let horizontal = matches!(direction, TextMove::Left | TextMove::Right);
        let mut affinity = Affinity::Downstream;
        let cursor = match (direction, self.visual_step(right)) {
            (TextMove::Start | TextMove::End, _) if self.wrapped && self.cut.is_none() => {
                let end = direction == TextMove::End;
                let (byte, side) =
                    self.geometry
                        .line_edge(self.selection.cursor, self.affinity, end);
                affinity = side;
                byte
            }
            (TextMove::Start | TextMove::DocumentStart, _) => 0,
            (TextMove::End | TextMove::DocumentEnd, _) => {
                affinity = Affinity::Upstream;
                self.text.len()
            }
            // A selection collapses to its edge on the side of the arrow.
            (_, step) if horizontal && !select && !range.is_empty() => {
                let x = |byte| self.geometry.caret_at(byte, Affinity::Downstream).x;
                let flipped = step.is_some() && x(range.start) > x(range.end);
                if right == flipped {
                    range.start
                } else {
                    range.end
                }
            }
            (_, Some(step)) => match step {
                // In an RTL run the visual direction runs against the text.
                Some((byte, _)) if word => self.adjacent(byte > self.selection.cursor, true),
                Some((byte, side)) => {
                    affinity = side;
                    byte
                }
                None => {
                    affinity = self.affinity;
                    self.selection.cursor
                }
            },
            (_, None) => self.adjacent(right, word),
        };
        self.affinity = affinity;
        self.selection.cursor = cursor;
        if !select {
            self.selection.anchor = cursor;
        }
    }

    /// The furthest a field `width` wide scrolls: its text's end, with room
    /// for the caret after it.
    pub(crate) fn scroll_limit(&self, width: f32) -> f32 {
        (self.geometry.size.width - width + self.caret_room).max(0.0)
    }

    #[cfg(test)]
    pub fn prepare(
        &mut self,
        measurer: &mut impl TextMeasurer,
        style: TextStyle,
        width: f32,
        rtl: bool,
    ) -> bool {
        self.prepare_in(measurer, || style, None, width, rtl)
    }

    /// A declaration in `epoch` found the style of this editor's node as it
    /// was, so what [`prepare_in`](Self::prepare_in) knew of it in the epoch
    /// before holds in this one too.
    #[inline]
    pub(crate) fn keep_style(&mut self, epoch: u64) {
        if epoch
            .checked_sub(1)
            .is_some_and(|before| self.style_epoch == Some(before))
        {
            self.style_epoch = Some(epoch);
        }
    }

    /// Whether [`prepare_in`](Self::prepare_in) left itself nothing to do the
    /// next time, for as long as the editor, its style, its width and its
    /// direction stay as they are: a wrapped text is shaped, and a line has
    /// settled.
    pub(crate) fn at_rest(&self) -> bool {
        self.wrapped || self.settled.is_some()
    }

    /// [`prepare`](Self::prepare) for a caller that knows the style cannot
    /// have changed since `epoch` last saw this editor: then `style` is not
    /// called, unless the text has to be shaped again.
    pub(crate) fn prepare_in(
        &mut self,
        measurer: &mut impl TextMeasurer,
        style: impl FnOnce() -> TextStyle,
        epoch: Option<u64>,
        width: f32,
        rtl: bool,
    ) -> bool {
        let mut style = Some(style);
        let mut build = |wrapped: bool| {
            let mut built = (style.take().expect("the style is built once"))();
            if !wrapped {
                built.wrap = TextWrap::None;
            }
            built
        };
        let current = epoch.is_some() && self.style_epoch == epoch;
        let mut built = None;
        let limit = match &self.geometry_key {
            Some((_, key)) if current => {
                if self.wrapped {
                    (key.wrap != TextWrap::None).then_some(width)
                } else {
                    None
                }
            }
            _ => {
                let fresh = build(self.wrapped);
                let limit = if self.wrapped {
                    (fresh.wrap != TextWrap::None).then_some(width)
                } else {
                    None
                };
                built = Some(fresh);
                limit
            }
        };
        // Most frames find the text as it was shaped, so the comparison
        // must not cost an allocation: what is shown is built only when it
        // is not simply the text.
        let same = self.geometry_limit == limit
            && self.geometry_key.as_ref().is_some_and(|(text, known)| {
                built.as_ref().is_none_or(|style| known == style)
                    && if self.masked || self.cut.is_some() || self.composition.is_some() {
                        *text == self.shown()
                    } else {
                        *text == self.text
                    }
            });
        let changed = !same;
        self.style_epoch = epoch;
        if changed {
            let style = built.take().unwrap_or_else(|| build(self.wrapped));
            let key = (self.shown(), style);
            self.geometry = measurer.geometry(&key.0, &key.1, limit);
            self.geometry_key = Some(key);
            self.geometry_limit = limit;
            self.settled = None;
        }
        if self.wrapped {
            return changed;
        }
        // The caret of a field that is masked or composing depends on more
        // than these inputs.
        let plain = !self.masked && self.composition.is_none();
        let inputs = Settled {
            selection: self.selection,
            affinity: self.affinity,
            width: width.to_bits(),
            rtl,
            scroll_x: self.scroll_x.to_bits(),
            align_x: self.align_x.to_bits(),
        };
        if !changed && plain && self.settled == Some(inputs) {
            return false;
        }
        let old_scroll = self.scroll_x;
        if let Some(caret) = self.caret() {
            let x = caret.x;
            if x < self.scroll_x {
                self.scroll_x = x;
            }
            if x > self.scroll_x + width - self.caret_room {
                self.scroll_x = x - width + self.caret_room;
            }
        }
        self.scroll_x = self.scroll_x.clamp(0.0, self.scroll_limit(width));
        let old_align = self.align_x;
        self.align_x = if rtl {
            (width - self.caret_room - self.geometry.size.width).max(0.0)
        } else {
            0.0
        };
        let moved = changed || self.scroll_x != old_scroll || self.align_x != old_align;
        self.settled = (!moved
            && plain
            && self.scroll_x.to_bits() == inputs.scroll_x
            && self.align_x.to_bits() == inputs.align_x)
            .then_some(inputs);
        moved
    }

    pub fn caret(&self) -> Option<Rect> {
        let affinity = if self.composing() {
            Affinity::Downstream
        } else {
            self.affinity
        };
        self.display_cursor()
            .map(|cursor| self.geometry.caret_at(self.shown_offset(cursor), affinity))
    }

    /// Direction to flag on the caret, when its line mixes directions.
    pub fn caret_direction(&self) -> Option<bool> {
        let cursor = self.shown_offset(self.display_cursor()?);
        self.geometry.mixed_direction(cursor, self.affinity)
    }
}

#[cfg(test)]
mod tests;
