//! Shared vocabulary of the multi-line editors: highlighting, search,
//! diagnostics, options and the operations input queues until the next
//! declaration can apply them to the app-owned document.
use crate::Motion;
#[cfg(feature = "std")]
use crate::{Length, Style, TextDocument};
#[cfg(feature = "std")]
use alloc::borrow::Cow;
use alloc::borrow::ToOwned;
use alloc::string::String;
#[cfg(feature = "std")]
use alloc::string::ToString;
use alloc::vec::Vec;
#[cfg(feature = "std")]
use core::cell::RefCell;
use core::ops::Range;
use glassmere_scene::{Color, Point, TextSpan};

/// Colour and font changes for a byte range of one line.
#[derive(Clone, Debug, PartialEq)]
pub struct HighlightSpan {
    /// The bytes of the line to colour, as a range into `TextDocument::line(line)`.
    pub range: Range<usize>,
    /// The text colour of the range.
    pub color: Color,
    /// The font weight of the range, on the scale of `TextStyle::weight` (400 is regular), or `None` to keep the editor's.
    pub weight: Option<u16>,
    /// Whether the range is drawn italic. The editor's own text is not italic.
    pub italic: bool,
}

/// Syntax colouring, asked line by line, in ascending order, for the lines the
/// editor declares: the visible ones and some more above and below them. Implementations keep their own per-line state and use
/// `TextDocument::revision` and `changed_since` to reuse it across frames.
#[cfg(feature = "std")]
pub trait Highlighter {
    /// Called once per declaration before the lines are asked for.
    fn begin(&mut self, _document: &TextDocument) {}

    /// Ascending, non-overlapping spans over `document.line(line)`.
    fn highlight(&mut self, document: &TextDocument, line: usize) -> Vec<HighlightSpan>;

    /// The byte ranges of `document.line(line)` that are strings or comments,
    /// ascending, so that a bracket in code is not paired with one in them.
    /// Asked in ascending order for the lines a bracket search crosses.
    /// Nothing, the default, pairs brackets wherever they are.
    fn strings_and_comments(
        &mut self,
        _document: &TextDocument,
        _line: usize,
    ) -> Vec<Range<usize>> {
        Vec::new()
    }

    /// True while lines were returned plain because parsing has not reached
    /// them yet; the editor keeps asking for frames until it turns false.
    fn pending(&self) -> bool {
        false
    }
}

/// How serious a [`Diagnostic`] is. It picks the colour of the underline and the gutter mark; the colours are fixed. A line that several diagnostics start on gets the gutter mark of the highest severity among them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Severity {
    /// The lowest severity, drawn in grey.
    Hint,
    /// Drawn in blue.
    Info,
    /// Drawn in yellow.
    Warning,
    /// The highest severity, drawn in red.
    Error,
}

impl Severity {
    pub(crate) fn color(self) -> Color {
        match self {
            Self::Error => Color(229, 83, 75, 255),
            Self::Warning => Color(229, 192, 70, 255),
            Self::Info => Color(90, 160, 230, 255),
            Self::Hint => Color(140, 150, 160, 255),
        }
    }
}

/// An app-supplied problem over a char range: underlined in the text, marked
/// in the gutter, and its message shown when the pointer rests on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    /// The chars the problem covers, as char offsets into the document; the text is
    /// underlined over them, and the gutter mark is on the line they start on.
    pub range: Range<usize>,
    /// How serious it is.
    pub severity: Severity,
    /// What is shown when the pointer rests on the range.
    pub message: String,
}

