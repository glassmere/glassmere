//! The app-owned model of the WYSIWYG editor: blocks of marked runs, one
//! selection, snapshot undo and a Markdown subset for loading and saving.
use crate::editor::boundary_after;
use alloc::borrow::ToOwned;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// The inline formatting of a stretch of text: which styles are on, and
/// where it links to. The default is plain text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    /// Bold weight.
    pub bold: bool,
    /// Italic style.
    pub italic: bool,
    /// Underlined.
    pub underline: bool,
    /// Struck through.
    pub strikethrough: bool,
    /// Inline code: monospace on a subtle background.
    pub code: bool,
    /// Target of the link the text belongs to, such as a URL; `None` when it
    /// is not a link.
    pub link: Option<String>,
}

/// An inline style that can be switched on or off, for the selection or at
/// the caret, with [`RichDocument::toggle_mark`]. A link is not a mark: set
/// it with [`RichDocument::set_link`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Mark {
    /// Bold weight.
    Bold,
    /// Italic style.
    Italic,
    /// Underlined.
    Underline,
    /// Struck through.
    Strikethrough,
    /// Inline code: monospace on a subtle background.
    Code,
}

impl Marks {
    /// Whether `mark` is on.
    #[must_use]
    pub fn has(&self, mark: Mark) -> bool {
        match mark {
            Mark::Bold => self.bold,
            Mark::Italic => self.italic,
            Mark::Underline => self.underline,
            Mark::Strikethrough => self.strikethrough,
            Mark::Code => self.code,
        }
    }
    fn set(&mut self, mark: Mark, on: bool) {
        match mark {
            Mark::Bold => self.bold = on,
            Mark::Italic => self.italic = on,
            Mark::Underline => self.underline = on,
            Mark::Strikethrough => self.strikethrough = on,
            Mark::Code => self.code = on,
        }
    }
}

/// A stretch of text in a block that has the same [`Marks`] throughout. The
/// document keeps neighbouring runs with equal marks merged and drops
/// empty ones.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InlineRun {
    /// The text of the run.
    pub text: String,
    /// The formatting of the whole run.
    pub marks: Marks,
}

/// What a [`Block`] is, which decides how it is laid out and how it is
/// written as Markdown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum BlockKind {
    /// Body text. The default.
    #[default]
    Paragraph,
    /// Levels 1 to 3. The Markdown writer clamps any other level into that
    /// range.
    Heading(u8),
    /// An item of a bulleted list. Consecutive bullet blocks are written as
    /// one Markdown list, without blank lines between them.
    Bullet,
    /// An item of a numbered list, counted from one across consecutive
    /// numbered blocks.
    Numbered,
    /// A block quote.
    Quote,
    /// Monospace; keeps line breaks inside the block.
    Code,
}

/// One block of a document: a paragraph, heading, list item, quote or code
/// block, with its text as a list of runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
    /// What kind of block this is.
    pub kind: BlockKind,
    /// The text of the block, in order. The runs' text joined is the block's
    /// plain text, and the offsets of a [`RichPosition`] count bytes in it.
    pub runs: Vec<InlineRun>,
}

/// A place in the document: a block and a byte offset into its plain text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct RichPosition {
    /// Index of the block in [`RichDocument::blocks`], counted from zero.
    pub block: usize,
    /// Byte offset into the block's plain text, counted from zero.
    /// [`RichDocument::set_cursor`] and [`RichDocument::select_word`] take one
    /// past the end of the text to the end, and one inside a character back to
    /// the start of that character.
    pub offset: usize,
}

/// How the cursor moves, for [`RichDocument::move_cursor`] and
/// `RichOp::Move`. Moves that run off the edge of a block continue into the
/// neighbouring one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RichMotion {
    /// One grapheme cluster back in the text. At the start of a block it goes to
    /// the end of the previous one.
    Left,
    /// One grapheme cluster forward in the text. At the end of a block it goes to
    /// the start of the next one.
    Right,
    /// To the start of the word before the cursor, skipping whitespace first.
    /// A word is a run of letters, digits and `_`, or a run of other
    /// characters that are not whitespace. At the start of a block it moves
    /// like [`RichMotion::Left`].
    WordLeft,
    /// Past the end of the word at the cursor and the whitespace after it, a
    /// word being as for [`RichMotion::WordLeft`]. At the end of a block it
    /// moves like [`RichMotion::Right`].
    WordRight,
    /// To the start of the current block.
    BlockStart,
    /// To the end of the current block.
    BlockEnd,
    /// To the start of the first block.
    DocumentStart,
    /// To the end of the last block.
    DocumentEnd,
}

impl Block {
    /// A block of `kind` holding `text` as one run with no marks.
    #[must_use]
    pub fn new(kind: BlockKind, text: &str) -> Self {
        Self {
            kind,
            runs: vec![InlineRun {
                text: text.to_owned(),
                marks: Marks::default(),
            }],
        }
    }

    /// The block's plain text: its runs joined, without formatting.
    #[must_use]
    pub fn text(&self) -> String {
        self.runs.iter().map(|run| run.text.as_str()).collect()
    }

