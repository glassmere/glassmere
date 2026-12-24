//! The app-owned text document behind code editors and text areas: a rope,
//! one or more selections and edit-based undo. Offsets are `char` indexes.
use crate::rich_document::class_at;
use crate::{CoreError, Indentation, Motion, Selection};
use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
#[cfg(feature = "regex")]
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;
use ropey::Rope;
use std::collections::{HashMap, VecDeque};
use std::sync::OnceLock;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Debug)]
struct Edit {
    /// Start in the text before the transaction; edits ascend and never overlap.
    at: usize,
    removed: String,
    inserted: String,
}

#[derive(Clone, Debug)]
struct Transaction {
    edits: Vec<Edit>,
    before: Vec<Selection>,
    after: Vec<Selection>,
    /// Which selection was the primary one before the step, and which after it.
    primary: usize,
    after_primary: usize,
    /// Plain typing merges with the typing right before it.
    typing: bool,
}

impl Transaction {
    /// What the step holds: its texts and one record for each edit.
    fn bytes(&self) -> usize {
        let edit = |edit: &Edit| size_of::<Edit>() + edit.removed.len() + edit.inserted.len();
        self.edits.iter().map(edit).sum()
    }
}

const HISTORY: usize = 1000;
/// The most the undo steps may hold in text and edit records together; the
/// newest step stays even when it is larger. The same 64 MiB as the CPU
/// renderer's photo budget.
const HISTORY_BYTES: usize = 64 << 20;
const CHANGE_LOG: usize = 64;

/// Plain text for the code editors and text areas, owned by the application: a
/// rope with one or more selections and an undo history of up to 1000 steps,
/// fewer when their text adds up to 64 MiB.
/// The view only reads it, and each edit the user makes arrives as a
/// [`TextOp`](crate::TextOp) for [`apply`](Self::apply) or
/// [`apply_with`](Self::apply_with), or for
/// [`FindState::apply`](crate::FindState::apply) when the editor has a find bar.
///
/// Offsets into the text are counted in chars. A position is a line and a byte
/// column within it, as [`position`](Self::position) and
/// [`offset`](Self::offset) convert them. Lines end at `\n` only (see
/// [`len_lines`](Self::len_lines)).
#[derive(Clone, Debug)]
pub struct TextDocument {
    rope: Rope,
    /// Ascending and non-overlapping; the primary one drives scrolling.
    selections: Vec<Selection>,
    primary: usize,
    /// Display columns vertical moves try to return to, parallel to `selections`.
    goals: Vec<Option<usize>>,
    undo: VecDeque<Transaction>,
    redo: Vec<Transaction>,
    revision: u64,
    /// How many steps have left the front of `undo` for the history cap.
    /// With `undo.len()` it numbers the point in the history the text is at.
    dropped: usize,
    /// The point in the history that `mark_saved` recorded, or the text the
    /// document was made with. `None` once the text there cannot come back:
    /// after `set_text`, or an edit made after undoing past it.
    saved: Option<usize>,
    changes: VecDeque<(u64, usize)>,
    crlf: bool,
    /// The line with the most display columns, found by a pass over the text
    /// on first use and kept up to date by each edit after that.
    widest: OnceLock<Widest>,
    /// What one level of indentation is and where the tab stops are, for Tab,
    /// Shift+Tab, the indentation a new line gets after an opening bracket and
    /// the display columns vertical moves keep. It survives
    /// [`set_text`](Self::set_text).
    pub indentation: Indentation,
}

impl Default for TextDocument {
    fn default() -> Self {
        Self::from_text("")
    }
}

/// The widest line of a document as it was last known.
#[derive(Clone, Copy, Debug)]
struct Widest {
    line: usize,
    columns: usize,
    /// The tab width the columns were counted with.
    tab: usize,
}