/// Editor commands beyond text editing. Hosts send them as `Event::Editor`
/// (the desktop host maps Ctrl+F, Ctrl+H, F3, Shift+F3, Ctrl+D,
/// Ctrl+Alt+Up/Down, and for rich text Ctrl+B, Ctrl+I, Ctrl+U, Ctrl+E and
/// Ctrl+Shift+X, with Cmd in place of Ctrl on macOS); apps may send them from
/// menus.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum EditorCommand {
    /// Open the find bar, searching for the selected text when it is on one line.
    Find,
    /// Open the find bar with its replace controls, searching for the selected text when it is on one line.
    Replace,
    /// Select the next match after the primary selection, wrapping at the end.
    FindNext,
    /// Select the match before the primary selection, wrapping at the start.
    FindPrevious,
    /// Close the find bar.
    CloseFind,
    /// A caret selects its word; a selection adds its next occurrence.
    SelectNextOccurrence,
    /// Add a caret one line above the cursor of the first selection, in the same display column, or at the end of that line if it is shorter.
    AddCursorAbove,
    /// Add a caret one line below the cursor of the last selection, in the same display column, or at the end of that line if it is shorter.
    AddCursorBelow,
    /// Adds a caret under this window point. A press of the primary button
    /// with Alt held does it without this command.
    AddCursorAt(Point),
    /// Rich text editors: toggle a mark on the selection or for typing.
    ToggleBold,
    /// Make the selection italic, or typing from the caret italic, or turn that off again.
    ToggleItalic,
    /// Underline the selection, or typing from the caret, or turn that off again.
    ToggleUnderline,
    /// Strike through the selection, or typing from the caret, or turn that off again.
    ToggleStrikethrough,
    /// Set the selection as inline code, or typing from the caret, or turn that off again.
    ToggleCode,
}

/// App-owned search state of one editor. While `open`, the editor shows its
/// find bar and highlights every match.
#[cfg(feature = "std")]
#[derive(Clone, Debug, Default)]
pub struct FindState {
    /// Whether the find bar is showing. `EditorCommand::Find` and `Replace` set it and `CloseFind` clears it.
    pub open: bool,
    /// Also show the replace field and buttons.
    pub replace: bool,
    /// What to search for: plain text, or a pattern when `regex` is set. `EditorCommand::Find` and `Replace` fill it with the selected text when that is not empty and has no line break.
    pub query: String,
    /// The text that replaces a match. It is inserted literally, also when `regex` is set, so `$1` and the like are not expanded. Its line breaks become `\n`.
    pub replacement: String,
    /// Whether upper and lower case must agree. Off by default.
    pub case_sensitive: bool,
    /// Match only where the chars just before and just after the match are not alphanumeric or `_`. Ignored when `regex` is set.
    pub whole_word: bool,
    /// Read the query as a regular expression. `whole_word` is ignored then;
    /// write the boundaries into the pattern.
    pub regex: bool,
    matches: Vec<Range<usize>>,
    /// The text that was searched, kept as the rope to know it again: two
    /// documents may well be at the same revision. Then the query and its
    /// case, whole-word and regex switches.
    searched: Option<(ropey::Rope, String, bool, bool, bool)>,
    error: Option<String>,
}

#[cfg(feature = "std")]
impl FindState {
    /// The matches found by the last search, as char ranges, ascending. Searching
    /// happens in [`refresh`](Self::refresh), which [`apply`](Self::apply) calls
    /// while the find bar is open.
    #[must_use]
    pub fn matches(&self) -> &[Range<usize>] {
        &self.matches
    }

    /// Why the last search found nothing, when it was the query's fault.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Whether the last search is of this text and these settings.
    fn is_current(&self, document: &TextDocument) -> bool {
        self.searched
            .as_ref()
            .is_some_and(|(rope, query, case, word, regex)| {
                rope.is_instance(document.rope())
                    && *query == self.query
                    && (*case, *word, *regex) == (self.case_sensitive, self.whole_word, self.regex)
            })
    }

    fn search(&self, document: &TextDocument) -> (Vec<Range<usize>>, Option<String>) {
        if self.regex {
            match document.find_all_regex(&self.query, self.case_sensitive) {
                Ok(matches) => (matches, None),
                Err(error) => (Vec::new(), Some(error.to_string())),
            }
        } else {
            (
                document.find_all(&self.query, self.case_sensitive, self.whole_word),
                None,
            )
        }
    }

    /// Searches again only when the document or the query changed. `apply`
    /// calls this itself; an application that searches without it calls it
    /// before reading `matches`.
    pub fn refresh(&mut self, document: &TextDocument) {
        if !self.is_current(document) {
            (self.matches, self.error) = self.search(document);
            self.searched = Some((
                document.rope().clone(),
                self.query.clone(),
                self.case_sensitive,
                self.whole_word,
                self.regex,
            ));
        }
    }

    /// The matches and error `refresh` would leave, without keeping them:
    /// what the find bar reads in a view that only has `&FindState`. The last
    /// search is reused while it is current, which it is unless the document
    /// changed outside `apply`.
    pub(crate) fn found(
        &self,
        document: &TextDocument,
    ) -> (Cow<'_, [Range<usize>]>, Option<Cow<'_, str>>) {
        if self.is_current(document) {
            (
                Cow::Borrowed(&self.matches),
                self.error.as_deref().map(Cow::Borrowed),
            )
        } else {
            let (matches, error) = self.search(document);
            (Cow::Owned(matches), error.map(Cow::Owned))
        }
    }