    /// Length of the block's plain text in bytes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.runs.iter().map(|run| run.text.len()).sum()
    }

    /// Whether the block has no text.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Splits runs so that `offset` falls between two runs; returns the index
    /// of the run that starts there.
    fn split_at(&mut self, offset: usize) -> usize {
        let mut at = 0;
        for index in 0..self.runs.len() {
            let len = self.runs[index].text.len();
            if offset == at {
                return index;
            }
            if offset < at + len {
                let tail = self.runs[index].text.split_off(offset - at);
                let marks = self.runs[index].marks.clone();
                self.runs.insert(index + 1, InlineRun { text: tail, marks });
                return index + 1;
            }
            at += len;
        }
        self.runs.len()
    }

    /// Merges equal neighbours and drops empty runs.
    fn normalize(&mut self) {
        self.runs.retain(|run| !run.text.is_empty());
        let mut merged: Vec<InlineRun> = Vec::with_capacity(self.runs.len());
        for run in self.runs.drain(..) {
            match merged.last_mut() {
                Some(last) if last.marks == run.marks => last.text.push_str(&run.text),
                _ => merged.push(run),
            }
        }
        self.runs = merged;
    }

    /// Marks of the character before `offset`, which typing continues.
    fn marks_before(&self, offset: usize) -> Marks {
        let mut at = 0;
        for run in &self.runs {
            at += run.text.len();
            if offset <= at && !run.text.is_empty() {
                return run.marks.clone();
            }
        }
        self.runs
            .last()
            .map(|run| run.marks.clone())
            .unwrap_or_default()
    }

    fn insert(&mut self, offset: usize, text: &str, marks: Marks) {
        let index = self.split_at(offset);
        self.runs.insert(
            index,
            InlineRun {
                text: text.to_owned(),
                marks,
            },
        );
        self.normalize();
    }

    fn remove(&mut self, range: Range<usize>) {
        // Start first: splitting at the end afterwards cannot move `start`.
        let start = self.split_at(range.start);
        let end = self.split_at(range.end);
        self.runs.drain(start..end);
        self.normalize();
    }

    fn each(&mut self, range: Range<usize>, mut change: impl FnMut(&mut Marks)) {
        let start = self.split_at(range.start);
        let end = self.split_at(range.end);
        for run in &mut self.runs[start..end] {
            change(&mut run.marks);
        }
        self.normalize();
    }

    fn all(&self, range: Range<usize>, test: impl Fn(&Marks) -> bool) -> bool {
        let mut at = 0;
        self.runs.iter().all(|run| {
            let span = at..at + run.text.len();
            at = span.end;
            span.end <= range.start
                || span.start >= range.end
                || span.is_empty()
                || test(&run.marks)
        })
    }

    /// Runs after `offset`, removed from this block.
    fn split_off(&mut self, offset: usize) -> Vec<InlineRun> {
        let index = self.split_at(offset);
        let tail = self.runs.split_off(index);
        self.normalize();
        tail
    }
}

#[derive(Clone, Debug)]
struct Snapshot {
    blocks: Vec<Block>,
    /// What the blocks hold in memory: their texts and one record for each
    /// block and run.
    bytes: usize,
    anchor: RichPosition,
    cursor: RichPosition,
}

const HISTORY: usize = 300;
/// The most the undo snapshots may hold together; the newest stays even when
/// it is larger. The same 64 MiB as the CPU renderer's photo budget.
const HISTORY_BYTES: usize = 64 << 20;

/// The part of block `index` inside the selection `start..end`.
fn block_range(
    blocks: &[Block],
    index: usize,
    start: RichPosition,
    end: RichPosition,
) -> Range<usize> {
    let from = if index == start.block {
        start.offset
    } else {
        0
    };
    let to = if index == end.block {
        end.offset
    } else {
        blocks[index].len()
    };
    from..to
}

/// A rich text document the application owns: blocks of formatted runs,
/// one selection (an anchor and a cursor), a snapshot undo history and
/// Markdown loading and saving. It always has at least one block.
///
/// `Ui::rich_editor` only reads it. Each edit arrives as a `RichOp`, which
/// `update` applies with [`RichDocument::apply`], or `apply_with` to also
/// put a copy or cut on the clipboard. The methods here are what those
/// operations call, for editing from code too. Positions are byte offsets
/// into a block's plain text.
#[derive(Clone, Debug)]
pub struct RichDocument {
    blocks: Vec<Block>,
    anchor: RichPosition,
    cursor: RichPosition,
    /// Marks the next typed text takes when toggled at a caret.
    typing: Option<Marks>,
    // Whole-document snapshots; switch to block-level edits if
    // documents grow past a few thousand blocks.
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    coalesce: bool,
    revision: u64,
}

impl Default for RichDocument {
    fn default() -> Self {
        Self::from_blocks(Vec::new())
    }
}

/// Whether `ch` joins the grapheme of the char before it, as a combining
/// mark does.
fn extends(ch: char) -> bool {
    if ch.is_ascii() {
        return false;
    }
    let mut pair = [b'a'; 5];
    let len = 1 + ch.encode_utf8(&mut pair[1..]).len();
    core::str::from_utf8(&pair[..len]).is_ok_and(|pair| pair.graphemes(true).count() == 1)
}

/// The word class of the char at `at`: that of the letter or sign it belongs
/// to, so that a combining mark never ends a word.
#[cfg(feature = "std")]
pub(crate) fn class_at(mut at: usize, char_at: impl Fn(usize) -> char) -> u8 {
    while at > 0 && extends(char_at(at)) {
        at -= 1;
    }
    word_class(char_at(at))
}

/// The byte index and `class_at` of every char of `text`, in one pass.
fn classes(text: &str) -> impl Iterator<Item = (usize, u8)> + '_ {
    let mut class = 0;
    text.char_indices().map(move |(index, ch)| {
        if index == 0 || !extends(ch) {
            class = word_class(ch);
        }
        (index, class)
    })
}

fn word_class(ch: char) -> u8 {
    if ch.is_alphanumeric() || ch == '_' {
        2
    } else if ch.is_whitespace() {
        0
    } else {
        1
    }
}

impl RichDocument {
    /// An empty document: one empty paragraph, with the cursor in it.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A document of `blocks`, with the cursor at the start and no undo
    /// history. An empty list becomes one empty paragraph. Empty runs are
    /// dropped and neighbouring runs with equal marks merged.
    #[must_use]
    pub fn from_blocks(mut blocks: Vec<Block>) -> Self {
        if blocks.is_empty() {
            blocks.push(Block::default());
        }
        for block in &mut blocks {
            block.normalize();
        }
        Self {
            blocks,
            anchor: RichPosition::default(),
            cursor: RichPosition::default(),
            typing: None,
            undo: Vec::new(),
            redo: Vec::new(),
            coalesce: false,
            revision: 0,
        }
    }