impl TextDocument {
    /// An empty document with a caret at its start.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Line endings are normalized to `\n` inside the document; `text` writes
    /// `\r\n` back when the source used it.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let crlf = text.contains("\r\n");
        Self {
            rope: Rope::from_str(&normalize(text)),
            selections: vec![Selection::default()],
            primary: 0,
            goals: vec![None],
            undo: VecDeque::new(),
            redo: Vec::new(),
            revision: 0,
            dropped: 0,
            saved: Some(0),
            changes: VecDeque::new(),
            crlf,
            widest: OnceLock::new(),
            indentation: Indentation::default(),
        }
    }

    /// Replaces the content, clearing history and selections.
    pub fn set_text(&mut self, text: &str) {
        let indentation = core::mem::take(&mut self.indentation);
        let revision = self.revision + 1;
        *self = Self::from_text(text);
        self.indentation = indentation;
        self.revision = revision;
        self.saved = None;
        self.changes.push_back((revision, 0));
    }

    /// The whole text. Line breaks are `\r\n` when the text the document was made
    /// from or last set to had any, and `\n` otherwise.
    pub fn text(&self) -> String {
        let text = String::from(&self.rope);
        if self.crlf {
            text.replace('\n', "\r\n")
        } else {
            text
        }
    }

    /// The length of the text in chars, a line break counting as one.
    pub fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }
    /// The number of lines, at least one: an empty document has one empty line, and
    /// a line break at the very end starts another. A line break is `\n`, which is
    /// what `\r\n` and `\r` become when text is loaded or inserted, and nothing
    /// else: U+000B, U+000C, U+0085, U+2028 and U+2029 are ordinary characters
    /// inside a line, here and in every other method of the document.
    pub fn len_lines(&self) -> usize {
        self.rope.len_lines()
    }

    /// The text as it is stored; a clone of it shares the storage.
    pub(crate) fn rope(&self) -> &Rope {
        &self.rope
    }

    /// Line content without its `\n`; an empty string past the last line.
    pub fn line(&self, line: usize) -> String {
        if line >= self.len_lines() {
            return String::new();
        }
        let mut text = String::from(self.rope.line(line));
        if text.ends_with('\n') {
            text.pop();
        }
        text
    }

    /// The lines of `range`, each as `line` gives it, read in one pass over
    /// the rope.
    pub(crate) fn lines_in(&self, range: Range<usize>) -> impl Iterator<Item = String> + '_ {
        let total = self.rope.len_lines();
        let mut rest: Option<ropey::iter::Lines<'_>> = None;
        range.map(move |line| {
            if line >= total {
                return String::new();
            }
            // Made at the first line that exists: `lines_at` panics past the end.
            let Some(slice) = rest.get_or_insert_with(|| self.rope.lines_at(line)).next() else {
                return self.line(line);
            };
            let mut text = String::from(slice);
            if text.ends_with('\n') {
                text.pop();
            }
            text
        })
    }

    fn line_len(&self, line: usize) -> usize {
        let slice = self.rope.line(line);
        let len = slice.len_chars();
        if len > 0 && slice.char(len - 1) == '\n' {
            len - 1
        } else {
            len
        }
    }

    /// The line with the most display columns (the first of equals), for sizing
    /// a view's horizontal range. Found by one pass over the text the first
    /// time; after that an edit looks only at the lines it changed, and the
    /// text is read again only when the widest line itself got narrower.
    pub(crate) fn widest_line(&self) -> usize {
        let tab = self.indentation.tab_width.max(1);
        if let Some(known) = self.widest.get().filter(|known| known.tab == tab) {
            return known.line;
        }
        let (mut widest, mut most) = (0, 0);
        let (mut line, mut columns) = (0, 0);
        for ch in self.rope.chars() {
            match ch {
                '\n' => {
                    if columns > most {
                        (widest, most) = (line, columns);
                    }
                    line += 1;
                    columns = 0;
                }
                '\t' => columns += tab - columns % tab,
                _ => columns += 1,
            }
        }
        if columns > most {
            (widest, most) = (line, columns);
        }
        // A width counted for another tab width stays until the next edit
        // drops it; the answer is right either way.
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a width that is already cached stays; the answer is right either way"
        )]
        let _ = self.widest.set(Widest {
            line: widest,
            columns: most,
            tab,
        });
        widest
    }

    /// The display columns of one line, counted as `widest_line` counts them.
    fn line_columns(&self, line: usize, tab: usize) -> usize {
        self.rope
            .line(line)
            .chars()
            .fold(0, |columns, ch| match ch {
                '\n' => columns,
                '\t' => columns + tab - columns % tab,
                _ => columns + 1,
            })
    }

    /// Every change to the text: `remove` characters at `at` go and `insert`
    /// takes their place. What is known of the widest line is kept true by
    /// looking at the lines the change left behind.
    fn splice(&mut self, at: usize, remove: usize, insert: &str) {
        let first = self.rope.char_to_line(at);
        let last_old = self.rope.char_to_line(at + remove);
        self.rope.remove(at..at + remove);
        self.rope.insert(at, insert);
        let Some(known) = self.widest.take() else {
            return;
        };
        let tab = self.indentation.tab_width.max(1);
        if known.tab != tab {
            return;
        }
        let last_new = self.rope.char_to_line(at + insert.chars().count());
        // The widest of the lines the change left, the first of equals.
        let (mut line, mut columns) = (first, 0);
        for changed in first..=last_new {
            let width = self.line_columns(changed, tab);
            if width > columns {
                (line, columns) = (changed, width);
            }
        }
        let updated = if (first..=last_old).contains(&known.line) {
            // The widest line was in the change. No line before it was as
            // wide, so what replaced it is the widest if it is no narrower;
            // if it is narrower, some other line may be, and only a pass
            // over the text can say which.
            (columns >= known.columns).then_some(Widest { line, columns, tab })
        } else {
            let shifted = if known.line > last_old {
                known.line + last_new - last_old
            } else {
                known.line
            };
            if columns > known.columns || (columns == known.columns && line < shifted) {
                Some(Widest { line, columns, tab })
            } else {
                Some(Widest {
                    line: shifted,
                    ..known
                })
            }
        };
        if let Some(updated) = updated {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "`take` emptied the cell, so the set cannot fail"
            )]
            let _ = self.widest.set(updated);
        }
    }

    /// Forgets the widest line before a step of many edits, such as Replace
    /// all: `splice` counts the changed lines again for each one, which for
    /// many on one long line costs far more than the one pass over the text
    /// that the next `widest_line` makes instead.
    fn forget_widest_for(&mut self, edits: usize) {
        if edits > 16 {
            self.widest.take();
        }
    }

    /// Bumped by every content change, undo and redo included.
    pub fn revision(&self) -> u64 {
        self.revision
    }
    /// Whether the content differs from what [`mark_saved`](Self::mark_saved)
    /// recorded, or from what the document was made with if it was never called.
    /// Undoing back to the saved text makes it false again, and redoing the
    /// edits true again. [`set_text`](Self::set_text) counts as a change, and
    /// the saved text is gone for good once it was undone past and a new edit
    /// made, and when the history dropped the steps that lead back to it.
    pub fn is_modified(&self) -> bool {
        self.saved != Some(self.history_point())
    }
    /// Records the current content as the saved one, so that
    /// [`is_modified`](Self::is_modified) is false until the next change. It
    /// also ends the typing step the text is at: what is typed after the save
    /// is a step of its own, so that undoing it returns to the saved text.
    pub fn mark_saved(&mut self) {
        self.break_typing();
        self.saved = Some(self.history_point());
    }

    /// Where the text is in the history: the steps that led to it, those
    /// dropped from the front of the history included. The text at a point is
    /// the same until an edit is made after undoing past it.
    fn history_point(&self) -> usize {
        self.dropped + self.undo.len()
    }

    /// The first line touched since `revision`, for incremental consumers such
    /// as highlighters. `None` when nothing changed; line zero when the change
    /// log no longer reaches back that far.
    pub fn changed_since(&self, revision: u64) -> Option<usize> {
        if revision >= self.revision {
            return None;
        }
        let oldest = self.changes.front().map_or(self.revision, |entry| entry.0);
        if revision + 1 < oldest {
            return Some(0);
        }
        self.changes
            .iter()
            .filter(|(at, _)| *at > revision)
            .map(|(_, line)| *line)
            .min()
    }

    /// `(line, byte column)` of a char offset.
    pub fn position(&self, offset: usize) -> (usize, usize) {
        let offset = offset.min(self.len_chars());
        let line = self.rope.char_to_line(offset);
        let start = self.rope.line_to_char(line);
        let bytes = self.rope.char_to_byte(offset) - self.rope.char_to_byte(start);
        (line, bytes)
    }

    /// Char offset of a `(line, byte column)`, clamped into the line and onto
    /// a char boundary.
    pub fn offset(&self, line: usize, byte: usize) -> usize {
        let line = line.min(self.len_lines().saturating_sub(1));
        let start = self.rope.line_to_char(line);
        let text = self.line(line);
        let mut byte = byte.min(text.len());
        while !text.is_char_boundary(byte) {
            byte -= 1;
        }
        start + text[..byte].chars().count()
    }

    /// Every selection, in ascending order and never overlapping. There is always
    /// at least one.
    pub fn selections(&self) -> &[Selection] {
        &self.selections
    }
    /// The primary selection: the one the view scrolls to keep in sight.
    /// [`add_selection`](Self::add_selection) makes the selection it adds the
    /// primary one.
    pub fn primary(&self) -> Selection {
        self.selections[self.primary]
    }

    /// Replaces all selections with one from `anchor` to `cursor`, in char offsets
    /// clamped to the end of the text.
    pub fn set_selection(&mut self, anchor: usize, cursor: usize) {
        let len = self.len_chars();
        self.selections = vec![Selection {
            anchor: anchor.min(len),
            cursor: cursor.min(len),
        }];
        self.primary = 0;
        self.goals = vec![None];
    }

    /// Adds a selection and makes it primary; overlapping selections merge.
    pub fn add_selection(&mut self, anchor: usize, cursor: usize) {
        let len = self.len_chars();
        let added = Selection {
            anchor: anchor.min(len),
            cursor: cursor.min(len),
        };
        self.selections.push(added);
        self.merge_selections(Some(added));
    }

    /// Keeps only the primary selection.
    pub fn collapse_selections(&mut self) {
        let primary = self.primary();
        self.selections = vec![primary];
        self.primary = 0;
        self.goals = vec![None];
    }

    /// Replaces all selections with one over the whole text.
    pub fn select_all(&mut self) {
        self.set_selection(0, self.len_chars());
    }

    /// Selected text; several selections join with newlines.
    pub fn selected_text(&self) -> String {
        self.selections
            .iter()
            .filter(|selection| !selection.is_caret())
            .map(|selection| String::from(self.rope.slice(selection.range())))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// What copy puts on the clipboard: the selection, or, when nothing is
    /// selected, the whole line of every caret, each line once. Every such
    /// line ends in a line break, the last line of a text that does not end
    /// in one included, so that pasting it makes whole lines.
    pub fn copy_text(&self) -> String {
        if self
            .selections
            .iter()
            .any(|selection| !selection.is_caret())
        {
            return self.selected_text();
        }
        self.caret_lines()
            .into_iter()
            .map(|line| format!("{}\n", self.line(line)))
            .collect()
    }

    /// The line of each selection's cursor, ascending, each once.
    fn caret_lines(&self) -> Vec<usize> {
        let mut lines: Vec<usize> = self
            .selections
            .iter()
            .map(|selection| self.position(selection.cursor).0)
            .collect();
        lines.dedup();
        lines
    }

    /// Returns what `copy_text` returns and removes the selections, or, when
    /// nothing is selected, the line of every caret.
    pub fn cut(&mut self) -> String {
        let text = self.copy_text();
        if self.selections.iter().all(|selection| selection.is_caret()) {
            let edits = self
                .caret_lines()
                .into_iter()
                .map(|line| (self.line_range(line), String::new()))
                .collect();
            self.edit(edits, false);
        } else {
            self.insert("");
        }
        text
    }

    fn merge_selections(&mut self, primary: Option<Selection>) {
        let primary = primary.unwrap_or_else(|| self.primary());
        let mut order: Vec<Selection> = core::mem::take(&mut self.selections);
        order.sort_by_key(|selection| (selection.range().start, selection.range().end));
        let mut merged: Vec<Selection> = Vec::new();
        // Which of the merged ones holds the primary: its end alone does not
        // say, as the selection before may end there too.
        let mut kept = 0;
        for selection in order {
            match merged.last_mut() {
                Some(last)
                    if selection.range().start < last.range().end
                        || (selection.range().start == last.range().start) =>
                {
                    let (start, end) = (
                        last.range().start,
                        last.range().end.max(selection.range().end),
                    );
                    let forward = selection.cursor >= selection.anchor;
                    *last = if forward {
                        Selection {
                            anchor: start,
                            cursor: end,
                        }
                    } else {
                        Selection {
                            anchor: end,
                            cursor: start,
                        }
                    };
                }
                _ => merged.push(selection),
            }
            if selection == primary {
                kept = merged.len() - 1;
            }
        }
        self.primary = kept;
        self.goals = vec![None; merged.len()];
        self.selections = merged;
    }

    /// Applies ascending, non-overlapping replacements as one undo step and
    /// leaves a caret after each inserted text.
    fn edit(&mut self, edits: Vec<(Range<usize>, String)>, typing: bool) -> bool {
        self.edit_leaving(edits, typing, &[])
    }

    /// `edit`, with the caret of each edit that many chars before the end of
    /// its text.
    fn edit_leaving(
        &mut self,
        edits: Vec<(Range<usize>, String)>,
        typing: bool,
        back: &[usize],
    ) -> bool {
        if edits
            .iter()
            .all(|(range, text)| range.is_empty() && text.is_empty())
        {
            return false;
        }
        let before = self.selections.clone();
        let primary = self.primary;
        let point = self.history_point();
        let mut recorded = Vec::with_capacity(edits.len());
        let first_line = self.rope.char_to_line(edits[0].0.start);
        self.forget_widest_for(edits.len());
        for (range, text) in edits.iter().rev() {
            let removed = String::from(self.rope.slice(range.clone()));
            self.splice(range.start, range.len(), text);
            recorded.push(Edit {
                at: range.start,
                removed,
                inserted: text.clone(),
            });
        }
        recorded.reverse();
        let mut delta = 0isize;
        let mut after = Vec::with_capacity(recorded.len());
        for (index, edit) in recorded.iter().enumerate() {
            let inserted = edit.inserted.chars().count() as isize;
            let at = (edit.at as isize + delta + inserted) as usize;
            let at = at - back.get(index).copied().unwrap_or(0);
            after.push(Selection::caret(at));
            delta += inserted - edit.removed.chars().count() as isize;
        }
        self.past_graphemes(&mut after);
        // Whole-line operations can leave fewer carets than there were selections.
        self.selections = after;
        self.primary = self.primary.min(self.selections.len() - 1);
        self.merge_selections(None);
        let merge = typing
            && self.undo.back().is_some_and(|last| {
                last.typing && last.after == before && last.edits.len() == recorded.len()
            })
            && recorded
                .iter()
                .all(|edit| edit.removed.is_empty() && !edit.inserted.contains('\n'))
            && self
                .undo
                .back()
                .is_some_and(|last| continues(last, &recorded));
        // The redo steps this edit drops lead to the saved text, if it is past
        // this point.
        if self.saved.is_some_and(|saved| saved > point) {
            self.saved = None;
        }
        if merge {
            let last = self.undo.back_mut().unwrap();
            for (old, new) in last.edits.iter_mut().zip(&recorded) {
                old.inserted.push_str(&new.inserted);
            }
            self.record_after();
        } else {
            self.undo.push_back(Transaction {
                edits: recorded,
                before,
                after: self.selections.clone(),
                primary,
                after_primary: self.primary,
                typing,
            });
            let mut bytes: usize = self.undo.iter().map(Transaction::bytes).sum();
            while self.undo.len() > HISTORY || (self.undo.len() > 1 && bytes > HISTORY_BYTES) {
                bytes -= self.undo.pop_front().map_or(0, |step| step.bytes());
                self.dropped += 1;
            }
        }
        self.redo.clear();
        self.touch(first_line);
        true
    }

    /// Keeps the selections an edit moved, for redo to bring back.
    fn record_after(&mut self) {
        if let Some(last) = self.undo.back_mut() {
            last.after.clone_from(&self.selections);
            last.after_primary = self.primary;
        }
    }

    /// Takes each end of `selections` that is inside a grapheme to its end:
    /// an edit can join what it leaves on the two sides of a caret. A line is
    /// read once however many ends are on it.
    fn past_graphemes(&self, selections: &mut [Selection]) {
        // Two ASCII chars never join here: the text holds no `\r`.
        let ascii = |at: usize| self.rope.get_char(at).is_none_or(|ch| ch.is_ascii());
        let mut known = (usize::MAX, Vec::new());
        for selection in selections {
            for offset in [&mut selection.anchor, &mut selection.cursor] {
                if *offset == 0 || (ascii(*offset - 1) && ascii(*offset)) {
                    continue;
                }
                let line = self.rope.char_to_line(*offset);
                if known.0 != line {
                    let mut end = self.rope.line_to_char(line);
                    let text = self.line(line);
                    let ends = text.graphemes(true).map(|grapheme| {
                        end += grapheme.chars().count();
                        end
                    });
                    known = (line, ends.collect::<Vec<_>>());
                }
                // None at a line start, which is a boundary already.
                let at = known.1.partition_point(|end| *end < *offset);
                if *offset > self.rope.line_to_char(line) {
                    *offset = known.1.get(at).copied().unwrap_or(*offset);
                }
            }
        }
    }

    fn touch(&mut self, line: usize) {
        self.revision += 1;
        self.changes.push_back((self.revision, line));
        if self.changes.len() > CHANGE_LOG {
            self.changes.pop_front();
        }
    }

    /// Replaces every selection with `text`.
    pub fn insert(&mut self, text: &str) -> bool {
        let text = normalize(text);
        let edits = self
            .selections
            .iter()
            .map(|selection| (selection.range(), text.clone()))
            .collect();
        let typing = text.chars().count() == 1 && self.selections.iter().all(|s| s.is_caret());
        self.edit(edits, typing)
    }

    /// `insert` as a step of its own: a paste of one char is not typing.
    pub(crate) fn paste(&mut self, text: &str) {
        self.break_typing();
        self.insert(text);
        self.break_typing();
    }

    /// Typing with bracket and quote pairing: an opener also inserts its closer
    /// (or wraps the selection), and typing a closer that is already there
    /// steps over it. Other text is a plain `insert`.
    pub fn insert_paired(&mut self, text: &str) -> bool {
        const PAIRS: [(char, char); 5] =
            [('(', ')'), ('[', ']'), ('{', '}'), ('"', '"'), ('`', '`')];
        let mut chars = text.chars();
        let (Some(typed), None) = (chars.next(), chars.next()) else {
            return self.insert(text);
        };
        let next_is = |document: &Self, selection: &Selection, ch: char| {
            selection.is_caret()
                && selection.cursor < document.len_chars()
                && document.rope.char(selection.cursor) == ch
        };
        let closer = PAIRS.iter().any(|(_, close)| *close == typed);
        if closer
            && self
                .selections
                .iter()
                .all(|selection| next_is(self, selection, typed))
        {
            self.move_cursors(Motion::Right, false);
            return true;
        }
        let Some((_, close)) = PAIRS.iter().find(|(open, _)| *open == typed) else {
            return self.insert(text);
        };
        // A quote right after a word is an apostrophe or a closing quote.
        let after_word = |selection: &Selection| {
            let start = selection.range().start;
            start > 0 && self.class(start - 1) == 2
        };
        if typed == *close && self.selections.iter().any(after_word) {
            return self.insert(text);
        }
        let edits: Vec<(Range<usize>, String)> = self
            .selections
            .iter()
            .map(|selection| {
                let inner = String::from(self.rope.slice(selection.range()));
                (selection.range(), format!("{typed}{inner}{close}"))
            })
            .collect();
        // Each caret goes back over the closer, inside the pair.
        let back = vec![1; edits.len()];
        self.edit_leaving(edits, false, &back)
    }

    /// Backspace that removes an empty pair (`(|)`) as a whole.
    pub fn backspace_paired(&mut self) -> bool {
        let inside_pair = |selection: &Selection| {
            let at = selection.cursor;
            selection.is_caret()
                && at > 0
                && at < self.len_chars()
                && matches!(
                    (self.rope.char(at - 1), self.rope.char(at)),
                    ('(', ')') | ('[', ']') | ('{', '}') | ('"', '"') | ('`', '`')
                )
        };
        if !self.selections.iter().all(inside_pair) {
            return self.backspace(false);
        }
        let mut edits = Vec::new();
        for selection in &self.selections {
            delete_merged(&mut edits, selection.cursor - 1..selection.cursor + 1);
        }
        self.edit(edits, false)
    }

    /// Replaces one range, for find and replace. Selections collapse after it.
    pub fn replace_range(&mut self, range: Range<usize>, text: &str) -> bool {
        self.replace_ranges(vec![(range, text.to_owned())])
    }

    /// Replaces ranges of chars, which may come in any order, as one undo step.
    /// A range that is reversed, reaches past the end of the text, or starts
    /// before the end of the one before it in ascending order is skipped; the
    /// rest still apply, and none of it panics. Returns whether the text
    /// changed. The ranges are not cursors: the selections collapse to one
    /// caret after the last replacement.
    pub fn replace_ranges(&mut self, mut edits: Vec<(Range<usize>, String)>) -> bool {
        let len = self.len_chars();
        edits.retain(|(range, _)| range.start <= range.end && range.end <= len);
        edits.sort_by_key(|(range, _)| range.start);
        let mut end = 0;
        edits.retain(|(range, _)| {
            let keep = range.start >= end;
            if keep {
                end = range.end;
            }
            keep
        });
        if edits.is_empty() {
            return false;
        }
        for (_, text) in &mut edits {
            *text = normalize(text);
        }
        let changed = self.edit(edits, false);
        if let (true, Some(&caret)) = (changed, self.selections.last()) {
            self.set_selection(caret.anchor, caret.cursor);
            self.record_after();
        }
        changed
    }

    /// Deletes the selection of each cursor, or, for a caret, the text back to
    /// where [`Motion::Left`] would move it: one grapheme, or with `word` true
    /// back to where [`Motion::WordLeft`] would move it, which takes any
    /// whitespace between the caret and the word along. A caret at the start of a
    /// line deletes the line break. Returns whether the text changed.
    pub fn backspace(&mut self, word: bool) -> bool {
        let edits = self.deletions(if word { Motion::WordLeft } else { Motion::Left });
        self.edit(edits, false)
    }

    /// Deletes the selection of each cursor, or, for a caret, the text forward to
    /// where [`Motion::Right`] would move it: one grapheme, or with `word` true
    /// forward to where [`Motion::WordRight`] would move it, which takes the
    /// whitespace after the word along. A caret at the end of a line deletes the
    /// line break. Returns whether the text changed.
    pub fn delete(&mut self, word: bool) -> bool {
        let edits = self.deletions(if word {
            Motion::WordRight
        } else {
            Motion::Right
        });
        self.edit(edits, false)
    }

    fn deletions(&self, motion: Motion) -> Vec<(Range<usize>, String)> {
        let mut edits: Vec<(Range<usize>, String)> = Vec::new();
        for selection in &self.selections {
            let range = if selection.is_caret() {
                let target = self.moved(selection.cursor, motion, &mut None);
                target.min(selection.cursor)..target.max(selection.cursor)
            } else {
                selection.range()
            };
            delete_merged(&mut edits, range);
        }
        edits
    }

    /// Breaks the line, keeping its indentation and adding one unit after an
    /// opening bracket.
    pub fn newline(&mut self) -> bool {
        let mut splits = Vec::new();
        let edits = self
            .selections
            .iter()
            .map(|selection| {
                let range = selection.range();
                let (line, byte) = self.position(range.start);
                let text = self.line(line);
                let head = &text[..byte];
                let mut indent: String = head
                    .chars()
                    .take_while(|ch| *ch == ' ' || *ch == '\t')
                    .collect();
                let opened = head.trim_end().ends_with(['{', '[', '(']);
                let base = indent.clone();
                if opened {
                    indent.push_str(&self.indentation.unit);
                }
                // `{|}` becomes three lines with the caret on the middle one.
                let closes = opened
                    && text[byte.min(text.len())..].starts_with(['}', ']', ')'])
                    && selection.is_caret();
                if closes {
                    splits.push(base.chars().count() + 1);
                    (range, format!("\n{indent}\n{base}"))
                } else {
                    splits.push(0);
                    (range, format!("\n{indent}"))
                }
            })
            .collect();
        self.edit_leaving(edits, false, &splits)
    }

    fn touched_lines(&self) -> Vec<usize> {
        let mut lines = Vec::new();
        for selection in &self.selections {
            let range = selection.range();
            let first = self.position(range.start).0;
            let (mut last, byte) = self.position(range.end);
            // A selection ending at column zero does not include that line.
            if byte == 0 && last > first {
                last -= 1;
            }
            for line in first..=last {
                if lines.last() != Some(&line) {
                    lines.push(line);
                }
            }
        }
        lines
    }

    fn shift_lines(&mut self, change: impl Fn(&str) -> (usize, String)) -> bool {
        // (chars removed at the line start, text inserted there)
        let before = self.selections.clone();
        let primary = self.primary;
        let edits: Vec<(Range<usize>, String)> = self
            .touched_lines()
            .into_iter()
            .filter_map(|line| {
                let start = self.rope.line_to_char(line);
                let (removed, inserted) = change(&self.line(line));
                (removed > 0 || !inserted.is_empty()).then(|| (start..start + removed, inserted))
            })
            .collect();
        if edits.is_empty() {
            return false;
        }
        let shifts: Vec<(usize, isize)> = edits
            .iter()
            .map(|(range, text)| {
                (
                    range.start,
                    text.chars().count() as isize - range.len() as isize,
                )
            })
            .collect();
        let changed = self.edit(edits, false);
        // Keep the user's selections instead of carets after each line edit.
        let map = |offset: usize| {
            let mut delta = 0isize;
            for (at, shift) in &shifts {
                // An offset at the line start stays in front of new indentation.
                if *at < offset {
                    delta += (*shift).max(*at as isize - offset as isize);
                }
            }
            (offset as isize + delta).max(0) as usize
        };
        let mut selections: Vec<Selection> = before
            .iter()
            .map(|selection| Selection {
                anchor: map(selection.anchor),
                cursor: map(selection.cursor),
            })
            .collect();
        self.past_graphemes(&mut selections);
        self.selections = selections;
        // Fewer lines than selections would have moved it to another one.
        self.primary = primary;
        self.merge_selections(None);
        self.record_after();
        changed
    }

    /// Tab: if a selection spans lines, adds one [`Indentation::unit`] to each
    /// non-empty line the selections cover; otherwise replaces each selection
    /// with spaces up to the next multiple of the unit's width, or with a tab
    /// character for a unit of `"\t"`.
    pub fn indent(&mut self) -> bool {
        let multi_line = self.selections.iter().any(|selection| {
            self.position(selection.range().start).0 != self.position(selection.range().end).0
        });
        if multi_line {
            let unit = self.indentation.unit.clone();
            return self.shift_lines(|line| {
                if line.is_empty() {
                    (0, String::new())
                } else {
                    (0, unit.clone())
                }
            });
        }
        // The line, the byte and the column where the last insertion ended: a
        // further caret on that line is moved along by it.
        let mut last = (usize::MAX, 0, 0);
        let edits = self
            .selections
            .iter()
            .map(|selection| {
                let range = selection.range();
                let text = if self.indentation.unit == "\t" {
                    "\t".to_owned()
                } else {
                    let (line, byte) = self.position(range.start);
                    let head = self.line(line);
                    let (from, start) = if last.0 == line {
                        (last.1, last.2)
                    } else {
                        (0, 0)
                    };
                    let column = self.columns_after(start, &head[from..byte]);
                    let width = self.indentation.unit.chars().count().max(1);
                    let pad = width - column % width;
                    last = (line, self.position(range.end).1, column + pad);
                    " ".repeat(pad)
                };
                (range, text)
            })
            .collect();
        self.edit(edits, false)
    }

    /// Shift+Tab: removes a leading tab character, or else up to as many leading
    /// spaces as [`Indentation::unit`] has chars, from each line the selections
    /// cover.
    pub fn outdent(&mut self) -> bool {
        let width = self.indentation.unit.chars().count().max(1);
        self.shift_lines(|line| {
            let removed = if line.starts_with('\t') {
                1
            } else {
                line.chars().take(width).take_while(|ch| *ch == ' ').count()
            };
            (removed, String::new())
        })
    }

    fn display_column(&self, head: &str) -> usize {
        self.columns_after(0, head)
    }

    /// The column reached from `start` by writing `text`.
    fn columns_after(&self, start: usize, text: &str) -> usize {
        let tab = self.indentation.tab_width.max(1);
        text.graphemes(true).fold(start, |column, grapheme| {
            if grapheme == "\t" {
                column + tab - column % tab
            } else {
                column + 1
            }
        })
    }

    fn column_offset(&self, line: usize, goal: usize) -> usize {
        let text = self.line(line);
        let tab = self.indentation.tab_width.max(1);
        let (mut column, mut chars) = (0, 0);
        for grapheme in text.graphemes(true) {
            let next = if grapheme == "\t" {
                column + tab - column % tab
            } else {
                column + 1
            };
            if next > goal {
                break;
            }
            column = next;
            chars += grapheme.chars().count();
        }
        self.rope.line_to_char(line) + chars
    }

    /// Where `motion` takes a caret at `from`. `goal` carries the sticky column
    /// across consecutive vertical moves.
    fn moved(&self, from: usize, motion: Motion, goal: &mut Option<usize>) -> usize {
        let len = self.len_chars();
        let (line, byte) = self.position(from);
        let vertical = |lines: isize, goal: &mut Option<usize>| {
            let column = *goal.get_or_insert_with(|| self.display_column(&self.line(line)[..byte]));
            let last = self.len_lines() as isize - 1;
            let target = (line as isize).saturating_add(lines);
            if target < 0 {
                return 0;
            }
            if target > last {
                return len;
            }
            self.column_offset(target as usize, column)
        };
        if !matches!(motion, Motion::Up | Motion::Down | Motion::Lines(_)) {
            *goal = None;
        }
        match motion {
            Motion::Left => {
                if byte == 0 {
                    return from.saturating_sub(1);
                }
                let text = self.line(line);
                let previous = text[..byte]
                    .grapheme_indices(true)
                    .next_back()
                    .map_or(0, |(index, _)| index);
                from - text[previous..byte].chars().count()
            }
            Motion::Right => {
                let text = self.line(line);
                match text[byte..].graphemes(true).next() {
                    Some(grapheme) => from + grapheme.chars().count(),
                    None => (from + 1).min(len),
                }
            }
            Motion::WordLeft => {
                let mut at = from;
                while at > 0 && self.class(at - 1) == 0 {
                    at -= 1;
                }
                if at > 0 {
                    let class = self.class(at - 1);
                    while at > 0 && self.class(at - 1) == class {
                        at -= 1;
                    }
                }
                at
            }
            Motion::WordRight => {
                let mut at = from;
                if at < len {
                    let class = self.class(at);
                    while at < len && class != 0 && self.class(at) == class {
                        at += 1;
                    }
                }
                while at < len && self.class(at) == 0 {
                    at += 1;
                }
                at
            }
            Motion::LineStart => {
                let text = self.line(line);
                // A blank under a combining mark is no indentation.
                let blank = text
                    .graphemes(true)
                    .take_while(|grapheme| matches!(*grapheme, " " | "\t"))
                    .count();
                let start = self.rope.line_to_char(line);
                if from == start + blank {
                    start
                } else {
                    start + blank
                }
            }
            Motion::LineEnd => self.rope.line_to_char(line) + self.line_len(line),
            Motion::Up => vertical(-1, goal),
            Motion::Down => vertical(1, goal),
            Motion::Lines(lines) => vertical(lines, goal),
            Motion::DocumentStart => 0,
            Motion::DocumentEnd => len,
        }
    }

    /// Moves every cursor. Without `select`, a range collapses to its edge in
    /// the direction of a horizontal move, as editors do.
    pub fn move_cursors(&mut self, motion: Motion, select: bool) {
        let mut goals = core::mem::take(&mut self.goals);
        goals.resize(self.selections.len(), None);
        let moved: Vec<Selection> = self
            .selections
            .iter()
            .zip(goals.iter_mut())
            .map(|(selection, goal)| {
                if !select && !selection.is_caret() {
                    match motion {
                        Motion::Left => {
                            *goal = None;
                            return Selection::caret(selection.range().start);
                        }
                        Motion::Right => {
                            *goal = None;
                            return Selection::caret(selection.range().end);
                        }
                        _ => {}
                    }
                }
                let cursor = self.moved(selection.cursor, motion, goal);
                Selection {
                    anchor: if select { selection.anchor } else { cursor },
                    cursor,
                }
            })
            .collect();
        self.selections = moved;
        let primary = self.primary();
        let kept = goals;
        self.merge_selections(Some(primary));
        if self.goals.len() == kept.len() {
            self.goals = kept;
        }
        self.break_typing();
    }

    fn class(&self, at: usize) -> u8 {
        class_at(at, |at| self.rope.char(at))
    }

    /// The word (or the run of punctuation or blanks) around `offset`.
    pub fn word_at(&self, offset: usize) -> Range<usize> {
        let len = self.len_chars();
        let offset = offset.min(len);
        let (line, _) = self.position(offset);
        let (start, end) = (
            self.rope.line_to_char(line),
            self.rope.line_to_char(line) + self.line_len(line),
        );
        if start == end {
            return offset..offset;
        }
        let at = offset.min(end - 1);
        let class = self.class(at);
        let (mut from, mut to) = (at, at + 1);
        while from > start && self.class(from - 1) == class {
            from -= 1;
        }
        while to < end && self.class(to) == class {
            to += 1;
        }
        from..to
    }

    /// Every match of a regular expression, ascending, as char ranges, or why
    /// the pattern could not be used. A match may cross lines, and `^` and `$`
    /// match at the edges of lines.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::Pattern`], with the reason as text, when the pattern
    /// is not a valid regular expression, or when the `regex` feature is off.
    pub fn find_all_regex(
        &self,
        pattern: &str,
        case_sensitive: bool,
    ) -> Result<Vec<Range<usize>>, CoreError> {
        if pattern.is_empty() {
            return Ok(Vec::new());
        }
        #[cfg(not(feature = "regex"))]
        {
            let _ = case_sensitive;
            Err(CoreError::Pattern(
                "regular expressions need the `regex` feature".to_owned(),
            ))
        }
        #[cfg(feature = "regex")]
        {
            let expression = regex::RegexBuilder::new(pattern)
                .case_insensitive(!case_sensitive)
                .multi_line(true)
                .size_limit(1 << 20)
                .build()
                .map_err(|error| {
                    // The first line of the crate's error names the fault.
                    CoreError::Pattern(
                        error
                            .to_string()
                            .lines()
                            .find(|line| !line.trim().is_empty())
                            .unwrap_or("invalid pattern")
                            .trim()
                            .to_owned(),
                    )
                })?;
            let text = String::from(&self.rope);
            let mut matches = Vec::new();
            for found in expression.find_iter(&text) {
                // An empty match would never move on, and highlights nothing.
                if !found.is_empty() {
                    matches.push(
                        self.rope.byte_to_char(found.start())..self.rope.byte_to_char(found.end()),
                    );
                }
            }
            Ok(matches)
        }
    }

    /// All occurrences of `query`, ascending and non-overlapping, as char
    /// ranges. A query with line breaks matches across lines.
    // Compares lowercased chars of the whole text; move to a streaming
    // searcher if documents reach tens of megabytes.
    pub fn find_all(
        &self,
        query: &str,
        case_sensitive: bool,
        whole_word: bool,
    ) -> Vec<Range<usize>> {
        let fold = |ch: char| {
            if case_sensitive {
                ch
            } else {
                // The final form of sigma is a lowercase letter of its own,
                // which the same capital stands for.
                match ch.to_lowercase().next().unwrap_or(ch) {
                    'ς' => 'σ',
                    lower => lower,
                }
            }
        };
        let needle: Vec<char> = query.chars().map(fold).collect();
        if needle.is_empty() {
            return Vec::new();
        }
        let mut matches = Vec::new();
        let chars: Vec<char> = self.rope.chars().map(fold).collect();
        let mut at = 0;
        while at + needle.len() <= chars.len() {
            let word = |index: Option<usize>| {
                index
                    .filter(|index| *index < chars.len())
                    .is_some_and(|index| class_at(index, |at| chars[at]) == 2)
            };
            if chars[at..at + needle.len()] == needle[..]
                && !(whole_word && (word(at.checked_sub(1)) || word(Some(at + needle.len()))))
            {
                matches.push(at..at + needle.len());
                at += needle.len();
            } else {
                at += 1;
            }
        }
        matches
    }

    /// Ctrl+D: a caret selects its word; a selection adds the next occurrence
    /// of its text (wrapping around) as another selection.
    pub fn select_next_occurrence(&mut self) -> bool {
        let primary = self.primary();
        if primary.is_caret() {
            let word = self.word_at(primary.cursor);
            if word.is_empty() {
                return false;
            }
            let others: Vec<Selection> = self
                .selections
                .iter()
                .copied()
                .filter(|selection| *selection != primary)
                .collect();
            self.selections = others;
            self.add_selection(word.start, word.end);
            return true;
        }
        let text = String::from(self.rope.slice(primary.range()));
        let taken: Vec<Range<usize>> = self.selections.iter().map(|s| s.range()).collect();
        let last = taken.iter().map(|range| range.end).max().unwrap_or(0);
        let matches = self.find_all(&text, true, false);
        // An occurrence that overlaps a selection would merge into a longer one.
        let free = |range: &&Range<usize>| {
            taken
                .iter()
                .all(|held| range.end <= held.start || range.start >= held.end)
        };
        let next = matches
            .iter()
            .filter(free)
            .find(|range| range.start >= last)
            .or_else(|| matches.iter().find(free))
            .cloned();
        match next {
            Some(range) => {
                self.add_selection(range.start, range.end);
                true
            }
            None => false,
        }
    }

    /// Adds a caret one line above the first or below the last selection, in
    /// the same display column.
    pub fn add_cursor_vertically(&mut self, down: bool) -> bool {
        let edge = if down {
            self.selections[self.selections.len() - 1]
        } else {
            self.selections[0]
        };
        let (line, byte) = self.position(edge.cursor);
        let target = if down { line + 1 } else { line.wrapping_sub(1) };
        if target >= self.len_lines() {
            return false;
        }
        let column = self.display_column(&self.line(line)[..byte]);
        let offset = self.column_offset(target, column);
        self.add_selection(offset, offset);
        true
    }

    /// The bracket at or just before `offset` and its partner, when both exist
    /// within a bounded scan. Brackets in strings and comments count too; see
    /// `matching_bracket_in` for a match that knows about them.
    pub fn matching_bracket(&self, offset: usize) -> Option<(usize, usize)> {
        self.matching_bracket_in(offset, &mut |_| Vec::new())
    }

    /// `matching_bracket`, told where strings and comments are: `quiet`
    /// returns their byte ranges in a line, ascending. A bracket in code
    /// pairs only with one in code. A bracket in a string or comment pairs
    /// only with one in the same string or comment, which may run over
    /// several lines.
    pub fn matching_bracket_in(
        &self,
        offset: usize,
        quiet: &mut dyn FnMut(usize) -> Vec<Range<usize>>,
    ) -> Option<(usize, usize)> {
        const SCAN: usize = 20_000;
        /// Lines asked for at once when scanning up, so that `quiet` is
        /// asked in ascending order, which is the cheap one for a parser.
        const BATCH: usize = 32;
        let len = self.len_chars();
        let bracket = |at: usize| {
            (at < len)
                .then(|| self.rope.char(at))
                .filter(|ch| "()[]{}".contains(*ch))
        };
        let at = if bracket(offset).is_some() {
            offset
        } else {
            offset.checked_sub(1).filter(|at| bracket(*at).is_some())?
        };
        let ch = bracket(at)?;
        let (partner, forward) = match ch {
            '(' => (')', true),
            '[' => (']', true),
            '{' => ('}', true),
            ')' => ('(', false),
            ']' => ('[', false),
            _ => ('{', false),
        };
        let mut known: HashMap<usize, Vec<Range<usize>>> = HashMap::new();
        let mut is_quiet = |index: usize| {
            let (line, byte) = self.position(index);
            if !known.contains_key(&line) {
                let from = if forward {
                    line
                } else {
                    line.saturating_sub(BATCH - 1)
                };
                for line in from..=line {
                    known.entry(line).or_insert_with(|| quiet(line));
                }
            }
            known[&line].iter().any(|range| range.contains(&byte))
        };
        let inside = is_quiet(at);
        let mut depth = 0usize;
        let mut index = at;
        for _ in 0..SCAN {
            let current = self.rope.char(index);
            if inside {
                // Leaving the string or comment ends the search. A line
                // ending belongs to no range, and to any that spans it.
                if !matches!(current, '\n' | '\r') && !is_quiet(index) {
                    return None;
                }
                if current == ch {
                    depth += 1;
                } else if current == partner {
                    depth -= 1;
                    if depth == 0 {
                        return Some((at, index));
                    }
                }
            } else if (current == ch || current == partner) && !is_quiet(index) {
                if current == ch {
                    depth += 1;
                } else {
                    depth -= 1;
                    if depth == 0 {
                        return Some((at, index));
                    }
                }
            }
            if forward {
                index += 1;
                if index >= len {
                    return None;
                }
            } else {
                index = index.checked_sub(1)?;
            }
        }
        None
    }

    /// The whole line including its line ending.
    pub fn line_range(&self, line: usize) -> Range<usize> {
        let line = line.min(self.len_lines().saturating_sub(1));
        self.rope.line_to_char(line)..self.rope.line_to_char((line + 1).min(self.len_lines()))
    }

    fn break_typing(&mut self) {
        if let Some(last) = self.undo.back_mut() {
            last.typing = false;
        }
    }

    /// Whether there is an edit to undo.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    /// Whether there is an undone edit to redo.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Reverts the latest edit step and restores the selections from before it.
    /// Single characters inserted one after another at carets, with the
    /// selections left as they were in between, are merged into one step, except
    /// that a line break always starts a new one. Returns false when there was
    /// nothing to undo.
    pub fn undo(&mut self) -> bool {
        let Some(transaction) = self.undo.pop_back() else {
            return false;
        };
        self.forget_widest_for(transaction.edits.len());
        // Earlier edits are restored first, so each `at` is valid again.
        for edit in &transaction.edits {
            let inserted = edit.inserted.chars().count();
            self.splice(edit.at, inserted, &edit.removed);
        }
        self.restore(&transaction.before, transaction.primary);
        // What is typed next is not part of the step before the undone one.
        self.break_typing();
        let line = self
            .rope
            .char_to_line(transaction.edits[0].at.min(self.len_chars()));
        self.redo.push(transaction);
        self.touch(line);
        true
    }

    /// Applies the edit step that was last undone again. Returns false when there
    /// was nothing to redo.
    pub fn redo(&mut self) -> bool {
        let Some(mut transaction) = self.redo.pop() else {
            return false;
        };
        self.forget_widest_for(transaction.edits.len());
        for edit in transaction.edits.iter().rev() {
            let removed = edit.removed.chars().count();
            self.splice(edit.at, removed, &edit.inserted);
        }
        self.restore(&transaction.after, transaction.after_primary);
        transaction.typing = false;
        let line = self
            .rope
            .char_to_line(transaction.edits[0].at.min(self.len_chars()));
        self.undo.push_back(transaction);
        self.touch(line);
        true
    }

    fn restore(&mut self, selections: &[Selection], primary: usize) {
        self.selections = selections.to_vec();
        self.primary = primary.min(self.selections.len().saturating_sub(1));
        self.goals = vec![None; self.selections.len()];
    }
}

/// Whether each of `edits` inserts right where the same one of `last` ended.
fn continues(last: &Transaction, edits: &[Edit]) -> bool {
    let mut delta = 0isize;
    last.edits.iter().zip(edits).all(|(old, new)| {
        let inserted = old.inserted.chars().count() as isize;
        let end = old.at as isize + delta + inserted;
        delta += inserted - old.removed.chars().count() as isize;
        new.at as isize == end
    })
}

/// Adds a deletion to ascending ones, joined with the last when they overlap.
fn delete_merged(edits: &mut Vec<(Range<usize>, String)>, range: Range<usize>) {
    match edits.last_mut() {
        Some((last, _)) if range.start < last.end => last.end = last.end.max(range.end),
        _ => edits.push((range, String::new())),
    }
}

fn normalize(text: &str) -> String {
    if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests;