    /// Applies one operation of a code editor that has a find bar: the
    /// editor commands that open, close and step through the search, the bar's
    /// own edits (`TextOp::Find`), and everything else through
    /// [`TextDocument::apply_with`]. Call it from `update` instead of
    /// `TextDocument::apply`. While the bar is open the matches are searched
    /// again here, so the view reads them without writing.
    pub fn apply<M: 'static>(
        &mut self,
        document: &mut TextDocument,
        op: TextOp,
        effects: &mut crate::Effects<'_, M>,
    ) {
        match op {
            TextOp::Command(search @ (EditorCommand::Find | EditorCommand::Replace)) => {
                self.open = true;
                self.replace |= search == EditorCommand::Replace;
                // Search for the selection, as editors do.
                let selected = document.selected_text();
                if !selected.is_empty() && !selected.contains('\n') {
                    self.query = selected;
                }
            }
            TextOp::Command(EditorCommand::CloseFind) => self.open = false,
            TextOp::Command(EditorCommand::FindNext) => {
                self.step(document, true);
            }
            TextOp::Command(EditorCommand::FindPrevious) => {
                self.step(document, false);
            }
            TextOp::Find(edit) => match edit {
                FindEdit::Query(query) => self.query = query,
                FindEdit::Replacement(replacement) => self.replacement = replacement,
                FindEdit::CaseSensitive(on) => self.case_sensitive = on,
                FindEdit::WholeWord(on) => self.whole_word = on,
                FindEdit::Regex(on) => self.regex = on,
                FindEdit::ReplaceOne => {
                    self.replace_one(document);
                }
                FindEdit::ReplaceAll => {
                    self.replace_all(document);
                }
            },
            op => document.apply_with(op, effects),
        }
        if self.open {
            self.refresh(document);
        }
    }

    /// Selects the next or previous match from the primary selection, wrapping.
    pub(crate) fn step(&mut self, document: &mut TextDocument, forward: bool) -> bool {
        self.refresh(document);
        let current = document.primary().range();
        let target = if forward {
            self.matches
                .iter()
                .find(|range| range.start >= current.end && **range != current)
                .or(self.matches.first())
        } else {
            self.matches
                .iter()
                .rev()
                .find(|range| range.end <= current.start && **range != current)
                .or(self.matches.last())
        };
        match target.cloned() {
            Some(range) => {
                document.set_selection(range.start, range.end);
                true
            }
            None => false,
        }
    }

    /// Replaces the selected match and moves on; selects the next match first
    /// when the selection is not one.
    pub(crate) fn replace_one(&mut self, document: &mut TextDocument) -> bool {
        self.refresh(document);
        let current = document.primary().range();
        if !self.matches.contains(&current) {
            return self.step(document, true);
        }
        let changed = document.replace_range(current, &self.replacement);
        self.step(document, true);
        changed
    }

    pub(crate) fn replace_all(&mut self, document: &mut TextDocument) -> bool {
        self.refresh(document);
        let edits = self
            .matches
            .iter()
            .map(|range| (range.clone(), self.replacement.clone()))
            .collect();
        document.replace_ranges(edits)
    }
}