    /// The blocks in order. There is always at least one.
    #[must_use]
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }
    /// A counter that grows with every edit, undo and redo included, even an
    /// edit that leaves the blocks as they were, such as making a paragraph a
    /// paragraph. Moving the cursor, selecting, or toggling a mark at a caret
    /// does not change it. It starts at zero.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }
    /// The end of the selection that stays put while it is extended. It is the
    /// same as [`RichDocument::cursor`] when nothing is selected.
    #[must_use]
    pub fn anchor(&self) -> RichPosition {
        self.anchor
    }
    /// The end of the selection that moves, where typing goes. It may come
    /// before the anchor.
    #[must_use]
    pub fn cursor(&self) -> RichPosition {
        self.cursor
    }
    /// The selection as `(start, end)` in document order, whichever of the
    /// anchor and the cursor comes first. Both are equal when nothing is
    /// selected.
    #[must_use]
    pub fn selection(&self) -> (RichPosition, RichPosition) {
        (self.anchor.min(self.cursor), self.anchor.max(self.cursor))
    }
    /// Whether any text is selected.
    #[must_use]
    pub fn has_selection(&self) -> bool {
        self.anchor != self.cursor
    }

    fn clamp(&self, position: RichPosition) -> RichPosition {
        let block = position.block.min(self.blocks.len() - 1);
        let text = self.blocks[block].text();
        let mut offset = position.offset.min(text.len());
        while !text.is_char_boundary(offset) {
            offset -= 1;
        }
        RichPosition { block, offset }
    }

    /// Moves the cursor to `position`, brought back inside the document and to
    /// a character boundary. With `select` the anchor stays and the selection
    /// extends; otherwise it collapses to the cursor. Marks toggled at a caret
    /// but not typed yet are forgotten, and the next typing is a new undo step.
    pub fn set_cursor(&mut self, position: RichPosition, select: bool) {
        self.cursor = self.clamp(position);
        if !select {
            self.anchor = self.cursor;
        }
        self.typing = None;
        self.coalesce = false;
    }

    /// Selects the whole document.
    pub fn select_all(&mut self) {
        self.anchor = RichPosition::default();
        self.cursor = self.end();
        self.typing = None;
        self.coalesce = false;
    }

    fn end(&self) -> RichPosition {
        let block = self.blocks.len() - 1;
        RichPosition {
            block,
            offset: self.blocks[block].len(),
        }
    }

    /// Selects the segment of the block's text between Unicode word
    /// boundaries that holds `position`, the earlier one when `position` is on
    /// a boundary. That can be a run of spaces or a punctuation mark as well
    /// as a word. In an empty block the cursor is just placed there.
    pub fn select_word(&mut self, position: RichPosition) {
        let position = self.clamp(position);
        let text = self.blocks[position.block].text();
        let Some((start, word)) = text.split_word_bound_indices().find(|(start, word)| {
            *start <= position.offset && position.offset <= start + word.len()
        }) else {
            return self.set_cursor(position, false);
        };
        // Word rules split some graphemes, such as Thai sara am.
        let graphemes = text.grapheme_indices(true).map(|(at, _)| at);
        let from = graphemes.take_while(|at| *at <= start).last().unwrap_or(0);
        self.anchor = RichPosition {
            block: position.block,
            offset: from,
        };
        self.cursor = RichPosition {
            block: position.block,
            offset: boundary_after(&text, start + word.len()),
        };
        self.typing = None;
        self.coalesce = false;
    }

    /// Selects all the text of block `block`; an index past the end means the
    /// last block.
    pub fn select_block(&mut self, block: usize) {
        let block = block.min(self.blocks.len() - 1);
        self.anchor = RichPosition { block, offset: 0 };
        self.cursor = RichPosition {
            block,
            offset: self.blocks[block].len(),
        };
        self.typing = None;
        self.coalesce = false;
    }

    fn moved(&self, from: RichPosition, motion: RichMotion) -> RichPosition {
        let text = self.blocks[from.block].text();
        let previous_end = |block: usize| RichPosition {
            block: block - 1,
            offset: self.blocks[block - 1].len(),
        };
        match motion {
            RichMotion::Left if from.offset == 0 => {
                if from.block == 0 {
                    from
                } else {
                    previous_end(from.block)
                }
            }
            RichMotion::Left => RichPosition {
                offset: text[..from.offset]
                    .grapheme_indices(true)
                    .next_back()
                    .map_or(0, |(index, _)| index),
                ..from
            },
            RichMotion::Right if from.offset >= text.len() => {
                if from.block + 1 < self.blocks.len() {
                    RichPosition {
                        block: from.block + 1,
                        offset: 0,
                    }
                } else {
                    from
                }
            }
            RichMotion::Right => RichPosition {
                offset: from.offset
                    + text[from.offset..]
                        .graphemes(true)
                        .next()
                        .map_or(0, str::len),
                ..from
            },
            RichMotion::WordLeft if from.offset == 0 => self.moved(from, RichMotion::Left),
            RichMotion::WordLeft => {
                let classes: Vec<(usize, u8)> = classes(&text[..from.offset]).collect();
                let mut end = classes.len();
                while end > 0 && classes[end - 1].1 == 0 {
                    end -= 1;
                }
                let class = end.checked_sub(1).map(|last| classes[last].1);
                while end > 0 && Some(classes[end - 1].1) == class {
                    end -= 1;
                }
                let offset = classes.get(end).map_or(0, |(index, _)| *index);
                RichPosition { offset, ..from }
            }
            RichMotion::WordRight if from.offset >= text.len() => {
                self.moved(from, RichMotion::Right)
            }
            RichMotion::WordRight => {
                let mut chars = classes(&text[from.offset..]).peekable();
                let class = chars.peek().map(|(_, class)| *class);
                while chars
                    .peek()
                    .is_some_and(|(_, next)| Some(*next) == class && class != Some(0))
                {
                    chars.next();
                }
                while chars.peek().is_some_and(|(_, class)| *class == 0) {
                    chars.next();
                }
                let offset = chars
                    .peek()
                    .map_or(text.len(), |(index, _)| from.offset + index);
                RichPosition { offset, ..from }
            }
            RichMotion::BlockStart => RichPosition { offset: 0, ..from },
            RichMotion::BlockEnd => RichPosition {
                offset: text.len(),
                ..from
            },
            RichMotion::DocumentStart => RichPosition::default(),
            RichMotion::DocumentEnd => self.end(),
        }
    }

    /// Moves the cursor by `motion`. With `select` the selection extends;
    /// otherwise it collapses, and with a selection already there Left and
    /// Right only collapse it to its start or its end.
    pub fn move_cursor(&mut self, motion: RichMotion, select: bool) {
        let target = if !select && self.has_selection() {
            // A selection collapses to its edge in the direction of travel.
            match motion {
                RichMotion::Left => self.selection().0,
                RichMotion::Right => self.selection().1,
                _ => self.moved(self.cursor, motion),
            }
        } else {
            self.moved(self.cursor, motion)
        };
        self.set_cursor(target, select);
    }

    fn snapshot(&self) -> Snapshot {
        let run = |run: &InlineRun| {
            size_of::<InlineRun>() + run.text.len() + run.marks.link.as_deref().map_or(0, str::len)
        };
        let block = |block: &Block| size_of::<Block>() + block.runs.iter().map(run).sum::<usize>();
        Snapshot {
            blocks: self.blocks.clone(),
            bytes: self.blocks.iter().map(block).sum(),
            anchor: self.anchor,
            cursor: self.cursor,
        }
    }

    /// Records the state before a change. Consecutive typing is one step.
    fn record(&mut self, typing: bool) {
        if !(typing && self.coalesce) {
            self.undo.push(self.snapshot());
            let mut bytes: usize = self.undo.iter().map(|snapshot| snapshot.bytes).sum();
            while self.undo.len() > HISTORY || (self.undo.len() > 1 && bytes > HISTORY_BYTES) {
                bytes -= self.undo.remove(0).bytes;
            }
        }
        self.coalesce = typing;
        self.redo.clear();
        self.revision += 1;
    }

    /// Whether [`RichDocument::undo`] has a change to revert.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    /// Whether [`RichDocument::redo`] has a change to reapply.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Reverts the last change, restoring the selection it had, and returns
    /// true; returns false when there is nothing to revert. Consecutive typed
    /// characters are one step, and the history keeps the last 300 steps, fewer
    /// when the copies of the document add up to 64 MiB.
    pub fn undo(&mut self) -> bool {
        let Some(snapshot) = self.undo.pop() else {
            return false;
        };
        self.redo.push(self.snapshot());
        self.restore(snapshot);
        true
    }

    /// Reapplies the change [`RichDocument::undo`] reverted, and returns true;
    /// returns false when there is none. Any new change discards what could
    /// have been redone.
    pub fn redo(&mut self) -> bool {
        let Some(snapshot) = self.redo.pop() else {
            return false;
        };
        self.undo.push(self.snapshot());
        self.restore(snapshot);
        true
    }

    fn restore(&mut self, snapshot: Snapshot) {
        self.blocks = snapshot.blocks;
        self.anchor = snapshot.anchor;
        self.cursor = snapshot.cursor;
        self.typing = None;
        self.coalesce = false;
        self.revision += 1;
    }

    /// Removes the selection without recording history.
    fn remove_selection(&mut self) {
        let (start, end) = self.selection();
        if start == end {
            return;
        }
        if start.block == end.block {
            self.blocks[start.block].remove(start.offset..end.offset);
        } else {
            let tail = self.blocks[end.block].split_off(end.offset);
            let first = &mut self.blocks[start.block];
            let len = first.len();
            first.remove(start.offset..len);
            first.runs.extend(tail);
            first.normalize();
            self.blocks.drain(start.block + 1..=end.block);
        }
        self.anchor = start;
        self.cursor = start;
        self.split_lines(start.block);
    }

    /// Takes the caret to the end of the grapheme it is inside, if it is in
    /// one: an edit can join what it leaves on the two sides of it.
    fn past_grapheme(&mut self) {
        let text = self.blocks[self.cursor.block].text();
        self.cursor.offset = boundary_after(&text, self.cursor.offset);
        self.anchor = self.cursor;
    }

    /// Only a code block keeps line breaks: a block of another kind that holds
    /// some, after code was turned or joined into it, becomes one block for
    /// each line, and the selection stays on the same text.
    fn split_lines(&mut self, index: usize) {
        let block = &self.blocks[index];
        if block.kind == BlockKind::Code || !block.runs.iter().any(|run| run.text.contains('\n')) {
            return;
        }
        let kind = block.kind;
        let empty = || Block {
            kind,
            runs: Vec::new(),
        };
        let mut lines = vec![empty()];
        for run in &block.runs {
            for (number, piece) in run.text.split('\n').enumerate() {
                if number > 0 {
                    lines.push(empty());
                }
                lines.last_mut().unwrap().runs.push(InlineRun {
                    text: piece.to_owned(),
                    marks: run.marks.clone(),
                });
            }
        }
        lines.iter_mut().for_each(Block::normalize);
        let text = block.text();
        for position in [&mut self.anchor, &mut self.cursor] {
            if position.block > index {
                position.block += lines.len() - 1;
            } else if position.block == index {
                let head = &text[..position.offset];
                position.block += head.matches('\n').count();
                position.offset -= head.rfind('\n').map_or(0, |at| at + 1);
            }
        }
        self.blocks.splice(index..=index, lines);
    }

    /// Replaces the selection with plain text; line breaks start new blocks
    /// (or stay inside a code block). Empty text with nothing selected changes
    /// nothing: no undo step, the redo steps stay and the revision stands.
    pub fn insert_text(&mut self, text: &str) {
        if text.is_empty() && !self.has_selection() {
            return;
        }
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let typing = text.chars().count() == 1 && text != "\n" && !self.has_selection();
        self.record(typing);
        let typing = self.typing.clone();
        self.remove_selection();
        let position = self.cursor;
        let block = &mut self.blocks[position.block];
        // Every line takes the marks at the caret.
        let marks = typing
            .clone()
            .unwrap_or_else(|| block.marks_before(position.offset));
        let code = block.kind == BlockKind::Code;
        let (first, rest) = match text.split_once('\n') {
            Some((first, rest)) if !code => (first, Some(rest)),
            _ => (text.as_str(), None),
        };
        block.insert(position.offset, first, marks.clone());
        self.cursor.offset += first.len();
        if let Some(rest) = rest {
            self.split_block();
            self.insert_lines(rest, &marks);
        }
        self.past_grapheme();
        self.typing = typing;
    }

    /// Puts the lines of `text` at the cursor, which is at the start of a
    /// block: each but the last as a block of that kind before it, all at once
    /// so that the blocks after them move once, and the last one into it.
    fn insert_lines(&mut self, text: &str, marks: &Marks) {
        let at = self.cursor.block;
        let kind = self.blocks[at].kind;
        let mut lines: Vec<&str> = text.split('\n').collect();
        let last = lines.pop().unwrap_or_default();
        self.cursor = RichPosition {
            block: at + lines.len(),
            offset: last.len(),
        };
        self.blocks[at].insert(0, last, marks.clone());
        let blocks = lines.into_iter().map(|line| {
            let mut block = Block {
                kind,
                runs: Vec::new(),
            };
            block.insert(0, line, marks.clone());
            block
        });
        self.blocks.splice(at..at, blocks);
    }

    fn split_block(&mut self) {
        let position = self.cursor;
        let block = &mut self.blocks[position.block];
        let at_end = position.offset >= block.len();
        let tail = block.split_off(position.offset);
        // A heading is followed by body text, not by another heading.
        let kind = match block.kind {
            BlockKind::Heading(_) if at_end => BlockKind::Paragraph,
            kind => kind,
        };
        self.blocks
            .insert(position.block + 1, Block { kind, runs: tail });
        self.cursor = RichPosition {
            block: position.block + 1,
            offset: 0,
        };
        self.anchor = self.cursor;
    }

    /// Enter: removes the selection and splits the block. An empty list item
    /// or quote becomes a paragraph instead, and a second Enter at the end of
    /// a code block leaves it. Splitting a heading at its end leaves a
    /// paragraph after it.
    pub fn newline(&mut self) {
        // Formatting continues on the new line, as in word processors.
        let marks = Some(self.marks()).filter(|marks| *marks != Marks::default());
        self.record(false);
        self.remove_selection();
        let position = self.cursor;
        let block = &mut self.blocks[position.block];
        match block.kind {
            BlockKind::Bullet | BlockKind::Numbered | BlockKind::Quote if block.is_empty() => {
                block.kind = BlockKind::Paragraph;
            }
            BlockKind::Code => {
                let text = block.text();
                if position.offset == text.len() && text.ends_with('\n') {
                    block.remove(text.len() - 1..text.len());
                    self.blocks.insert(position.block + 1, Block::default());
                    self.cursor = RichPosition {
                        block: position.block + 1,
                        offset: 0,
                    };
                } else {
                    block.insert(position.offset, "\n", Marks::default());
                    self.cursor.offset += 1;
                }
            }
            _ => self.split_block(),
        }
        self.anchor = self.cursor;
        self.typing = marks.map(|marks| Marks {
            link: None,
            ..marks
        });
    }

    fn delete_towards(&mut self, motion: RichMotion) {
        let mut target = None;
        if !self.has_selection() {
            let moved = self.moved(self.cursor, motion);
            if moved == self.cursor {
                return;
            }
            target = Some(moved);
        }
        // Recorded first: undo brings the caret back, not what was deleted
        // selected.
        self.record(false);
        if let Some(target) = target {
            self.anchor = target;
        }
        self.remove_selection();
        self.past_grapheme();
    }

    /// At the start of a styled block, Backspace first turns it into a
    /// paragraph; at the start of a paragraph it joins the previous block.
    pub fn backspace(&mut self, word: bool) {
        let at_start = !self.has_selection() && self.cursor.offset == 0;
        let block = &mut self.blocks[self.cursor.block];
        if at_start && block.kind != BlockKind::Paragraph {
            self.record(false);
            self.blocks[self.cursor.block].kind = BlockKind::Paragraph;
            self.split_lines(self.cursor.block);
            return;
        }
        self.delete_towards(if word {
            RichMotion::WordLeft
        } else {
            RichMotion::Left
        });
    }

    /// Forward delete: removes the selection, or else the character after the
    /// cursor, or the word after it when `word` is set. At the end of a block
    /// it joins the next block.
    pub fn delete(&mut self, word: bool) {
        self.delete_towards(if word {
            RichMotion::WordRight
        } else {
            RichMotion::Right
        });
    }

    fn each_selected(&mut self, mut change: impl FnMut(&mut Block, Range<usize>)) {
        let (start, end) = self.selection();
        for index in start.block..=end.block {
            let range = block_range(&self.blocks, index, start, end);
            change(&mut self.blocks[index], range);
        }
    }

    /// The marks typing would produce: the ones a toggle at the caret or a
    /// line break left for the next typing, if any; else those of the
    /// character before the caret, or of the first selected character (of the
    /// last character of its block when the selection starts at the end of
    /// the block).
    #[must_use]
    pub fn marks(&self) -> Marks {
        if let Some(marks) = &self.typing {
            return marks.clone();
        }
        let (start, _) = self.selection();
        let probe = if self.has_selection() {
            start.offset + 1
        } else {
            start.offset
        };
        self.blocks[start.block].marks_before(probe)
    }

    /// With a selection: removes the mark when all of it has it, otherwise
    /// adds it. At a caret: toggles it for the text typed next.
    pub fn toggle_mark(&mut self, mark: Mark) {
        if !self.has_selection() {
            let mut marks = self.marks();
            let on = !marks.has(mark);
            marks.set(mark, on);
            self.typing = Some(marks);
            return;
        }
        let (start, end) = self.selection();
        let all = (start.block..=end.block).all(|index| {
            let range = block_range(&self.blocks, index, start, end);
            self.blocks[index].all(range, |marks| marks.has(mark))
        });
        self.record(false);
        self.each_selected(|block, range| block.each(range, |marks| marks.set(mark, !all)));
    }

    /// Links the selection to `target`, or unlinks it with `None`. Without a
    /// selection it does nothing.
    pub fn set_link(&mut self, target: Option<&str>) {
        if !self.has_selection() {
            return;
        }
        self.record(false);
        let target = target.map(str::to_owned);
        self.each_selected(|block, range| {
            block.each(range, |marks| marks.link.clone_from(&target));
        });
    }

    /// The kind of the block the cursor is in.
    #[must_use]
    pub fn block_kind(&self) -> BlockKind {
        self.blocks[self.cursor.block].kind
    }

    /// Sets the kind of every selected block; the kind they all already have
    /// toggles back to paragraphs. A code block with several lines that
    /// becomes another kind becomes one block for each line.
    pub fn set_block_kind(&mut self, kind: BlockKind) {
        let (start, end) = self.selection();
        let blocks = start.block..=end.block;
        let all = self.blocks[blocks.clone()]
            .iter()
            .all(|block| block.kind == kind);
        self.record(false);
        let kind = if all { BlockKind::Paragraph } else { kind };
        // The selected blocks go back one at a time at the end of the list, so
        // that one which becomes several moves no other block.
        let after = self.blocks.split_off(end.block + 1);
        for mut block in self.blocks.split_off(*blocks.start()) {
            block.kind = kind;
            self.blocks.push(block);
            self.split_lines(self.blocks.len() - 1);
        }
        self.blocks.extend(after);
    }

    /// Selected text; blocks join with line breaks.
    #[must_use]
    pub fn selected_text(&self) -> String {
        let (start, end) = self.selection();
        (start.block..=end.block)
            .map(|index| {
                let range = block_range(&self.blocks, index, start, end);
                self.blocks[index].text()[range].to_owned()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Removes the selection and returns its text, as
    /// [`RichDocument::selected_text`] gives it. With nothing selected it
    /// changes nothing and returns an empty string.
    pub fn cut(&mut self) -> String {
        let text = self.selected_text();
        if self.has_selection() {
            self.record(false);
            self.remove_selection();
            self.past_grapheme();
        }
        text
    }

    /// The whole text without formatting, blocks separated by a line break.
    pub fn plain_text(&self) -> String {
        self.blocks
            .iter()
            .map(Block::text)
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// CommonMark-style text: `#` headings, `-` and `1.` lists, `>` quotes,
    /// fenced code, `**bold**`, `*italic*`, `` `code` ``, `~~strike~~`,
    /// `<u>underline</u>` and `[text](target)` links.
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        let mut number = 0;
        for (index, block) in self.blocks.iter().enumerate() {
            number = if block.kind == BlockKind::Numbered {
                number + 1
            } else {
                0
            };
            let list = |kind| matches!(kind, BlockKind::Bullet | BlockKind::Numbered);
            if index > 0 && !(list(block.kind) && self.blocks[index - 1].kind == block.kind) {
                out.push('\n');
            }
            if block.kind == BlockKind::Code {
                let text = block.text();
                // Longer than any line of backticks the code holds itself,
                // indented or not: the reader trims a closing fence.
                let longest = text.lines().map(str::trim_start).map(backticks);
                let fence = "`".repeat(longest.max().unwrap_or(0).max(2) + 1);
                for part in [&fence, "\n", &text, "\n", &fence, "\n"] {
                    out.push_str(part);
                }
                continue;
            }
            match block.kind {
                BlockKind::Heading(level) => {
                    out.push_str(&"#".repeat(level.clamp(1, 3) as usize));
                    out.push(' ');
                }
                BlockKind::Bullet => out.push_str("- "),
                BlockKind::Numbered => out.push_str(&format!("{number}. ")),
                BlockKind::Quote => out.push_str("> "),
                _ => {}
            }
            // Marks open and close as a stack in a fixed order, so neighbouring
            // runs share their common marks instead of colliding delimiters.
            // Emphasis cannot open before whitespace or close after it, so
            // the whitespace at the end of a run waits in `space` until it is
            // known which delimiters come before it.
            let content = out.len();
            let mut open: Vec<Level> = Vec::new();
            let mut space = String::new();
            for run in &block.runs {
                let text = run.text.as_str();
                let (mut lead, body, trail) = if run.marks.code {
                    ("", text, "")
                } else {
                    let body = text.trim();
                    let (lead, rest) = text.split_at(text.len() - text.trim_start().len());
                    (lead, body, &rest[body.len()..])
                };
                let mut wanted = Level::of(&run.marks);
                let common = open.iter().zip(&wanted).take_while(|(a, b)| a == b).count();
                if body.is_empty() {
                    // Whitespace alone starts no emphasis.
                    let mut at = 0;
                    wanted.retain(|level| {
                        at += 1;
                        at <= common || !level.emphasis()
                    });
                }
                close_levels(&mut out, &mut open, common, &mut space);
                if !body.is_empty() || wanted.len() > common {
                    out.push_str(&space);
                    space.clear();
                }
                for level in &wanted[common..] {
                    if level.emphasis() {
                        out.push_str(core::mem::take(&mut lead));
                    }
                    out.push_str(level.open());
                    open.push(level.clone());
                }
                if body.is_empty() {
                    space.push_str(lead);
                    continue;
                }
                out.push_str(lead);
                if run.marks.code {
                    push_code(&mut out, body);
                } else {
                    let mut previous = None;
                    let mut chars = body.chars().peekable();
                    while let Some(ch) = chars.next() {
                        // An underscore is emphasis only at the edge of a
                        // word, so `snake_case` and a lone `_` stay readable.
                        let next = chars.peek().copied();
                        let letter = |ch: Option<char>| ch.is_some_and(char::is_alphanumeric);
                        let beside = |ch: Option<char>| ch.is_some_and(|ch| !ch.is_whitespace());
                        let underscore = ch == '_'
                            && (beside(previous) || beside(next))
                            && !(letter(previous) && letter(next));
                        if underscore || matches!(ch, '\\' | '*' | '`' | '[' | ']' | '~' | '<') {
                            out.push('\\');
                        }
                        out.push(ch);
                        previous = Some(ch);
                    }
                }
                space.push_str(trail);
            }
            close_levels(&mut out, &mut open, 0, &mut space);
            out.push_str(&space);
            // A heading's text starts no block of its own.
            if !matches!(block.kind, BlockKind::Heading(_))
                && let Some(at) = block_starter(&out[content..])
            {
                out.insert(content + at, '\\');
            }
            out.push('\n');
        }
        out
    }

    /// Reads Markdown as one block per line, a line ending at `\n`, `\r\n` or a
    /// lone `\r`: `#`, `##` and `###` headings,
    /// `-` and `*` bullets, numbered items (digits, a full stop and a space)
    /// and `> ` quotes, each at the start of the line, with the inline marks
    /// `to_markdown` writes and backslash escapes. A line that starts with
    /// three backticks or more (after any indentation), with no backtick
    /// after them, opens a code
    /// block that a line of at least as many closes, or the end of the text
    /// does. Blank lines are skipped, and
    /// anything not recognised stays literal text.
    #[must_use]
    pub fn from_markdown(text: &str) -> Self {
        let mut blocks = Vec::new();
        let mut code: Option<(usize, Vec<&str>)> = None;
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        for line in normalized.lines() {
            if let Some((fence, lines)) = &mut code {
                let end = line.trim();
                if backticks(end) >= *fence && backticks(end) == end.len() {
                    blocks.push(Block::new(BlockKind::Code, &lines.join("\n")));
                    code = None;
                } else {
                    lines.push(line);
                }
                continue;
            }
            let opening = line.trim_start();
            let fence = backticks(opening);
            if fence >= 3 && !opening[fence..].contains('`') {
                code = Some((fence, Vec::new()));
                continue;
            }
            if line.trim().is_empty() {
                continue;
            }
            let numbered = line.split_once(". ").filter(|(digits, _)| {
                !digits.is_empty() && digits.chars().all(|ch| ch.is_ascii_digit())
            });
            let (kind, rest) = if let Some(rest) = line.strip_prefix("### ") {
                (BlockKind::Heading(3), rest)
            } else if let Some(rest) = line.strip_prefix("## ") {
                (BlockKind::Heading(2), rest)
            } else if let Some(rest) = line.strip_prefix("# ") {
                (BlockKind::Heading(1), rest)
            } else if let Some(rest) = line.strip_prefix("- ").or(line.strip_prefix("* ")) {
                (BlockKind::Bullet, rest)
            } else if let Some(rest) = line.strip_prefix("> ") {
                (BlockKind::Quote, rest)
            } else if let Some((_, rest)) = numbered {
                (BlockKind::Numbered, rest)
            } else {
                (BlockKind::Paragraph, line)
            };
            let mut runs = Vec::new();
            inline(rest, &Marks::default(), &mut runs);
            blocks.push(Block { kind, runs });
        }
        if let Some((_, lines)) = code {
            blocks.push(Block::new(BlockKind::Code, &lines.join("\n")));
        }
        Self::from_blocks(blocks)
    }
}

/// One nesting level of inline Markdown, outermost first.
#[derive(Clone, Debug, PartialEq)]
enum Level {
    Link(String),
    Bold,
    Italic,
    Underline,
    Strikethrough,
}

impl Level {
    fn of(marks: &Marks) -> Vec<Self> {
        let mut levels = Vec::new();
        if let Some(target) = &marks.link {
            levels.push(Self::Link(target.clone()));
        }
        for (on, level) in [
            // Outside the emphasis, so that it covers the whitespace at
            // the ends of a run, which emphasis cannot.
            (marks.underline, Self::Underline),
            (marks.bold, Self::Bold),
            (marks.italic, Self::Italic),
            (marks.strikethrough, Self::Strikethrough),
        ] {
            if on {
                levels.push(level);
            }
        }
        levels
    }
    fn emphasis(&self) -> bool {
        matches!(self, Self::Bold | Self::Italic | Self::Strikethrough)
    }
    fn open(&self) -> &'static str {
        match self {
            Self::Link(_) => "[",
            Self::Bold => "**",
            Self::Italic => "*",
            Self::Underline => "<u>",
            Self::Strikethrough => "~~",
        }
    }
    fn close(&self) -> String {
        match self {
            Self::Link(target) => {
                let escaped = target
                    .replace('\\', "\\\\")
                    .replace('(', "\\(")
                    .replace(')', "\\)")
                    // A backtick would start a code span that runs past `)`.
                    .replace('`', "\\`");
                format!("]({escaped})")
            }
            Self::Underline => "</u>".into(),
            other => other.open().into(),
        }
    }
}

/// Closes the levels above the first `keep`. Whitespace that waits goes inside
/// a link or an underline, and after the end of emphasis.
fn close_levels(out: &mut String, open: &mut Vec<Level>, keep: usize, space: &mut String) {
    for level in open.drain(keep..).rev() {
        if !level.emphasis() {
            out.push_str(space);
            space.clear();
        }
        out.push_str(&level.close());
    }
}

/// Where a backslash keeps `line` from being read as the start of a heading, a
/// quote, a list item or a thematic break. The other block starters begin with
/// a character that is escaped wherever it is.
fn block_starter(line: &str) -> Option<usize> {
    let rest = line.trim_start_matches(' ');
    let indent = line.len() - rest.len();
    if indent > 3 {
        return None;
    }
    let ends = |tail: &str| tail.is_empty() || tail.starts_with([' ', '\t']);
    let digits = rest.len()
        - rest
            .trim_start_matches(|ch: char| ch.is_ascii_digit())
            .len();
    let starts = match rest.chars().next()? {
        '>' => true,
        '#' => {
            let tail = rest.trim_start_matches('#');
            rest.len() - tail.len() <= 6 && ends(tail)
        }
        '-' | '+' if ends(&rest[1..]) => true,
        mark @ ('-' | '_') => {
            rest.chars().all(|ch| ch == mark || ch == ' ' || ch == '\t')
                && rest.matches(mark).count() >= 3
        }
        _ => digits > 0 && rest[digits..].starts_with(['.', ')']) && ends(&rest[digits + 1..]),
    };
    // A number is no escape: the backslash goes before the stop after it.
    starts.then_some(indent + digits)
}

/// How many backticks `text` starts with.
fn backticks(text: &str) -> usize {
    text.len() - text.trim_start_matches('`').len()
}

/// A code span, fenced by more backticks than it holds in a row, with a space
/// of padding where the fence would run into the code.
fn push_code(out: &mut String, code: &str) {
    let longest = code.split(|ch| ch != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest + 1);
    let spaced = code.starts_with(' ') && code.ends_with(' ') && !code.trim().is_empty();
    let pad = if spaced || code.starts_with('`') || code.ends_with('`') {
        " "
    } else {
        ""
    };
    for part in [&fence, pad, code, pad, &fence] {
        out.push_str(part);
    }
}

/// What a search of the text of one `inline` call has looked for.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Search {
    /// A closer, past escapes and code spans.
    Closer(&'static str),
    /// A run of this many backticks.
    Fence(usize),
}

/// The searches that found nothing, as the length of the longest rest of the
/// text each was run on. Every search starts where the text is read, so one
/// that found nothing in a rest finds nothing in any shorter one, and a line
/// of unmatched openers is scanned once instead of once for each.
#[derive(Default)]
struct Misses(BTreeMap<Search, usize>);

impl Misses {
    fn known(&self, search: Search, rest: usize) -> bool {
        self.0.get(&search).is_some_and(|longest| rest <= *longest)
    }

    fn note(&mut self, search: Search, rest: usize) {
        let longest = self.0.entry(search).or_default();
        *longest = (*longest).max(rest);
    }
}

/// The code of the span `text` starts with, and the span's length.
fn code_span<'a>(text: &'a str, misses: &mut Misses) -> Option<(&'a str, usize)> {
    let fence = backticks(text);
    let search = Search::Fence(fence);
    if misses.known(search, text.len()) {
        return None;
    }
    let mut at = fence;
    while fence > 0 && at < text.len() {
        let Some(found) = text[at..].find('`') else {
            break;
        };
        let next = at + found;
        let run = backticks(&text[next..]);
        if run == fence {
            let code = &text[fence..next];
            let padded = code.starts_with(' ') && code.ends_with(' ') && !code.trim().is_empty();
            let code = if padded {
                &code[1..code.len() - 1]
            } else {
                code
            };
            return Some((code, next + run));
        }
        at = next + run;
    }
    misses.note(search, text.len());
    None
}

