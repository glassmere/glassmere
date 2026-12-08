//! Options, response and queued operations of the WYSIWYG rich text editor.
use crate::{BlockKind, Length, Mark, Marks, RichDocument, RichMotion, RichPosition, Style};
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use glassmere_scene::{Color, FontFamily, TextSpan};

/// Options of `Ui::rich_editor`: its accessible name, style, text size, and
/// whether it is read only and shows a toolbar.
#[derive(Clone, Debug, PartialEq)]
pub struct RichEditorOptions {
    /// Accessible name. Empty (the default) is the built-in name, `Rich text`
    /// in English.
    pub label: String,
    /// Style of the editor. Its padding, radius and background go to the text
    /// area; the rest applies to the box around the toolbar and the text,
    /// whose `gap` is replaced by 6. By default the editor is full width and
    /// 320 logical pixels high, with padding 12 and radius 8.
    pub style: Style,
    /// Body text size in logical pixels, clamped to 8 to 72; a value that is
    /// not finite becomes 16. Headings scale from it: level 1 by 1.8, level 2
    /// by 1.45 and any other level by 1.2.
    pub font_size: f32,
    /// Selection, copy and navigation still work. The editor drops the edits
    /// it would send, a cut acts as a copy, and the toolbar is not shown
    /// whatever `toolbar` says.
    pub read_only: bool,
    /// Show the formatting toolbar above the text. It is not shown while
    /// `read_only` is set.
    pub toolbar: bool,
}

impl Default for RichEditorOptions {
    fn default() -> Self {
        Self {
            label: String::new(),
            style: Style::default()
                .width(Length::Percent(1.0))
                .height(Length::Px(320.0))
                .padding(12.0)
                .radius(8.0),
            font_size: 16.0,
            read_only: false,
            toolbar: true,
        }
    }
}

/// What `Ui::rich_editor` reports back from a declaration. The application
/// owns the document, so it knows what changed: it is the one applying each
/// [`RichOp`] in `update`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct RichEditorResponse {
    /// Target of the link in [`RichDocument::marks`]: the link of the text
    /// before the cursor, or of the first selected character, or of a mark set
    /// for the next typing; `None` when that is not a link. For an "open
    /// link" affordance.
    pub link_at_cursor: Option<String>,
}

/// How far a click in a rich editor selects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RichGranularity {
    /// A click places the cursor, or with `select` extends the selection to
    /// it. Cursor keys that move by visual line use this too.
    Char,
    /// A double click selects the word under the pointer, as
    /// [`RichDocument::select_word`] does.
    Word,
    /// A triple click selects the whole block under the pointer.
    Block,
}

/// One edit to a rich editor's document, as a message carries it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum RichOp {
    /// Replaces the selection with the text. A line break starts a new block,
    /// unless the cursor is in a code block, which keeps line breaks inside
    /// it.
    Insert(String),
    /// Deletes the selection, or else the grapheme cluster before the cursor,
    /// or the word before it when `word` is set. At the start of a block, see
    /// `RichDocument::backspace`.
    Backspace {
        /// Delete a word rather than a character.
        word: bool,
    },
    /// Deletes the selection, or else the grapheme cluster after the cursor,
    /// or the word after it when `word` is set. At the end of a block it joins the
    /// next block.
    Delete {
        /// Delete a word rather than a character.
        word: bool,
    },
    /// Enter: splits the block at the cursor; see `RichDocument::newline` for
    /// lists, quotes and code blocks.
    Newline,
    /// Moves the cursor.
    Move {
        /// Where the cursor goes.
        motion: RichMotion,
        /// Extend the selection to the new position instead of collapsing it.
        select: bool,
    },
    /// A position resolved from the shaped text: clicks and visual-line moves.
    SetCursor {
        /// Where the cursor goes.
        position: RichPosition,
        /// Extend the selection to `position` instead of collapsing it there.
        select: bool,
        /// How much the click selects around `position`; for a word or a block
        /// `select` is not used.
        granularity: RichGranularity,
    },
    /// Selects the whole document.
    SelectAll,
    /// Reverts the last change.
    Undo,
    /// Reapplies the change that was last undone.
    Redo,
    /// A copy or cut of the selection. Applying it removes the selection when
    /// it is a cut and does nothing for a copy; the text for the clipboard
    /// comes from `RichDocument::apply_with`.
    Clipboard {
        /// True for a cut, false for a copy.
        cut: bool,
    },
    /// Switches a mark on or off for the selection, or for the text typed next
    /// when nothing is selected.
    Toggle(Mark),
    /// Sets the block kind of every selected block, from the toolbar. If they
    /// all have that kind already, they become paragraphs again.
    SetBlock(BlockKind),
}