/// How a code editor or text area looks and behaves. The default is an editable
/// editor named "Editor" (in English) with line numbers, 14 px text, bracket
/// matching and auto-close, and without highlighting, find bar or diagnostics.
#[cfg(feature = "std")]
pub struct CodeEditorOptions<'a> {
    /// Accessible name. Empty (the default) is the built-in name, `Editor` in
    /// English.
    pub label: String,
    /// The editor's style. The text area takes its padding, corner radius,
    /// background and base direction. A code editor puts the rest of it (width,
    /// height, margins and so on, with no padding, radius or background and a gap
    /// of 6) on the frame around the text area and the find bar; a text area
    /// declared with [`Ui::text_area`](crate::Ui::text_area) has no frame, so it
    /// ignores the rest: it is full width, has a flex grow and shrink of 1 and is
    /// never lower than two lines, as a code editor with an automatic height is
    /// not either. A `height` in pixels is also
    /// the viewport height the view assumes until the editor has been laid out,
    /// and 800 logical pixels are assumed for any other `height`. The default is
    /// full width, 320 logical pixels high, padding 8 and radius 8.
    pub style: Style,
    /// The text size in logical pixels, 14 by default. It is limited to 6 through
    /// 96, and a value that is not finite counts as 14.
    pub font_size: f32,
    /// Whether a gutter shows the line numbers.
    pub line_numbers: bool,
    /// Selection, copy, search and navigation still work.
    pub read_only: bool,
    /// The view only has `&self`, so the highlighter lives in a `RefCell` the
    /// application owns; the editor borrows it while it declares.
    pub highlighter: Option<&'a RefCell<dyn Highlighter + 'a>>,
    /// Enables the find bar and match highlighting. The application applies
    /// the bar's messages with `FindState::apply`.
    pub find: Option<&'a FindState>,
    /// The problems to mark, which the application computed: each is underlined in
    /// the text, marked in the gutter, and its message shown when the pointer rests
    /// on it.
    pub diagnostics: &'a [Diagnostic],
    /// Typing an opening bracket or quote inserts its partner.
    pub auto_close: bool,
    /// Marks the bracket at the caret and its partner.
    pub match_brackets: bool,
}

#[cfg(feature = "std")]
impl Default for CodeEditorOptions<'_> {
    fn default() -> Self {
        Self {
            label: String::new(),
            style: Style::default()
                .width(Length::Percent(1.0))
                .height(Length::Px(320.0))
                .padding(8.0)
                .radius(8.0),
            font_size: 14.0,
            line_numbers: true,
            read_only: false,
            highlighter: None,
            find: None,
            diagnostics: &[],
            auto_close: true,
            match_brackets: true,
        }
    }
}

/// How far a click selects, as [`TextOp::Pointer`] carries it. The editor
/// sends `Word` for a double click and `Line` for a triple one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Granularity {
    /// Puts the caret at the point, or with `select` extends the primary
    /// selection from its anchor to the point.
    Char,
    /// Selects the word at the point, as `TextDocument::word_at` finds it.
    Word,
    /// Selects the whole line the point is on, its line ending included
    /// when it has one.
    Line,
}

/// One edit to a text area's document, as a message carries it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum TextOp {
    /// Replace every selection with this text. A caret just gets the text inserted. Line breaks in it become `\n`.
    Insert(String),
    /// Typing with auto-close: an opening bracket or quote also inserts its partner (or wraps the selection), and typing a closer that is already there steps over it. Other text is inserted as `Insert` does.
    InsertPaired(String),
    /// Replace every selection with pasted text, as `Insert` does, and never pair a bracket or a quote, which `InsertPaired` does for one that is typed: pasting a single `"` inserts one.
    Paste(String),
    /// Delete backward: the selection, or the grapheme before each caret.
    Backspace {
        /// Delete back to where `Motion::WordLeft` stops instead of one grapheme.
        word: bool,
    },
    /// Backspace that also removes an empty pair (auto-close).
    BackspacePaired,
    /// Delete forward: the selection, or the grapheme after each caret.
    Delete {
        /// Delete forward to where `Motion::WordRight` stops instead of one grapheme.
        word: bool,
    },
    /// Break the line, keeping its indentation and adding one indentation unit after an opening bracket.
    Newline,
    /// Tab: indent the lines of a selection that spans lines, or else replace each selection with spaces up to the next multiple of the indentation unit's width (a tab for a unit of `"\t"`).
    Indent,
    /// Shift+Tab: remove a leading tab, or up to one indentation unit's width of leading spaces, from the lines the selections cover.
    Outdent,
    /// Move every cursor.
    Move {
        /// Where to move to.
        motion: Motion,
        /// Keep each selection's anchor in place, so that the selection grows or shrinks, instead of collapsing it to a caret.
        select: bool,
    },
    /// A press or drag of the pointer in the text.
    Pointer {
        /// The line under the pointer, counted from zero. A line past the last counts as the last.
        line: usize,
        /// The byte column in that line. A column past the end of the line counts as the end of it, and one inside a char as the start of that char.
        byte: usize,
        /// With `Granularity::Char`, select from the primary selection's anchor to the pointer, as a drag or Shift+click does. Word and line selections ignore it.
        select: bool,
        /// What the press selects: a caret, a word, or a whole line with its line ending.
        granularity: Granularity,
        /// Alt+click: keep the other selections and add this one as the primary selection, merging any that overlap. Without it, the selection replaces them all.
        add: bool,
    },
    /// Select the whole text.
    SelectAll,
    /// Keep only the primary selection.
    CollapseSelections,
    /// Undo the latest edit step.
    Undo,
    /// Redo the edit step last undone.
    Redo,
    /// Copy or cut the selected text, or the whole line of every caret when nothing is selected; `TextDocument::apply_with` puts it on the clipboard.
    Clipboard {
        /// Remove the selection after copying it, or the line of each caret when nothing is selected.
        cut: bool,
    },
    /// An editor command, such as a find step or adding a cursor.
    Command(EditorCommand),
    /// An edit of the find bar; `FindState::apply` handles it.
    Find(FindEdit),
}