/// Where `close` is next in `text`, past escaped characters and code spans.
fn find_closer(text: &str, close: &'static str, misses: &mut Misses) -> Option<usize> {
    let search = Search::Closer(close);
    if misses.known(search, text.len()) {
        return None;
    }
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        if rest.starts_with(close) {
            return Some(at);
        }
        let mut chars = rest.chars();
        let first = chars.next()?;
        at += match first {
            '\\' => 1 + chars.next().map_or(0, char::len_utf8),
            '`' => code_span(rest, misses).map_or(backticks(rest), |(_, length)| length),
            _ => first.len_utf8(),
        };
    }
    misses.note(search, text.len());
    None
}

/// Whether an italic opened in `text` is still open at its end.
fn italic_is_open(text: &str) -> bool {
    let mut open = false;
    let mut rest = text;
    let mut misses = Misses::default();
    while let Some(at) = find_closer(rest, "*", &mut misses) {
        open = !open;
        rest = &rest[at + 1..];
    }
    open
}

/// A link's target as it was before it was escaped.
fn unescape_target(target: &str) -> String {
    let mut out = String::new();
    let mut chars = target.chars().peekable();
    while let Some(ch) = chars.next() {
        match (ch, chars.peek()) {
            ('\\', Some(&next @ ('\\' | '(' | ')' | '`'))) => {
                out.push(next);
                chars.next();
            }
            _ => out.push(ch),
        }
    }
    out
}