impl RichOp {
    /// Whether the op changes the document. A read-only editor drops these; it
    /// turns a cut into a copy instead.
    pub(crate) fn is_edit(&self) -> bool {
        // No `_` arm: a new op does not compile until it is classified here.
        match self {
            Self::Insert(_)
            | Self::Backspace { .. }
            | Self::Delete { .. }
            | Self::Newline
            | Self::Undo
            | Self::Redo
            | Self::Toggle(_)
            | Self::SetBlock(_) => true,
            Self::Move { .. }
            | Self::SetCursor { .. }
            | Self::SelectAll
            | Self::Clipboard { .. } => false,
        }
    }
}

impl RichDocument {
    /// [`RichDocument::apply`] that also puts the text of a copy or cut on the
    /// clipboard, through `effects`, before applying it. A copy or cut is
    /// serviced in the batch that carries it, whether or not a view follows.
    pub fn apply_with<M: 'static>(&mut self, op: RichOp, effects: &mut crate::Effects<'_, M>) {
        if matches!(op, RichOp::Clipboard { .. }) {
            effects.copy(crate::Clip::text(self.selected_text()));
        }
        self.apply(op);
    }

    /// Applies one operation to the document. A cut removes the selection;
    /// the text a copy or cut puts on the clipboard is `selected_text()`,
    /// read before applying, which `apply_with` does.
    pub fn apply(&mut self, op: RichOp) {
        match op {
            RichOp::Move { motion, select } => self.move_cursor(motion, select),
            RichOp::SetCursor {
                position,
                select,
                granularity,
            } => match granularity {
                RichGranularity::Char => self.set_cursor(position, select),
                RichGranularity::Word => self.select_word(position),
                RichGranularity::Block => self.select_block(position.block),
            },
            RichOp::SelectAll => self.select_all(),
            RichOp::Clipboard { cut } => {
                if cut {
                    self.cut();
                }
            }
            RichOp::Insert(text) => self.insert_text(&text),
            RichOp::Backspace { word } => self.backspace(word),
            RichOp::Delete { word } => self.delete(word),
            RichOp::Newline => self.newline(),
            RichOp::Undo => {
                self.undo();
            }
            RichOp::Redo => {
                self.redo();
            }
            RichOp::Toggle(mark) => self.toggle_mark(mark),
            RichOp::SetBlock(kind) => self.set_block_kind(kind),
        }
    }
}

/// A decorated byte range of a block: rules and inline code backgrounds.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RichRule {
    pub range: Range<usize>,
    pub underline: bool,
    pub strikethrough: bool,
    pub code: bool,
    pub link: bool,
}

/// One declared block, ready to shape and paint.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RichBlockView {
    pub kind: BlockKind,
    /// Position in a numbered list, from one.
    pub number: usize,
    pub text: String,
    pub spans: Vec<TextSpan>,
    pub rules: Vec<RichRule>,
}

impl RichBlockView {
    pub(crate) fn font_scale(kind: BlockKind) -> f32 {
        match kind {
            BlockKind::Heading(1) => 1.8,
            BlockKind::Heading(2) => 1.45,
            BlockKind::Heading(_) => 1.2,
            _ => 1.0,
        }
    }

    pub(crate) fn indent(kind: BlockKind) -> f32 {
        match kind {
            BlockKind::Bullet | BlockKind::Numbered => 28.0,
            BlockKind::Quote => 16.0,
            BlockKind::Code => 10.0,
            _ => 0.0,
        }
    }
}

pub(crate) fn views(document: &RichDocument, link: Color) -> Vec<RichBlockView> {
    let mut number = 0;
    document
        .blocks()
        .iter()
        .map(|block| {
            number = if block.kind == BlockKind::Numbered {
                number + 1
            } else {
                0
            };
            let mut at = 0;
            let mut rules = Vec::new();
            let spans = block
                .runs
                .iter()
                .map(|run| {
                    let Marks {
                        bold,
                        italic,
                        underline,
                        strikethrough,
                        code,
                        link: target,
                    } = &run.marks;
                    let range = at..at + run.text.len();
                    at = range.end;
                    if *underline || *strikethrough || *code || target.is_some() {
                        rules.push(RichRule {
                            range,
                            underline: *underline,
                            strikethrough: *strikethrough,
                            code: *code,
                            link: target.is_some(),
                        });
                    }
                    TextSpan {
                        text: run.text.clone(),
                        color: target.is_some().then_some(link),
                        weight: bold.then_some(700),
                        italic: italic.then_some(true),
                        family: code.then_some(FontFamily::Monospace),
                    }
                })
                .collect();
            RichBlockView {
                kind: block.kind,
                number,
                text: block.text(),
                spans,
                rules,
            }
        })
        .collect()
}
