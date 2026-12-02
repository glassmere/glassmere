//! The app-owned text document behind code editors and text areas: a rope,
//! one or more selections and edit-based undo. Offsets are `char` indexes.
use crate::{Indentation, Motion, Selection};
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
    /// Plain typing merges with the typing right before it.
    typing: bool,
}

const HISTORY: usize = 1000;
const CHANGE_LOG: usize = 64;

/// Plain text for the code editors and text areas, owned by the application: a
/// rope with one or more selections and an undo history of up to 1000 steps.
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
    saved: u64,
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

fn word_class(ch: char) -> u8 {
    if ch.is_alphanumeric() || ch == '_' {
        2
    } else if ch.is_whitespace() {
        0
    } else {
        1
    }
}

impl TextDocument {
    /// An empty document with a caret at its start.
    pub fn new() -> Self {
        Self::default()
    }

    /// Line endings are normalized to `\n` inside the document; `text` writes
    /// `\r\n` back when the source used it.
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
            saved: 0,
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
            let _ = self.widest.set(updated);
        }
    }

    /// Bumped by every content change, undo and redo included.
    pub fn revision(&self) -> u64 {
        self.revision
    }
    /// Whether the content has changed since [`mark_saved`](Self::mark_saved), or
    /// since the document was made if it was never called. Undoing back to the
    /// saved text still counts as a change, and so does [`set_text`](Self::set_text).
    pub fn is_modified(&self) -> bool {
        self.revision != self.saved
    }
    /// Records the current content as the saved one, so that
    /// [`is_modified`](Self::is_modified) is false until the next change.
    pub fn mark_saved(&mut self) {
        self.saved = self.revision;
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

    /// What copy puts on the clipboard: the selection, or the caret's whole
    /// line when nothing is selected.
    pub fn copy_text(&self) -> String {
        if self
            .selections
            .iter()
            .any(|selection| !selection.is_caret())
        {
            return self.selected_text();
        }
        let (line, _) = self.position(self.primary().cursor);
        format!("{}\n", self.line(line))
    }

    /// Returns what `copy_text` returns and removes the selections, or, when
    /// nothing is selected, the line of every caret.
    pub fn cut(&mut self) -> String {
        let text = self.copy_text();
        if self.selections.iter().all(|selection| selection.is_caret()) {
            let lines: Vec<usize> = self
                .selections
                .iter()
                .map(|selection| self.position(selection.cursor).0)
                .collect();
            let mut edits: Vec<(Range<usize>, String)> = Vec::new();
            for line in lines {
                let start = self.rope.line_to_char(line);
                let end = self.rope.line_to_char((line + 1).min(self.len_lines()));
                if edits.last().is_none_or(|(range, _)| range.end <= start) {
                    edits.push((start..end.max(start), String::new()));
                }
            }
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
        }
        self.primary = merged
            .iter()
            .position(|selection| {
                selection.range().start <= primary.cursor && primary.cursor <= selection.range().end
            })
            .unwrap_or(0);
        self.goals = vec![None; merged.len()];
        self.selections = merged;
    }

    /// Applies ascending, non-overlapping replacements as one undo step and
    /// leaves a caret after each inserted text.
    fn edit(&mut self, edits: Vec<(Range<usize>, String)>, typing: bool) -> bool {
        if edits
            .iter()
            .all(|(range, text)| range.is_empty() && text.is_empty())
        {
            return false;
        }
        let before = self.selections.clone();
        let mut recorded = Vec::with_capacity(edits.len());
        let first_line = self.rope.char_to_line(edits[0].0.start);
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
        for edit in &recorded {
            let inserted = edit.inserted.chars().count() as isize;
            let at = (edit.at as isize + delta + inserted) as usize;
            after.push(Selection::caret(at));
            delta += inserted - edit.removed.chars().count() as isize;
        }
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
                .all(|edit| edit.removed.is_empty() && !edit.inserted.contains('\n'));
        if merge {
            let last = self.undo.back_mut().unwrap();
            for (old, new) in last.edits.iter_mut().zip(&recorded) {
                old.inserted.push_str(&new.inserted);
            }
            last.after = self.selections.clone();
        } else {
            self.undo.push_back(Transaction {
                edits: recorded,
                before,
                after: self.selections.clone(),
                typing,
            });
            if self.undo.len() > HISTORY {
                self.undo.pop_front();
            }
        }
        self.redo.clear();
        self.touch(first_line);
        true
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
            start > 0 && word_class(self.rope.char(start - 1)) == 2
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
        let changed = self.edit(edits, false);
        // Carets sit after each closer: step back inside the pair.
        for selection in &mut self.selections {
            *selection = Selection::caret(selection.cursor - 1);
        }
        if let Some(last) = self.undo.back_mut() {
            last.after = self.selections.clone();
        }
        changed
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
        let edits = self
            .selections
            .iter()
            .map(|selection| (selection.cursor - 1..selection.cursor + 1, String::new()))
            .collect();
        self.edit(edits, false)
    }

    /// Replaces one range, for find and replace. Selections collapse after it.
    pub fn replace_range(&mut self, range: Range<usize>, text: &str) -> bool {
        self.replace_ranges(vec![(range, text.to_owned())])
    }

    /// Replaces ascending, non-overlapping ranges as one undo step.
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
        self.edit(edits, false)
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
            match edits.last_mut() {
                Some((last, _)) if range.start < last.end => last.end = last.end.max(range.end),
                _ => edits.push((range, String::new())),
            }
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
        let changed = self.edit(edits, false);
        if changed && splits.iter().any(|back| *back > 0) && splits.len() == self.selections.len() {
            for (selection, back) in self.selections.iter_mut().zip(&splits) {
                *selection = Selection::caret(selection.cursor - back);
            }
            if let Some(last) = self.undo.back_mut() {
                last.after = self.selections.clone();
            }
        }
        changed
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
        self.selections = before
            .iter()
            .map(|selection| Selection {
                anchor: map(selection.anchor),
                cursor: map(selection.cursor),
            })
            .collect();
        self.merge_selections(None);
        if let Some(last) = self.undo.back_mut() {
            last.after = self.selections.clone();
        }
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
        let edits = self
            .selections
            .iter()
            .map(|selection| {
                let range = selection.range();
                let text = if self.indentation.unit == "\t" {
                    "\t".to_owned()
                } else {
                    let (line, byte) = self.position(range.start);
                    let column = self.display_column(&self.line(line)[..byte]);
                    let width = self.indentation.unit.chars().count().max(1);
                    " ".repeat(width - column % width)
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
        let tab = self.indentation.tab_width.max(1);
        head.graphemes(true).fold(0, |column, grapheme| {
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
            let target = line as isize + lines;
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
                while at > 0 && word_class(self.rope.char(at - 1)) == 0 {
                    at -= 1;
                }
                if at > 0 {
                    let class = word_class(self.rope.char(at - 1));
                    while at > 0 && word_class(self.rope.char(at - 1)) == class {
                        at -= 1;
                    }
                }
                at
            }
            Motion::WordRight => {
                let mut at = from;
                if at < len {
                    let class = word_class(self.rope.char(at));
                    while at < len && class != 0 && word_class(self.rope.char(at)) == class {
                        at += 1;
                    }
                }
                while at < len && word_class(self.rope.char(at)) == 0 {
                    at += 1;
                }
                at
            }
            Motion::LineStart => {
                let text = self.line(line);
                let blank = text
                    .chars()
                    .take_while(|ch| *ch == ' ' || *ch == '\t')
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
        let class = word_class(self.rope.char(at));
        let (mut from, mut to) = (at, at + 1);
        while from > start && word_class(self.rope.char(from - 1)) == class {
            from -= 1;
        }
        while to < end && word_class(self.rope.char(to)) == class {
            to += 1;
        }
        from..to
    }

    /// Every match of a regular expression, ascending, as char ranges, or why
    /// the pattern could not be used. A match may cross lines, and `^` and `$`
    /// match at the edges of lines.
    pub fn find_all_regex(
        &self,
        pattern: &str,
        case_sensitive: bool,
    ) -> Result<Vec<Range<usize>>, String> {
        if pattern.is_empty() {
            return Ok(Vec::new());
        }
        #[cfg(not(feature = "regex"))]
        {
            let _ = case_sensitive;
            Err("regular expressions need the `regex` feature".to_owned())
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
                    error
                        .to_string()
                        .lines()
                        .find(|line| !line.trim().is_empty())
                        .unwrap_or("invalid pattern")
                        .trim()
                        .to_owned()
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
                ch.to_lowercase().next().unwrap_or(ch)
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
                    .and_then(|index| chars.get(index))
                    .is_some_and(|ch| word_class(*ch) == 2)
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
        let free = |range: &&Range<usize>| !taken.contains(range);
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
        // Earlier edits are restored first, so each `at` is valid again.
        for edit in &transaction.edits {
            let inserted = edit.inserted.chars().count();
            self.splice(edit.at, inserted, &edit.removed);
        }
        self.restore(&transaction.before);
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
        for edit in transaction.edits.iter().rev() {
            let removed = edit.removed.chars().count();
            self.splice(edit.at, removed, &edit.inserted);
        }
        self.restore(&transaction.after);
        transaction.typing = false;
        let line = self
            .rope
            .char_to_line(transaction.edits[0].at.min(self.len_chars()));
        self.undo.push_back(transaction);
        self.touch(line);
        true
    }

    fn restore(&mut self, selections: &[Selection]) {
        self.selections = selections.to_vec();
        self.primary = self.primary.min(self.selections.len().saturating_sub(1));
        self.goals = vec![None; self.selections.len()];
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
mod tests {
    use super::*;

    fn carets(document: &TextDocument) -> Vec<usize> {
        document.selections().iter().map(|s| s.cursor).collect()
    }

    /// Every window of a few lengths over a document, and all of it, against
    /// reading the lines one at a time.
    fn assert_lines_in_match_line(document: &TextDocument) {
        let total = document.len_lines();
        let each = |range: Range<usize>| range.map(|line| document.line(line)).collect::<Vec<_>>();
        for start in 0..=total + 2 {
            for length in [0, 1, 2, 33] {
                let range = start..start + length;
                assert_eq!(
                    document.lines_in(range.clone()).collect::<Vec<_>>(),
                    each(range.clone()),
                    "{range:?} of {total} lines"
                );
            }
        }
        assert_eq!(
            document.lines_in(0..total + 2).collect::<Vec<_>>(),
            each(0..total + 2)
        );
    }

    /// Enough lines for a rope several levels deep, of every length from 0 to
    /// 130 bytes so that line breaks fall at every offset of a leaf, with
    /// lines that hold multi-byte characters and the less usual line breaks.
    fn varied_text(final_newline: bool) -> String {
        let odd = [
            "\u{e9}",
            "\u{4e2d}\u{6587}",
            "\u{1f600}",
            "\u{2028}",
            "\u{85}",
            "\u{b}",
            "\u{c}",
        ];
        let mut text = String::new();
        for n in 0..3_100_usize {
            if n % 97 == 5 {
                text.push_str(odd[(n / 97) % odd.len()]);
            }
            for k in 0..n % 131 {
                text.push(char::from(b'a' + ((n + k) % 26) as u8));
            }
            if n == 1_500 {
                text.push_str(&"long ".repeat(1_000));
            }
            text.push('\n');
        }
        if !final_newline {
            text.pop();
        }
        text
    }

    #[test]
    fn lines_in_gives_the_lines_that_line_gives() {
        for final_newline in [true, false] {
            assert_lines_in_match_line(&TextDocument::from_text(&varied_text(final_newline)));
        }
        for text in ["", "a", "a\n", "\n", "\n\n", "a\n\nb", "\u{2028}"] {
            assert_lines_in_match_line(&TextDocument::from_text(text));
        }
    }

    #[test]
    fn lines_in_follows_a_document_through_edits() {
        let mut document = TextDocument::from_text(&varied_text(true));
        let end = document.len_chars();
        let middle = document.len_chars() / 2;
        // A window of the sizes an editor asks for, at places that edits move.
        let check = |document: &TextDocument| {
            let total = document.len_lines();
            for start in [0, 1, total / 2, total.saturating_sub(34), total - 1, total] {
                let range = start..start + 33;
                assert_eq!(
                    document.lines_in(range.clone()).collect::<Vec<_>>(),
                    range.map(|line| document.line(line)).collect::<Vec<_>>()
                );
            }
        };
        let edits: [(usize, &str); 6] = [
            (0, "\n"),
            (middle, "a\r\nb\rc"),
            (end, "\n"),
            (middle, "x"),
            (end, "tail"),
            (0, "head"),
        ];
        for (at, text) in edits {
            let at = at.min(document.len_chars());
            document.set_selection(at, at);
            assert!(document.insert(text));
            check(&document);
        }
        document.set_selection(1, 1);
        assert!(document.backspace(false));
        check(&document);
        let from = document.len_chars() / 3;
        document.set_selection(from, from + 4_000);
        assert!(document.delete(false));
        check(&document);
        while document.undo() {
            check(&document);
        }
        while document.redo() {
            check(&document);
        }
        document.set_text("one\ntwo\n");
        check(&document);
    }

    #[test]
    fn lines_in_does_not_panic_for_any_range() {
        let document = TextDocument::from_text("a\nb\n");
        assert_eq!(document.len_lines(), 3);
        let (low, high) = (2, 5);
        assert_eq!(document.lines_in(high..low).count(), 0);
        assert_eq!(document.lines_in(3..6).collect::<Vec<_>>(), ["", "", ""]);
        assert_eq!(
            document
                .lines_in(usize::MAX - 1..usize::MAX)
                .collect::<Vec<_>>(),
            [""]
        );
        assert_eq!(document.lines_in(2..9).collect::<Vec<_>>()[..2], ["", ""]);
        let empty = TextDocument::new();
        assert_eq!(empty.lines_in(0..1).collect::<Vec<_>>(), [""]);
        assert_eq!(empty.lines_in(1..2).collect::<Vec<_>>(), [""]);
        assert_eq!(empty.lines_in(0..3).collect::<Vec<_>>(), ["", "", ""]);
    }

    #[test]
    fn the_widest_line_stays_right_through_edits_without_reading_the_text_again() {
        // What a document that has just been opened would answer.
        let fresh = |document: &TextDocument| {
            let mut copy = TextDocument::from_text(&document.text());
            copy.indentation.tab_width = document.indentation.tab_width;
            copy.widest_line()
        };
        let mut document = TextDocument::from_text("short\na longer line here\n\tx\nmid line\n");
        assert_eq!(document.widest_line(), 1);
        // A small generator, so that the same edits run every time.
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = |limit: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % limit.max(1) as u64) as usize
        };
        let pieces = [
            "x",
            "wide wide wide wide",
            "\n",
            "\t",
            "a\nbb\nccc",
            "\n\n",
            "the longest piece of them all, by some way\n",
        ];
        for step in 0..3000 {
            let len = document.len_chars();
            match next(10) {
                0..=4 => {
                    let at = next(len + 1);
                    document.replace_range(at..at, pieces[next(pieces.len())]);
                }
                5..=7 => {
                    let start = next(len + 1);
                    let end = (start + next(40)).min(len);
                    document.replace_range(start..end, "");
                }
                8 => {
                    let start = next(len + 1);
                    let end = (start + next(25)).min(len);
                    document.replace_range(start..end, pieces[next(pieces.len())]);
                }
                _ => {
                    if next(2) == 0 {
                        document.undo();
                    } else {
                        document.redo();
                    }
                }
            }
            assert_eq!(
                document.widest_line(),
                fresh(&document),
                "after step {step}: {:?}",
                document.text()
            );
        }
        // A tab width that changes is counted again.
        document.replace_range(0..0, "\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\n");
        document.indentation.tab_width = 16;
        assert_eq!(document.widest_line(), fresh(&document));
        document.replace_range(0..0, "y");
        assert_eq!(document.widest_line(), fresh(&document));
    }

    #[test]
    fn typing_merges_into_one_undo_step_and_moves_break_it() {
        let mut document = TextDocument::from_text("");
        for ch in ["h", "i", "!"] {
            document.insert(ch);
        }
        document.move_cursors(Motion::Left, false);
        document.insert("?");
        assert_eq!(document.text(), "hi?!");
        document.undo();
        assert_eq!(document.text(), "hi!");
        document.undo();
        assert_eq!(document.text(), "");
        assert!(!document.undo());
        document.redo();
        document.redo();
        assert_eq!(document.text(), "hi?!");
        assert_eq!(carets(&document), [3]);
        // A new edit drops the redo branch.
        document.undo();
        document.insert("x");
        assert!(!document.can_redo());
    }

    /// A document whose history is full: `HISTORY + extra` edits that cannot
    /// merge, each adding a distinct token. Returns the text after each edit.
    fn document_with_full_history(extra: usize) -> (TextDocument, Vec<String>) {
        let mut document = TextDocument::from_text("");
        let mut texts = vec![document.text()];
        for n in 0..HISTORY + extra {
            let end = document.len_chars();
            assert!(document.replace_range(end..end, &format!("<{n}>")));
            texts.push(document.text());
        }
        (document, texts)
    }

    #[test]
    fn the_history_is_capped_and_drops_the_oldest_step() {
        let extra = 50;
        let (mut document, texts) = document_with_full_history(extra);
        let last = texts.len() - 1;
        for steps in 1..=HISTORY {
            assert!(document.undo(), "undo {steps}");
            assert_eq!(document.text(), texts[last - steps], "undo {steps}");
        }
        assert!(!document.can_undo());
        assert!(!document.undo());
        assert_eq!(document.text(), texts[extra]);
        for steps in 1..=HISTORY {
            assert!(document.redo(), "redo {steps}");
            assert_eq!(document.text(), texts[extra + steps], "redo {steps}");
        }
        assert!(!document.redo());
        assert_eq!(document.text(), texts[last]);
        assert!(document.can_undo());
    }

    #[test]
    fn typing_still_merges_after_the_history_wrapped() {
        let (mut document, texts) = document_with_full_history(300);
        let before = document.text();
        assert!(document.insert("a"));
        assert!(document.insert("b"));
        assert_eq!(document.text(), format!("{before}ab"));
        assert!(document.undo());
        assert_eq!(document.text(), before);
        assert!(document.can_undo());
        let mut undone = 1;
        while document.undo() {
            undone += 1;
        }
        assert_eq!(undone, HISTORY);
        assert_eq!(document.text(), texts[texts.len() - HISTORY]);
    }

    #[test]
    fn moving_the_caret_still_ends_a_typing_step_after_the_history_wrapped() {
        let (mut document, _) = document_with_full_history(300);
        let before = document.text();
        assert!(document.insert("a"));
        document.move_cursors(Motion::Left, false);
        document.move_cursors(Motion::Right, false);
        assert!(document.insert("b"));
        assert_eq!(document.text(), format!("{before}ab"));
        assert!(document.undo());
        assert_eq!(document.text(), format!("{before}a"));
        assert!(document.undo());
        assert_eq!(document.text(), before);
    }

    #[test]
    fn pairs_newlines_and_indents_adjust_the_newest_step_after_the_history_wrapped() {
        let (mut document, _) = document_with_full_history(120);
        let steps: [fn(&mut TextDocument) -> bool; 3] = [
            |document| document.insert_paired("{"),
            |document| document.newline(),
            |document| document.indent(),
        ];
        for (n, step) in steps.into_iter().enumerate() {
            if n == 2 {
                // Several lines selected: the lines are shifted as one step.
                let end = document.len_chars();
                document.set_selection(0, end);
            }
            let text = document.text();
            let selections = document.selections().to_vec();
            assert!(step(&mut document));
            let changed = document.text();
            let after = document.selections().to_vec();
            assert_ne!(changed, text);
            assert!(document.undo());
            assert_eq!(document.text(), text);
            assert_eq!(document.selections(), selections);
            assert!(document.redo());
            assert_eq!(document.text(), changed);
            assert_eq!(document.selections(), after);
        }
    }

    #[test]
    fn a_clone_of_a_wrapped_history_undoes_the_same_steps() {
        let (mut document, _) = document_with_full_history(250);
        let mut copy = document.clone();
        assert_eq!(format!("{document:?}"), format!("{copy:?}"));
        loop {
            let undone = document.undo();
            assert_eq!(copy.undo(), undone);
            assert_eq!(document.text(), copy.text());
            assert_eq!(document.selections(), copy.selections());
            if !undone {
                break;
            }
        }
        assert_eq!(format!("{document:?}"), format!("{copy:?}"));
    }

    #[test]
    fn undo_and_redo_across_the_history_cap_follow_a_plain_model() {
        let mut document = TextDocument::from_text("");
        // The texts to go back to, oldest first, and the texts to go forward to.
        let mut past: Vec<String> = Vec::new();
        let mut future: Vec<String> = Vec::new();
        let mut current = String::new();
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = |limit: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % limit as u64) as usize
        };
        for step in 0..5_000 {
            // Mostly edits, so that the history fills and stays full.
            match next(8) {
                0 => {
                    let undone = document.undo();
                    assert_eq!(undone, !past.is_empty(), "undo at step {step}");
                    if let Some(text) = past.pop() {
                        future.push(std::mem::replace(&mut current, text));
                    }
                }
                1 => {
                    let redone = document.redo();
                    assert_eq!(redone, !future.is_empty(), "redo at step {step}");
                    if let Some(text) = future.pop() {
                        past.push(std::mem::replace(&mut current, text));
                    }
                }
                _ => {
                    let at = next(current.chars().count() + 1);
                    let token = format!("[{step}]");
                    assert!(document.replace_range(at..at, &token));
                    past.push(current.clone());
                    if past.len() > HISTORY {
                        past.remove(0);
                    }
                    future.clear();
                    let byte = current
                        .char_indices()
                        .nth(at)
                        .map_or(current.len(), |c| c.0);
                    current.insert_str(byte, &token);
                }
            }
            assert_eq!(document.text(), current, "step {step}");
            assert_eq!(document.can_undo(), !past.is_empty(), "step {step}");
            assert_eq!(document.can_redo(), !future.is_empty(), "step {step}");
        }
    }

    #[test]
    fn graphemes_words_lines_and_sticky_columns_move_as_editors_do() {
        let mut document =
            TextDocument::from_text("let e\u{301}👩‍💻 = foo_bar(1);\n\tx\n\nlonger line");
        document.set_selection(4, 4);
        document.move_cursors(Motion::Right, false);
        assert_eq!(carets(&document), [6]); // e + combining accent
        document.move_cursors(Motion::Right, false);
        assert_eq!(carets(&document), [9]); // the ZWJ emoji is three chars
        document.move_cursors(Motion::WordRight, false);
        document.move_cursors(Motion::WordRight, false);
        let (line, byte) = document.position(document.primary().cursor);
        assert_eq!(&document.line(line)[byte..], "foo_bar(1);");
        document.move_cursors(Motion::WordRight, true);
        assert_eq!(document.selected_text(), "foo_bar");
        document.move_cursors(Motion::LineEnd, false);
        let column = document.position(document.primary().cursor).1;
        assert_eq!(column, document.line(0).len());
        // Down through a short and an empty line and back to the long column.
        document.move_cursors(Motion::Down, false);
        assert_eq!(document.position(document.primary().cursor), (1, 2));
        document.move_cursors(Motion::Down, false);
        assert_eq!(document.position(document.primary().cursor), (2, 0));
        document.move_cursors(Motion::Down, false);
        assert_eq!(document.position(document.primary().cursor), (3, 11));
        // Smart home toggles between the first non-blank and column zero.
        document.set_selection(document.offset(1, 2), document.offset(1, 2));
        document.move_cursors(Motion::LineStart, false);
        assert_eq!(document.position(document.primary().cursor), (1, 1));
        document.move_cursors(Motion::LineStart, false);
        assert_eq!(document.position(document.primary().cursor), (1, 0));
        document.move_cursors(Motion::Left, false);
        assert_eq!(document.position(document.primary().cursor).0, 0);
        document.move_cursors(Motion::Lines(100), false);
        assert_eq!(document.primary().cursor, document.len_chars());
    }

    #[test]
    fn several_cursors_edit_together_and_undo_as_one() {
        let mut document = TextDocument::from_text("a1\na2\na3");
        document.set_selection(0, 1);
        document.add_selection(3, 4);
        document.add_selection(6, 7);
        document.insert("bb");
        assert_eq!(document.text(), "bb1\nbb2\nbb3");
        assert_eq!(carets(&document), [2, 6, 10]);
        document.backspace(false);
        assert_eq!(document.text(), "b1\nb2\nb3");
        document.undo();
        document.undo();
        assert_eq!(document.text(), "a1\na2\na3");
        assert_eq!(document.selections().len(), 3);
        // Overlapping selections merge into one.
        document.set_selection(0, 4);
        document.add_selection(2, 6);
        assert_eq!(
            document.selections(),
            [Selection {
                anchor: 0,
                cursor: 6
            }]
        );
    }

    #[test]
    fn newline_indent_outdent_cut_and_crlf_round_trip() {
        let mut document = TextDocument::from_text("fn main() {\r\n}");
        document.set_selection(11, 11);
        document.newline();
        document.insert("x");
        assert_eq!(document.text(), "fn main() {\r\n    x\r\n}");
        // Indent and outdent whole lines keep the selection.
        document.set_selection(0, document.len_chars());
        document.indent();
        assert_eq!(document.text(), "    fn main() {\r\n        x\r\n    }");
        assert_eq!(document.primary().range(), 0..document.len_chars());
        document.outdent();
        document.outdent();
        assert_eq!(document.text(), "fn main() {\r\nx\r\n}");
        // Tab at a caret pads to the next stop.
        document.set_selection(2, 2);
        document.indent();
        assert_eq!(document.line(0), "fn   main() {");
        document.undo();
        // Copy and cut without a selection take the whole line.
        document.set_selection(13, 13);
        assert_eq!(document.copy_text(), "x\n");
        assert_eq!(document.cut(), "x\n");
        assert_eq!(document.text(), "fn main() {\r\n}");
    }

    #[test]
    fn pairs_close_wrap_step_over_and_delete_together_and_enter_opens_blocks() {
        let mut document = TextDocument::from_text("");
        document.insert_paired("f");
        document.insert_paired("(");
        assert_eq!(
            (document.text().as_str(), carets(&document)),
            ("f()", vec![2])
        );
        document.insert_paired("\"");
        document.insert_paired("x");
        document.insert_paired("\"");
        document.insert_paired(")");
        assert_eq!(
            (document.text().as_str(), carets(&document)),
            ("f(\"x\")", vec![6])
        );
        // A quote typed right after a word does not pair.
        document.set_selection(1, 1);
        document.insert_paired("\"");
        assert_eq!(document.text(), "f\"(\"x\")");
        document.undo();
        document.set_selection(6, 6);
        document.insert_paired(" ");
        document.insert_paired("{");
        document.newline();
        document.insert("body");
        assert_eq!(document.text(), "f(\"x\") {\n    body\n}");
        document.undo();
        document.undo();
        document.backspace_paired();
        assert_eq!(document.text(), "f(\"x\") ");
        // A selection is wrapped.
        document.set_selection(2, 5);
        document.insert_paired("[");
        assert_eq!(document.text(), "f([\"x\"]) ");
    }

    /// Double-quoted strings and `//` comments, enough for these tests; a
    /// line that is all `#` is one comment running over the lines around it.
    fn quiet(document: &TextDocument) -> impl FnMut(usize) -> Vec<Range<usize>> + '_ {
        |line| {
            let text = document.line(line);
            if text.starts_with('#') {
                return core::iter::once(0..text.len()).collect();
            }
            let mut ranges = Vec::new();
            let mut open = None;
            for (at, ch) in text.char_indices() {
                match (ch, open) {
                    ('"', None) => open = Some(at),
                    ('"', Some(start)) => {
                        ranges.push(start..at + 1);
                        open = None;
                    }
                    ('/', None) if text[at..].starts_with("//") => {
                        ranges.push(at..text.len());
                        break;
                    }
                    _ => {}
                }
            }
            ranges
        }
    }

    #[test]
    fn brackets_in_strings_and_comments_pair_only_among_themselves() {
        let document = TextDocument::from_text("call(\")\", x) // )\n");
        // Unaware of strings, the first `)` closes the call.
        assert_eq!(document.matching_bracket(4), Some((4, 6)));
        let mut strings = quiet(&document);
        assert_eq!(document.matching_bracket_in(4, &mut strings), Some((4, 11)));
        assert_eq!(
            document.matching_bracket_in(12, &mut strings),
            Some((11, 4))
        );
        // A bracket in a string or a comment has no partner in code.
        assert_eq!(document.matching_bracket_in(6, &mut strings), None);
        assert_eq!(document.matching_bracket_in(16, &mut strings), None);

        // Inside one string brackets pair; the search ends where it does.
        let document = TextDocument::from_text("a = \"(b) (\" + \")\"");
        let mut strings = quiet(&document);
        assert_eq!(document.matching_bracket_in(5, &mut strings), Some((5, 7)));
        assert_eq!(document.matching_bracket_in(8, &mut strings), Some((7, 5)));
        assert_eq!(document.matching_bracket_in(9, &mut strings), None);

        // A comment over several lines is one place, and code around it another.
        let document = TextDocument::from_text("f(\n# (\n# )\n)");
        let mut comments = quiet(&document);
        assert_eq!(
            document.matching_bracket_in(1, &mut comments),
            Some((1, 11))
        );
        assert_eq!(
            document.matching_bracket_in(12, &mut comments),
            Some((11, 1))
        );
        assert_eq!(document.matching_bracket_in(5, &mut comments), Some((5, 9)));
        assert_eq!(
            document.matching_bracket_in(10, &mut comments),
            Some((9, 5))
        );
    }

    #[test]
    fn search_occurrences_vertical_cursors_and_brackets() {
        let mut document = TextDocument::from_text("foo Foo foobar\nfoo(bar[1], {x})\n  foo");
        assert_eq!(document.find_all("foo", true, false).len(), 4);
        assert_eq!(document.find_all("foo", false, false).len(), 5);
        assert_eq!(
            document.find_all("foo", false, true),
            [0..3, 4..7, 15..18, 34..37]
        );
        assert!(document.find_all("", true, false).is_empty());
        // Ctrl+D: word first, then following occurrences, wrapping around.
        document.set_selection(16, 16);
        assert!(document.select_next_occurrence());
        assert_eq!(document.selected_text(), "foo");
        assert!(document.select_next_occurrence());
        assert!(document.select_next_occurrence());
        assert_eq!(
            document
                .selections()
                .iter()
                .map(|s| s.range())
                .collect::<Vec<_>>(),
            [0..3, 15..18, 34..37]
        );
        document.insert("x");
        assert_eq!(document.text(), "x Foo foobar\nx(bar[1], {x})\n  x");
        document.undo();
        // Carets stack vertically in the same column.
        document.set_selection(2, 2);
        assert!(document.add_cursor_vertically(true));
        assert!(document.add_cursor_vertically(true));
        assert!(!document.add_cursor_vertically(true));
        assert_eq!(carets(&document), [2, 17, 34]);
        // Brackets match at or just before the offset, across nesting.
        assert_eq!(document.matching_bracket(18), Some((18, 30)));
        assert_eq!(document.matching_bracket(31), Some((30, 18)));
        assert_eq!(document.matching_bracket(23), Some((22, 24)));
        assert_eq!(document.matching_bracket(5), None);
    }

    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn plain_search_matches_across_line_breaks() {
        let document = TextDocument::from_text("xa\nb\nA\nB\na\nb\nbb");
        assert_eq!(document.find_all("a\nb", true, false), [1..4, 9..12]);
        assert_eq!(document.find_all("a\nb", false, false), [1..4, 5..8, 9..12]);
        // The characters around a match still decide whole words.
        assert_eq!(document.find_all("a\nb", true, true), [9..12]);
        assert_eq!(document.find_all("b\n", true, false).len(), 2);
        // Matches do not overlap.
        let document = TextDocument::from_text("a\na\na");
        assert_eq!(document.find_all("a\na", true, false), [0..3]);
    }

    #[cfg(feature = "regex")]
    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn regex_matches_are_char_ranges_and_may_cross_line_breaks() {
        // Ranges count chars, not bytes, on the first line and after it.
        let document = TextDocument::from_text("é a\nçç a");
        assert_eq!(document.find_all_regex("a", true).unwrap(), [2..3, 7..8]);
        assert_eq!(document.find_all_regex("ç+", true).unwrap(), [4..6]);

        let document = TextDocument::from_text("foo\nbar\nfoo\n\nbaz");
        assert_eq!(document.find_all_regex("o\nb", true).unwrap(), [2..5]);
        assert_eq!(
            document.find_all_regex(r"foo\s+b", true).unwrap(),
            [0..5, 8..14]
        );
        // `^` and `$` stay at the edges of lines.
        assert_eq!(document.find_all_regex("^bar$", true).unwrap(), [4..7]);
        assert_eq!(
            document.find_all_regex("foo$", true).unwrap(),
            [0..3, 8..11]
        );
        assert_eq!(document.find_all_regex("^b", true).unwrap(), [4..5, 13..14]);
        // An empty match highlights nothing.
        assert!(document.find_all_regex("^$", true).unwrap().is_empty());
    }

    #[test]
    fn revisions_report_the_first_changed_line_and_the_saved_state() {
        let mut document = TextDocument::from_text("one\ntwo\nthree");
        assert!(!document.is_modified());
        let start = document.revision();
        document.set_selection(8, 8);
        document.insert("X");
        document.set_selection(4, 4);
        document.insert("Y");
        assert_eq!(document.changed_since(start), Some(1));
        assert_eq!(document.changed_since(start + 1), Some(1));
        assert_eq!(document.changed_since(document.revision()), None);
        assert!(document.is_modified());
        document.mark_saved();
        assert!(!document.is_modified());
        document.undo();
        assert!(document.is_modified());
        assert!(document.replace_ranges(vec![(0..3, "1".into()), (2..5, "skipped".into())]));
        assert_eq!(document.line(0), "1");
        assert_eq!(document.word_at(3), 2..5);
    }
}