/// What the find bar of a code editor sends when the user changes it. Search
/// steps and closing the bar travel as `EditorCommand`s.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum FindEdit {
    /// The query text of the find bar changed.
    Query(String),
    /// The replacement text changed.
    Replacement(String),
    /// The case-sensitive toggle changed to this value.
    CaseSensitive(bool),
    /// The whole-word toggle changed to this value.
    WholeWord(bool),
    /// The regular-expression toggle changed to this value.
    Regex(bool),
    /// Replace the selected match and move on to the next. When the selection is not a match, it only selects the next one.
    ReplaceOne,
    /// Replace every match.
    ReplaceAll,
}

impl TextOp {
    /// Whether the op can change the text, a cut aside. A read-only editor drops
    /// these, turns a cut into a copy, and keeps the ones that move, select, copy
    /// or search.
    #[cfg_attr(
        not(feature = "std"),
        allow(dead_code, reason = "used only with the `std` feature")
    )]
    pub(crate) fn is_edit(&self) -> bool {
        // No `_` arm: a new op does not compile until it is classified here.
        match self {
            Self::Insert(_)
            | Self::InsertPaired(_)
            | Self::Paste(_)
            | Self::Backspace { .. }
            | Self::BackspacePaired
            | Self::Delete { .. }
            | Self::Newline
            | Self::Indent
            | Self::Outdent
            | Self::Undo
            | Self::Redo => true,
            Self::Move { .. }
            | Self::Pointer { .. }
            | Self::SelectAll
            | Self::CollapseSelections
            | Self::Clipboard { .. }
            | Self::Command(_) => false,
            Self::Find(edit) => match edit {
                FindEdit::ReplaceOne | FindEdit::ReplaceAll => true,
                FindEdit::Query(_)
                | FindEdit::Replacement(_)
                | FindEdit::CaseSensitive(_)
                | FindEdit::WholeWord(_)
                | FindEdit::Regex(_) => false,
            },
        }
    }
}