/// An opening delimiter, its closer and the mark it adds.
type Delimiter = (&'static str, &'static str, fn(&mut Marks));

/// Parses inline Markdown into runs carrying `marks` plus what they add.
fn inline(text: &str, marks: &Marks, out: &mut Vec<InlineRun>) {
    let mut plain = String::new();
    let mut rest = text;
    let mut misses = Misses::default();
    let flush = |plain: &mut String, out: &mut Vec<InlineRun>| {
        if !plain.is_empty() {
            out.push(InlineRun {
                text: core::mem::take(plain),
                marks: marks.clone(),
            });
        }
    };
    while let Some(ch) = rest.chars().next() {
        if ch == '\\' && rest.len() > 1 {
            let escaped = rest[1..].chars().next().unwrap();
            plain.push(escaped);
            rest = &rest[1 + escaped.len_utf8()..];
            continue;
        }
        if ch == '`' {
            if let Some((code, length)) =
                code_span(rest, &mut misses).filter(|(code, _)| !code.is_empty())
            {
                flush(&mut plain, out);
                let mut inner = marks.clone();
                inner.code = true;
                out.push(InlineRun {
                    text: code.to_owned(),
                    marks: inner,
                });
                rest = &rest[length..];
            } else {
                let run = backticks(rest);
                plain.push_str(&rest[..run]);
                rest = &rest[run..];
            }
            continue;
        }
        let delimited: [Delimiter; 4] = [
            ("**", "**", |marks| marks.bold = true),
            ("~~", "~~", |marks| marks.strikethrough = true),
            ("<u>", "</u>", |marks| marks.underline = true),
            ("*", "*", |marks| marks.italic = true),
        ];
        let mut matched = false;
        for (open, close, apply) in delimited {
            let Some(body) = rest.strip_prefix(open) else {
                continue;
            };
            let Some(mut end) = find_closer(body, close, &mut misses).filter(|end| *end > 0) else {
                continue;
            };
            // In `**bold *both***` the first `*` of the run closes the italic.
            if open == "**" && body[end + 2..].starts_with('*') && italic_is_open(&body[..end]) {
                end += 1;
            }
            flush(&mut plain, out);
            let mut inner = marks.clone();
            apply(&mut inner);
            inline(&body[..end], &inner, out);
            rest = &body[end + close.len()..];
            matched = true;
            break;
        }
        if matched {
            continue;
        }
        if ch == '['
            && let Some(label_end) = find_closer(rest, "](", &mut misses)
        {
            if let Some(target_end) = find_closer(&rest[label_end..], ")", &mut misses) {
                flush(&mut plain, out);
                let mut inner = marks.clone();
                inner.link = Some(unescape_target(
                    &rest[label_end + 2..label_end + target_end],
                ));
                inline(&rest[1..label_end], &inner, out);
                rest = &rest[label_end + target_end + 1..];
                continue;
            }
            // No `)` follows this `](` or any later one, so a later `[` has no
            // link to find either.
            misses.note(Search::Closer("]("), rest.len());
        }
        plain.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    flush(&mut plain, out);
}

#[cfg(test)]
mod tests;
