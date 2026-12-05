//! The app-owned model of the WYSIWYG editor: blocks of marked runs, one
//! selection, snapshot undo and a Markdown subset for loading and saving.
use alloc::borrow::ToOwned;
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
    pub fn text(&self) -> String {
        self.runs.iter().map(|run| run.text.as_str()).collect()
    }

    /// Length of the block's plain text in bytes.
    pub fn len(&self) -> usize {
        self.runs.iter().map(|run| run.text.len()).sum()
    }

    /// Whether the block has no text.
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
    anchor: RichPosition,
    cursor: RichPosition,
}

const HISTORY: usize = 300;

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

pub(crate) fn word_class(ch: char) -> u8 {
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
    pub fn new() -> Self {
        Self::default()
    }

    /// A document of `blocks`, with the cursor at the start and no undo
    /// history. An empty list becomes one empty paragraph. Empty runs are
    /// dropped and neighbouring runs with equal marks merged.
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
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }
    /// A counter that grows with every edit, undo and redo included, even an
    /// edit that leaves the blocks as they were, such as making a paragraph a
    /// paragraph. Moving the cursor, selecting, or toggling a mark at a caret
    /// does not change it. It starts at zero.
    pub fn revision(&self) -> u64 {
        self.revision
    }
    /// The end of the selection that stays put while it is extended. It is the
    /// same as [`RichDocument::cursor`] when nothing is selected.
    pub fn anchor(&self) -> RichPosition {
        self.anchor
    }
    /// The end of the selection that moves, where typing goes. It may come
    /// before the anchor.
    pub fn cursor(&self) -> RichPosition {
        self.cursor
    }
    /// The selection as `(start, end)` in document order, whichever of the
    /// anchor and the cursor comes first. Both are equal when nothing is
    /// selected.
    pub fn selection(&self) -> (RichPosition, RichPosition) {
        (self.anchor.min(self.cursor), self.anchor.max(self.cursor))
    }
    /// Whether any text is selected.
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
        self.anchor = RichPosition {
            block: position.block,
            offset: start,
        };
        self.cursor = RichPosition {
            block: position.block,
            offset: start + word.len(),
        };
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
                let mut chars = text[..from.offset].char_indices().rev().peekable();
                while chars.peek().is_some_and(|(_, ch)| word_class(*ch) == 0) {
                    chars.next();
                }
                let class = chars.peek().map(|(_, ch)| word_class(*ch));
                let mut offset = chars.peek().map_or(0, |(index, ch)| index + ch.len_utf8());
                while let Some((index, ch)) = chars.peek().copied() {
                    if Some(word_class(ch)) != class {
                        break;
                    }
                    offset = index;
                    chars.next();
                }
                RichPosition { offset, ..from }
            }
            RichMotion::WordRight if from.offset >= text.len() => {
                self.moved(from, RichMotion::Right)
            }
            RichMotion::WordRight => {
                let mut chars = text[from.offset..].char_indices().peekable();
                let class = chars.peek().map(|(_, ch)| word_class(*ch));
                while chars
                    .peek()
                    .is_some_and(|(_, ch)| Some(word_class(*ch)) == class && class != Some(0))
                {
                    chars.next();
                }
                while chars.peek().is_some_and(|(_, ch)| word_class(*ch) == 0) {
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
        Snapshot {
            blocks: self.blocks.clone(),
            anchor: self.anchor,
            cursor: self.cursor,
        }
    }

    /// Records the state before a change. Consecutive typing is one step.
    fn record(&mut self, typing: bool) {
        if !(typing && self.coalesce) {
            self.undo.push(self.snapshot());
            if self.undo.len() > HISTORY {
                self.undo.remove(0);
            }
        }
        self.coalesce = typing;
        self.redo.clear();
        self.revision += 1;
    }

    /// Whether [`RichDocument::undo`] has a change to revert.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    /// Whether [`RichDocument::redo`] has a change to reapply.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Reverts the last change, restoring the selection it had, and returns
    /// true; returns false when there is nothing to revert. Consecutive typed
    /// characters are one step, and the history keeps the last 300 steps.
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
    }

    /// Replaces the selection with plain text; line breaks start new blocks
    /// (or stay inside a code block).
    pub fn insert_text(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let typing = text.chars().count() == 1 && text != "\n" && !self.has_selection();
        self.record(typing);
        let marks = self.typing.clone();
        self.remove_selection();
        let code = self.blocks[self.cursor.block].kind == BlockKind::Code;
        let mut lines = text.split('\n');
        let insert = |document: &mut Self, piece: &str| {
            let position = document.cursor;
            let block = &mut document.blocks[position.block];
            let marks = marks
                .clone()
                .unwrap_or_else(|| block.marks_before(position.offset));
            block.insert(position.offset, piece, marks);
            document.cursor.offset += piece.len();
        };
        if code {
            insert(self, &text);
        } else {
            if let Some(first) = lines.next() {
                insert(self, first);
            }
            for line in lines {
                self.split_block();
                insert(self, line);
            }
        }
        self.anchor = self.cursor;
        self.typing = marks;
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
        if !self.has_selection() {
            let target = self.moved(self.cursor, motion);
            if target == self.cursor {
                return;
            }
            self.anchor = target;
        }
        self.record(false);
        self.remove_selection();
    }

    /// At the start of a styled block, Backspace first turns it into a
    /// paragraph; at the start of a paragraph it joins the previous block.
    pub fn backspace(&mut self, word: bool) {
        let at_start = !self.has_selection() && self.cursor.offset == 0;
        let block = &mut self.blocks[self.cursor.block];
        if at_start && block.kind != BlockKind::Paragraph {
            self.record(false);
            self.blocks[self.cursor.block].kind = BlockKind::Paragraph;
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
        self.each_selected(|block, range| block.each(range, |marks| marks.link = target.clone()));
    }

    /// The kind of the block the cursor is in.
    pub fn block_kind(&self) -> BlockKind {
        self.blocks[self.cursor.block].kind
    }

    /// Sets the kind of every selected block; the kind they all already have
    /// toggles back to paragraphs.
    pub fn set_block_kind(&mut self, kind: BlockKind) {
        let (start, end) = self.selection();
        let blocks = start.block..=end.block;
        let all = self.blocks[blocks.clone()]
            .iter()
            .all(|block| block.kind == kind);
        self.record(false);
        for block in &mut self.blocks[blocks] {
            block.kind = if all { BlockKind::Paragraph } else { kind };
        }
    }

    /// Selected text; blocks join with line breaks.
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
                // Longer than any line of backticks the code holds itself.
                let fence = "`".repeat(text.lines().map(backticks).max().unwrap_or(0).max(2) + 1);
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

    /// Reads Markdown as one block per line: `#`, `##` and `###` headings,
    /// `-` and `*` bullets, numbered items (digits, a full stop and a space)
    /// and `> ` quotes, each at the start of the line, with the inline marks
    /// `to_markdown` writes and backslash escapes. A line that starts with
    /// three backticks or more, with no backtick after them, opens a code
    /// block that a line of at least as many closes, or the end of the text
    /// does. Blank lines are skipped, and
    /// anything not recognised stays literal text.
    pub fn from_markdown(text: &str) -> Self {
        let mut blocks = Vec::new();
        let mut code: Option<(usize, Vec<&str>)> = None;
        let normalized = text.replace("\r\n", "\n");
        for line in normalized.lines() {
            if let Some((fence, lines)) = &mut code {
                let end = line.trim_end();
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
            (marks.bold, Self::Bold),
            (marks.italic, Self::Italic),
            (marks.underline, Self::Underline),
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
                    .replace(')', "\\)");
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

/// The code of the span `text` starts with, and the span's length.
fn code_span(text: &str) -> Option<(&str, usize)> {
    let fence = backticks(text);
    let mut at = fence;
    while fence > 0 && at < text.len() {
        let next = at + text[at..].find('`')?;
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
    None
}

/// Where `close` is next in `text`, past escaped characters and code spans.
fn find_closer(text: &str, close: &str) -> Option<usize> {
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
            '`' => code_span(rest).map_or(backticks(rest), |(_, length)| length),
            _ => first.len_utf8(),
        };
    }
    None
}

/// Whether an italic opened in `text` is still open at its end.
fn italic_is_open(text: &str) -> bool {
    let mut open = false;
    let mut rest = text;
    while let Some(at) = find_closer(rest, "*") {
        open = !open;
        rest = &rest[at + 1..];
    }
    open
}

/// A link's target as it was before its parentheses were escaped.
fn unescape_target(target: &str) -> String {
    let mut out = String::new();
    let mut chars = target.chars().peekable();
    while let Some(ch) = chars.next() {
        match (ch, chars.peek()) {
            ('\\', Some(&next @ ('\\' | '(' | ')'))) => {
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
            if let Some((code, length)) = code_span(rest).filter(|(code, _)| !code.is_empty()) {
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
            let Some(mut end) = find_closer(body, close).filter(|end| *end > 0) else {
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
            && let Some(label_end) = find_closer(rest, "](")
            && let Some(target_end) = find_closer(&rest[label_end..], ")")
        {
            flush(&mut plain, out);
            let mut inner = marks.clone();
            inner.link = Some(unescape_target(
                &rest[label_end + 2..label_end + target_end],
            ));
            inline(&rest[1..label_end], &inner, out);
            rest = &rest[label_end + target_end + 1..];
            continue;
        }
        plain.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    flush(&mut plain, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(block: usize, offset: usize) -> RichPosition {
        RichPosition { block, offset }
    }

    fn shape(document: &RichDocument) -> Vec<(BlockKind, String)> {
        document
            .blocks()
            .iter()
            .map(|block| (block.kind, block.text()))
            .collect()
    }

    #[test]
    fn typing_marks_selection_marks_and_links_split_and_merge_runs() {
        let mut document = RichDocument::new();
        document.insert_text("plain ");
        document.toggle_mark(Mark::Bold);
        document.insert_text("bold");
        document.toggle_mark(Mark::Bold);
        document.insert_text(" tail");
        let runs: Vec<_> = document.blocks()[0]
            .runs
            .iter()
            .map(|run| (run.text.as_str(), run.marks.bold))
            .collect();
        assert_eq!(runs, [("plain ", false), ("bold", true), (" tail", false)]);

        // Adding a mark over a mixed range covers all of it; again removes it.
        document.set_cursor(at(0, 3), false);
        document.set_cursor(at(0, 12), true);
        document.toggle_mark(Mark::Bold);
        assert!(document.blocks()[0].all(3..12, |marks| marks.bold));
        assert!(document.marks().bold);
        document.toggle_mark(Mark::Bold);
        assert_eq!(document.blocks()[0].runs.len(), 1);
        document.toggle_mark(Mark::Italic);
        document.set_link(Some("https://example.test"));
        let linked = &document.blocks()[0].runs[1];
        assert_eq!(linked.text, "in bold t");
        assert!(linked.marks.italic && linked.marks.link.is_some());
        document.undo();
        document.undo();
        assert_eq!(document.blocks()[0].runs.len(), 1);
    }

    #[test]
    fn enter_backspace_and_cross_block_deletes_keep_structure_sane() {
        let mut document = RichDocument::new();
        document.set_block_kind(BlockKind::Heading(1));
        document.insert_text("Title");
        document.newline();
        document.insert_text("Body one\nBody two");
        document.set_block_kind(BlockKind::Bullet);
        document.newline();
        document.insert_text("second");
        document.newline();
        // Enter on the empty item leaves the list.
        document.newline();
        assert_eq!(
            shape(&document),
            [
                (BlockKind::Heading(1), "Title".into()),
                (BlockKind::Paragraph, "Body one".into()),
                (BlockKind::Bullet, "Body two".into()),
                (BlockKind::Bullet, "second".into()),
                (BlockKind::Paragraph, String::new()),
            ]
        );
        // Backspace at a paragraph start joins; at a list item start it unlists first.
        document.backspace(false);
        assert_eq!(document.blocks().len(), 4);
        assert_eq!(document.cursor(), at(3, 6));
        document.set_cursor(at(2, 0), false);
        document.backspace(false);
        assert_eq!(document.blocks()[2].kind, BlockKind::Paragraph);
        document.backspace(false);
        assert_eq!(document.blocks()[1].text(), "Body oneBody two");
        // A selection across blocks collapses them into one.
        document.set_cursor(at(0, 2), false);
        document.set_cursor(at(2, 3), true);
        assert_eq!(document.selected_text(), "tle\nBody oneBody two\nsec");
        document.insert_text("X");
        assert_eq!(shape(&document), [(BlockKind::Heading(1), "TiXond".into())]);
        document.undo();
        assert_eq!(document.blocks().len(), 3);
    }

    #[test]
    fn code_blocks_keep_line_breaks_and_a_second_enter_leaves_them() {
        let mut document = RichDocument::new();
        document.set_block_kind(BlockKind::Code);
        document.insert_text("let a = 1;");
        document.newline();
        document.insert_text("let b = 2;");
        assert_eq!(document.blocks()[0].text(), "let a = 1;\nlet b = 2;");
        document.newline();
        document.newline();
        assert_eq!(
            shape(&document),
            [
                (BlockKind::Code, "let a = 1;\nlet b = 2;".into()),
                (BlockKind::Paragraph, String::new()),
            ]
        );
    }

    #[test]
    fn movement_covers_graphemes_words_and_block_boundaries() {
        let mut document = RichDocument::from_blocks(vec![
            Block::new(BlockKind::Paragraph, "one e\u{301}👩‍💻"),
            Block::new(BlockKind::Paragraph, "two words"),
        ]);
        document.set_cursor(at(0, 4), false);
        document.move_cursor(RichMotion::Right, false);
        assert_eq!(document.cursor(), at(0, 7));
        document.move_cursor(RichMotion::Right, false);
        document.move_cursor(RichMotion::Right, false);
        assert_eq!(document.cursor(), at(1, 0));
        document.move_cursor(RichMotion::WordRight, true);
        assert_eq!(document.selected_text(), "two ");
        document.move_cursor(RichMotion::Left, false);
        assert_eq!(document.cursor(), at(1, 0));
        document.move_cursor(RichMotion::WordLeft, false);
        assert_eq!(document.cursor().block, 0);
        document.select_word(at(1, 5));
        assert_eq!(document.selected_text(), "words");
        document.move_cursor(RichMotion::DocumentEnd, false);
        assert_eq!(document.cursor(), at(1, 9));
    }

    #[test]
    fn markdown_round_trips_blocks_marks_links_and_escapes() {
        let source = "# Title\n\nSome **bold *both*** and `code` with ~~gone~~, <u>under</u> and [a link](https://example.test/x).\n\n- first\n- second \\*literal\\*\n\n1. one\n2. two\n\n> quoted\n\n```\nfn main() {}\n\nlet x = *p;\n```\n";
        let document = RichDocument::from_markdown(source);
        let kinds: Vec<_> = document.blocks().iter().map(|block| block.kind).collect();
        assert_eq!(
            kinds,
            [
                BlockKind::Heading(1),
                BlockKind::Paragraph,
                BlockKind::Bullet,
                BlockKind::Bullet,
                BlockKind::Numbered,
                BlockKind::Numbered,
                BlockKind::Quote,
                BlockKind::Code,
            ]
        );
        let paragraph = &document.blocks()[1];
        assert_eq!(
            paragraph.text(),
            "Some bold both and code with gone, under and a link."
        );
        let both = paragraph
            .runs
            .iter()
            .find(|run| run.text == "both")
            .unwrap();
        assert!(both.marks.bold && both.marks.italic);
        let link = paragraph
            .runs
            .iter()
            .find(|run| run.text == "a link")
            .unwrap();
        assert_eq!(link.marks.link.as_deref(), Some("https://example.test/x"));
        assert_eq!(document.blocks()[3].text(), "second *literal*");
        assert_eq!(document.blocks()[7].text(), "fn main() {}\n\nlet x = *p;");
        // Writing and reading again is stable.
        let written = document.to_markdown();
        assert_eq!(
            RichDocument::from_markdown(&written).blocks(),
            document.blocks()
        );
        assert_eq!(RichDocument::from_markdown(&written).to_markdown(), written);
    }

    #[test]
    fn markdown_keeps_spaces_outside_emphasis() {
        let plain = Marks::default();
        let bold = Marks {
            bold: true,
            ..Marks::default()
        };
        let both = Marks {
            italic: true,
            ..bold.clone()
        };
        let written = |runs: &[(&str, &Marks)]| {
            let runs = runs
                .iter()
                .map(|&(text, marks)| InlineRun {
                    text: text.into(),
                    marks: marks.clone(),
                })
                .collect();
            let kind = BlockKind::Paragraph;
            RichDocument::from_blocks(vec![Block { kind, runs }]).to_markdown()
        };
        assert_eq!(written(&[("bold ", &bold), ("x", &plain)]), "**bold** x\n");
        assert_eq!(written(&[("a", &plain), (" bold", &bold)]), "a **bold**\n");
        assert_eq!(written(&[("bold ", &bold)]), "**bold** \n");
        assert_eq!(
            written(&[("a", &plain), (" ", &bold), ("b", &plain)]),
            "a b\n"
        );
        assert_eq!(
            written(&[("a", &bold), (" ", &plain), ("b", &bold)]),
            "**a** **b**\n"
        );
        assert_eq!(
            written(&[("one ", &bold), ("two ", &both), ("three", &bold)]),
            "**one *two* three**\n"
        );
        assert_eq!(
            written(&[
                ("one", &both),
                (" two ", &bold),
                (" ", &bold),
                ("x", &plain)
            ]),
            "***one* two**  x\n"
        );
    }

    #[test]
    fn markdown_escapes_text_that_would_start_a_block() {
        use BlockKind::{Bullet, Heading, Paragraph, Quote};
        for (kind, text, written) in [
            (Paragraph, "# no heading", r"\# no heading"),
            (Paragraph, "#### nor this", r"\#### nor this"),
            (Paragraph, "#hashtag", "#hashtag"),
            (Paragraph, "- no item", r"\- no item"),
            (Paragraph, "+ nor this", r"\+ nor this"),
            (Paragraph, "-5 degrees", "-5 degrees"),
            (Paragraph, "---", r"\---"),
            (Paragraph, "_ _ _", r"\_ _ _"),
            (Paragraph, "> no quote", r"\> no quote"),
            (Paragraph, "1. no list", r"1\. no list"),
            (Paragraph, "12) nor this", r"12\) nor this"),
            (Paragraph, "1.5 litres", "1.5 litres"),
            (Paragraph, "  # indented", r"  \# indented"),
            (Bullet, "# in an item", r"- \# in an item"),
            (Quote, "- in a quote", r"> \- in a quote"),
            (Heading(1), "# in a heading", "# # in a heading"),
        ] {
            let document = RichDocument::from_blocks(vec![Block::new(kind, text)]);
            let markdown = document.to_markdown();
            assert_eq!(markdown, format!("{written}\n"));
            let read = RichDocument::from_markdown(&markdown);
            assert_eq!(shape(&read), [(kind, text.into())], "{markdown}");
        }
    }
}