#[cfg(feature = "std")]
impl TextDocument {
    /// [`TextDocument::apply`] that also puts the text of a copy or cut on the
    /// clipboard, through `effects`, before applying it. A copy or cut is
    /// serviced in the batch that carries it, whether or not a view follows.
    pub fn apply_with<M: 'static>(&mut self, op: TextOp, effects: &mut crate::Effects<'_, M>) {
        if matches!(op, TextOp::Clipboard { .. }) {
            effects.copy(crate::Clip::text(self.copy_text()));
        }
        self.apply(op);
    }

    /// Applies one operation the way a code editor does. A [`TextOp::Insert`]
    /// only inserts: the editor sends [`TextOp::InsertPaired`] and
    /// [`TextOp::BackspacePaired`] in place of an insert and of a backspace by
    /// one grapheme when its `auto_close` option is set, and the find bar is
    /// [`FindState`]'s, so a [`TextOp::Find`] changes nothing here. A cut
    /// removes what [`cut`](Self::cut) does; the text a copy or cut puts on the
    /// clipboard is `copy_text()`, read before applying, which `apply_with`
    /// does.
    pub fn apply(&mut self, op: TextOp) {
        match op {
            TextOp::Move { motion, select } => self.move_cursors(motion, select),
            TextOp::Pointer {
                line,
                byte,
                select,
                granularity,
                add,
            } => {
                let offset = self.offset(line, byte);
                let (anchor, cursor) = match granularity {
                    Granularity::Char if select => (self.primary().anchor, offset),
                    Granularity::Char => (offset, offset),
                    Granularity::Word => {
                        let word = self.word_at(offset);
                        (word.start, word.end)
                    }
                    Granularity::Line => {
                        let range = self.line_range(line);
                        (range.start, range.end)
                    }
                };
                if add {
                    self.add_selection(anchor, cursor);
                } else {
                    self.set_selection(anchor, cursor);
                }
            }
            TextOp::SelectAll => self.select_all(),
            TextOp::CollapseSelections => self.collapse_selections(),
            TextOp::Clipboard { cut } => {
                if cut {
                    self.cut();
                }
            }
            TextOp::Command(command) => match command {
                EditorCommand::SelectNextOccurrence => {
                    self.select_next_occurrence();
                }
                EditorCommand::AddCursorAbove => {
                    self.add_cursor_vertically(false);
                }
                EditorCommand::AddCursorBelow => {
                    self.add_cursor_vertically(true);
                }
                // Search needs a find bar, and the rest is pointer or rich text.
                _ => {}
            },
            // The find bar's own edits belong to `FindState::apply`.
            TextOp::Find(_) => {}
            TextOp::Insert(text) => {
                self.insert(&text);
            }
            TextOp::Paste(text) => self.paste(&text),
            TextOp::InsertPaired(text) => {
                self.insert_paired(&text);
            }
            TextOp::Backspace { word } => {
                self.backspace(word);
            }
            TextOp::BackspacePaired => {
                self.backspace_paired();
            }
            TextOp::Delete { word } => {
                self.delete(word);
            }
            TextOp::Newline => {
                self.newline();
            }
            TextOp::Indent => {
                self.indent();
            }
            TextOp::Outdent => {
                self.outdent();
            }
            TextOp::Undo => {
                self.undo();
            }
            TextOp::Redo => {
                self.redo();
            }
        }
    }
}

/// One declared line: its text and the styled runs that paint it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AreaLine {
    pub text: String,
    pub spans: Vec<TextSpan>,
}

/// A selection clipped to the declared lines, as `(line, byte)` positions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AreaSelection {
    pub start: (usize, usize),
    pub end: (usize, usize),
    pub cursor: (usize, usize),
    pub primary: bool,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    not(feature = "std"),
    allow(dead_code, reason = "used only with the `std` feature")
)]
pub(crate) enum MarkKind {
    Match,
    CurrentMatch,
    Bracket,
    Diagnostic(Severity, String),
}

/// A decorated byte range of one declared line.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AreaMark {
    pub line: usize,
    pub from: usize,
    pub to: usize,
    pub kind: MarkKind,
}

/// Splits a char range into per-line marks inside the declared lines.
#[cfg(feature = "std")]
pub(crate) fn marks_for(
    document: &TextDocument,
    range: Range<usize>,
    kind: &MarkKind,
    lines: Range<usize>,
    out: &mut Vec<AreaMark>,
) {
    let (start, end) = (document.position(range.start), document.position(range.end));
    for line in start.0.max(lines.start)..=end.0.min(lines.end.saturating_sub(1)) {
        let from = if line == start.0 { start.1 } else { 0 };
        let to = if line == end.0 {
            end.1
        } else {
            document.line(line).len()
        };
        if to > from {
            out.push(AreaMark {
                line,
                from,
                to,
                kind: kind.clone(),
            });
        }
    }
}

/// Styled runs for a line: highlighter spans with the gaps filled in.
#[cfg_attr(
    not(feature = "std"),
    allow(dead_code, reason = "used only with the `std` feature")
)]
pub(crate) fn line_spans(text: &str, highlights: &[HighlightSpan]) -> Vec<TextSpan> {
    let mut spans = Vec::new();
    let mut at = 0;
    for highlight in highlights {
        let start = highlight.range.start.clamp(at, text.len());
        let end = highlight.range.end.clamp(start, text.len());
        if !text.is_char_boundary(start) || !text.is_char_boundary(end) || start == end {
            continue;
        }
        if start > at {
            spans.push(TextSpan::new(&text[at..start]));
        }
        spans.push(TextSpan {
            text: text[start..end].to_owned(),
            color: Some(highlight.color),
            weight: highlight.weight,
            italic: highlight.italic.then_some(true),
            family: None,
        });
        at = end;
    }
    if at < text.len() || spans.is_empty() {
        spans.push(TextSpan::new(&text[at..]));
    }
    spans
}
