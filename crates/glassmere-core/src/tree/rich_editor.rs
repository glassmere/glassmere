//! The rich editor's side of the tree: shaping and stacking the blocks the
//! application declares, turning pointer, key and text input into `RichOp`s
//! for the application's document, painting, and the text assistive
//! technology reads. The tree keeps only view state (layouts, caret,
//! affinity, composition); the document stays with the application.

use super::rich_text::{line_boxes, selection_boxes};
use super::text_area_input::{drag_from, insert_span};
use super::*;
use crate::editor::word_around;
use crate::rich_editor::{RichBlockView, RichGranularity, RichOp};
use crate::{BlockKind, EditorCommand, Mark, RichMotion, RichPosition, TextEdit, TextMove};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::OnceCell;
use glassmere_scene::{Affinity, FontFamily, TextGeometry};

/// Space between blocks; list items sit closer together.
fn gap(above: BlockKind, below: BlockKind) -> f32 {
    let list = |kind| matches!(kind, BlockKind::Bullet | BlockKind::Numbered);
    if list(above) && list(below) {
        4.0
    } else {
        10.0
    }
}

/// What a screen reader reads of one block, as `editor_text::build` makes it
/// for the block alone: numbered 0, with its top left corner at the origin and
/// no line break after it. `None` when the geometry does not cover the text,
/// which `build` reports the same way.
type Reading = Option<Box<[crate::EditorLine]>>;

/// One declared block as it was shaped, and where it sits in the editor.
struct BlockLayout {
    view: RichBlockView,
    /// Byte offset where preedit text was spliced in, and its length.
    preedit: Option<(usize, usize)>,
    geometry: TextGeometry,
    /// Top of the block in content coordinates.
    y: f32,
    height: f32,
    /// Space reserved for the list marker, quote bar or code padding.
    indent: f32,
    /// Where the text starts: after the indent, which is on the right in
    /// right-to-left blocks.
    left: f32,
    /// The reading of this block, made by the first `rich_editor_text` after
    /// the layout was built and kept for the life of the layout. It is a
    /// function of the text of `view.spans` and of `geometry`, and nothing
    /// changes either once the layout is built: `prepare_rich_editors` only
    /// moves a layout (`y`, `left`) and puts a view with equal spans in place
    /// of `view`. Whoever makes a layout reshape in place must empty this
    /// cell. What depends on where the block is (its paragraph number, the
    /// line break after it, its place in the window, the selection) is put on
    /// at every read and never stored here.
    reading: OnceCell<Reading>,
}

impl BlockLayout {
    /// Spliced preedit text shifts everything after it.
    fn shifted(&self, byte: usize) -> usize {
        match self.preedit {
            Some((at, len)) if byte > at => byte + len,
            _ => byte,
        }
    }
}

/// Retained shaping and view state; the document stays with the app.
#[derive(Default)]
pub(super) struct RichEditorState {
    layouts: Vec<BlockLayout>,
    width: f32,
    font_size: f32,
    /// The style the layouts were shaped with, which `block_style` reads.
    style: Option<TextStyle>,
    preedit: Option<String>,
    /// Absolute caret rectangle, for the IME and paging.
    caret: Option<Rect>,
    cursor: Option<RichPosition>,
    last_click: Option<press_count::Press>,
    /// A double or triple press waits for the frame that shows what it took.
    taking: bool,
    /// The word or block that press took, which a drag extends from.
    taken: Option<(RichPosition, RichPosition)>,
    /// Column that consecutive vertical moves return to, in content pixels.
    goal_x: Option<f32>,
    /// Which neighbour the caret belongs to, at direction boundaries and
    /// between wrapped lines. It follows the cursor; the document only knows
    /// offsets.
    affinity: Affinity,
    pending_affinity: Option<Affinity>,
    /// Where the moves queued since the last frame lead, so that a visual
    /// move queued after them starts there and not at the last shaped cursor.
    pending: Option<RichPosition>,
    /// Where a drag put the caret since the last frame. That is under the
    /// pointer, or at the edge the pointer is past, which scrolls by the
    /// clock, so nothing else scrolls to it.
    dragged: Option<RichPosition>,
    /// How many readings were made, for the tests.
    #[cfg(test)]
    fills: core::cell::Cell<usize>,
}

impl RichEditorState {
    /// Forgets the text being composed; whether there was any.
    pub(super) fn drop_preedit(&mut self) -> bool {
        self.preedit.take().is_some()
    }

    /// Records what a double or triple click took, once the document has it.
    fn note_taken(&mut self, anchor: RichPosition, cursor: RichPosition, queued: bool) {
        if self.taking && !queued {
            self.taking = false;
            self.taken = Some((anchor.min(cursor), anchor.max(cursor)));
        }
    }

    /// Finds the caret in the stacked blocks, scrolls it into view when the cursor
    /// moved or text is being composed, and publishes the scroll range for content
    /// `y` tall. Whether anything that shows has changed.
    fn place_caret(
        &mut self,
        scroll: &mut ScrollState,
        cursor: RichPosition,
        area: Rect,
        y: f32,
        queued: bool,
        zoom: f32,
    ) -> bool {
        let mut changed = false;
        let maximum = (y - area.height).max(0.0);
        changed |= scroll.maximum != maximum;
        scroll.maximum = maximum;
        // A press can ask for the other side of the offset the cursor is at.
        if self.cursor != Some(cursor) || (!queued && self.pending_affinity.is_some()) {
            self.affinity = self.pending_affinity.take().unwrap_or_default();
        }
        let affinity = self.affinity;
        let caret = self.layouts.get(cursor.block).map(|layout| {
            let caret = match layout.preedit {
                Some((_, len)) => layout.geometry.caret(cursor.offset + len),
                None => layout.geometry.caret_at(cursor.offset, affinity),
            };
            (layout.y + caret.y, caret.height, layout.left + caret.x)
        });
        let dragged = self.dragged == Some(cursor);
        if !queued {
            self.dragged = None;
        }
        if let Some((top, height, _)) = caret
            && ((self.cursor != Some(cursor) && !dragged) || self.preedit.is_some())
        {
            let offset = scroll.offset.min(top).max(top + height - area.height);
            changed |= offset != scroll.offset;
            scroll.offset = offset;
        }
        scroll.offset = scroll.offset.clamp(0.0, maximum);
        self.caret = caret.map(|(top, height, x)| Rect {
            x: area.x + x,
            y: area.y + top - scroll.offset,
            width: 2.0 * zoom,
            height,
        });
        self.cursor = Some(cursor);
        changed
    }
}

impl RichEditorState {
    /// The cursor a visual move starts from, with its affinity: where the
    /// queued moves lead, or else the one the last frame shaped.
    fn origin(&self, shaped: RichPosition) -> (RichPosition, Affinity) {
        match self.pending {
            Some(position) => (position, self.pending_affinity.unwrap_or_default()),
            None => (shaped, self.affinity),
        }
    }
}

/// The editor's text style, aligned the way its paragraphs read: a forced
/// base direction wins over the direction of the window.
fn editor_style(node: &Node) -> TextStyle {
    let mut style = node.text_style();
    style.rtl = style.base.unwrap_or(style.rtl);
    style
}

/// Whether a block of `kind` is laid out from the right. Code reads left to
/// right whatever the UI direction is, unless a direction was forced.
fn mirrored(base: &TextStyle, kind: BlockKind) -> bool {
    base.rtl && (kind != BlockKind::Code || base.base.is_some())
}

fn block_style(base: &TextStyle, kind: BlockKind, font_size: f32) -> TextStyle {
    TextStyle {
        base: base.base,
        font_size: font_size * RichBlockView::font_scale(kind),
        family: if kind == BlockKind::Code {
            FontFamily::Monospace
        } else {
            base.family.clone()
        },
        weight: if matches!(kind, BlockKind::Heading(_)) {
            700
        } else {
            400
        },
        italic: false,
        wrap: TextWrap::Word,
        rtl: mirrored(base, kind),
        align: base.align,
        line_height: base.line_height,
        letter_spacing: base.letter_spacing,
    }
}

/// How many layouts at the start and at the end of `old` carry over to `blocks`,
/// when `composing` is the block whose text is being composed.
fn carried_run(
    old: &[BlockLayout],
    blocks: &[RichBlockView],
    same_frame: bool,
    composing: Option<usize>,
) -> (usize, usize) {
    // What shapes a block is its kind and spans; the number and the
    // rules are only painted, and come from the declared view again.
    let fits = |layout: &BlockLayout, index: usize, view: &RichBlockView| {
        same_frame
            && layout.preedit.is_none()
            && composing != Some(index)
            && layout.view.kind == view.kind
            && layout.view.spans == view.spans
    };
    // An edit touches one run of blocks, so the layouts before it and
    // after it carry over even when blocks were inserted or removed.
    let prefix = old
        .iter()
        .zip(blocks)
        .enumerate()
        .take_while(|(index, (layout, view))| fits(layout, *index, view))
        .count();
    let suffix = (0..old.len().min(blocks.len()) - prefix)
        .take_while(|back| {
            let (was, now) = (old.len() - 1 - back, blocks.len() - 1 - back);
            fits(&old[was], now, &blocks[now])
        })
        .count();
    (prefix, suffix)
}

impl Context {
    pub(super) fn focused_rich(&self) -> Option<NodeId> {
        self.focus.current.filter(|id| {
            self.nodes
                .get(id)
                .is_some_and(|node| node.kind == Kind::RichEditor && node.enabled)
        })
    }

    pub(super) fn rich_accepts_text(&self) -> bool {
        self.focused_rich().is_some_and(|id| {
            matches!(
                self.nodes[&id].control,
                Control::RichEditor {
                    read_only: false,
                    ..
                }
            )
        })
    }

    pub(super) fn rich_composing(&self) -> bool {
        self.focused_rich()
            .and_then(|id| self.nodes[&id].rich_editor.as_ref())
            .is_some_and(|state| state.preedit.is_some())
    }

    pub(super) fn rich_caret(&self) -> Option<Rect> {
        let node = &self.nodes[&self.focused_rich()?];
        Some(node.rich_editor.as_ref()?.caret?.intersect(node.clip))
    }

    /// Queues an operation for the application's document, and updates the
    /// view state that depends on what was queued: the pending affinity
    /// and cursor, and the goal column.
    pub(super) fn rich_op(&mut self, id: NodeId, op: RichOp) {
        if let Some(node) = self.nodes.get_mut(&id)
            && let Some(state) = node.rich_editor.as_mut()
        {
            // An edit brings the caret into view, also one that leaves it
            // where it was, as a forward delete does.
            if op.is_edit()
                && !matches!(
                    node.control,
                    Control::RichEditor {
                        read_only: true,
                        ..
                    }
                )
            {
                state.cursor = None;
            }
            // A move to a place shaped here keeps the column it was given.
            if !matches!(op, RichOp::SetCursor { .. }) {
                state.goal_x = None;
            }
            state.dragged = None;
            state.pending_affinity = match op {
                // Typed text keeps the caret with the character just entered.
                RichOp::Insert(_) => Some(Affinity::Upstream),
                RichOp::SetCursor { .. } => state.pending_affinity,
                _ => None,
            };
            // Any other operation leaves the cursor where only the document knows.
            state.pending = match op {
                RichOp::SetCursor {
                    position,
                    granularity: RichGranularity::Char,
                    ..
                } => Some(position),
                _ => None,
            };
        }
        match self.dispatch.updates.get_mut(&id) {
            Some(ControlUpdate::RichOps(ops)) => ops.push(op),
            _ => {
                self.queue_update(id, ControlUpdate::RichOps(vec![op]));
            }
        }
        self.invalidate_paint(id);
    }

    /// The document position under a window point.
    fn rich_position(&self, id: NodeId, point: Point) -> Option<(RichPosition, Affinity)> {
        let node = self.nodes.get(&id)?;
        let state = node.rich_editor.as_ref()?;
        let content = node.content_box();
        let y = point.y - content.y + node.scroll.offset;
        let block = state
            .layouts
            .iter()
            .position(|layout| y < layout.y + layout.height + 5.0)
            .unwrap_or(state.layouts.len().checked_sub(1)?);
        let layout = &state.layouts[block];
        let (mut offset, affinity) = layout.geometry.hit_affinity(Point {
            x: point.x - content.x - layout.left,
            y: (y - layout.y).clamp(0.0, (layout.height - 1.0).max(0.0)),
        });
        if let Some((at, len)) = layout.preedit
            && offset > at
        {
            offset = offset.saturating_sub(len).max(at);
        }
        Some((
            RichPosition {
                block,
                offset: offset.min(layout.view.text.len()),
            },
            affinity,
        ))
    }

    /// Extends the selection of a held pointer to a point, taken at the edge
    /// of the text when it is outside.
    pub(super) fn rich_drag(&mut self, id: NodeId, point: Point) -> Option<bool> {
        let point = self.clamp_to_viewport(id, point)?;
        let (position, affinity) = self.rich_position(id, point)?;
        let state = self.nodes.get(&id)?.rich_editor.as_ref()?;
        if state.taking {
            return Some(true);
        }
        let cursor = |position, select| RichOp::SetCursor {
            position,
            select,
            granularity: RichGranularity::Char,
        };
        let head = if let Some(taken) = state.taken {
            let (anchor, head) = drag_from(taken, position);
            self.rich_op(id, cursor(anchor, false));
            head
        } else {
            position
        };
        self.set_rich_affinity(id, affinity);
        self.rich_op(id, cursor(head, true));
        self.nodes.get_mut(&id)?.rich_editor.as_mut()?.dragged = Some(head);
        Some(true)
    }

    fn set_rich_affinity(&mut self, id: NodeId, affinity: Affinity) {
        if let Some(state) = self
            .nodes
            .get_mut(&id)
            .and_then(|node| node.rich_editor.as_mut())
        {
            state.pending_affinity = Some(affinity);
        }
    }

    /// A visual Left or Right inside a block that contains right-to-left
    /// text. `None` leaves the move to the document's logical motions.
    fn rich_horizontal(
        &mut self,
        id: NodeId,
        right: bool,
        select: bool,
        word: bool,
    ) -> Option<RichOp> {
        if self.config.caret_movement != crate::CaretMovement::Visual {
            return None;
        }
        let node = self.nodes.get(&id)?;
        let Control::RichEditor { anchor, cursor, .. } = node.control else {
            return None;
        };
        let state = node.rich_editor.as_ref()?;
        let selected = state.pending.is_none() && anchor != cursor;
        let (start, end) = (anchor.min(cursor), anchor.max(cursor));
        let (cursor, from) = state.origin(cursor);
        let layout = state.layouts.get(cursor.block)?;
        if layout.preedit.is_some() || !layout.geometry.clusters.iter().any(|cluster| cluster.rtl) {
            return None;
        }
        let rtl_line = layout
            .geometry
            .line_at(cursor.offset, from)
            .is_some_and(|line| line.rtl);
        let logical = |forward: bool, word: bool| RichOp::Move {
            motion: match (forward, word) {
                (true, false) => RichMotion::Right,
                (false, false) => RichMotion::Left,
                (true, true) => RichMotion::WordRight,
                (false, true) => RichMotion::WordLeft,
            },
            select,
        };
        // A selection collapses to its edge on the side of the arrow.
        if selected && !select && !word {
            let x = |offset| layout.geometry.caret_at(offset, Affinity::Downstream).x;
            let flipped = if start.block == end.block {
                x(start.offset) > x(end.offset)
            } else {
                rtl_line
            };
            return Some(logical(right != flipped, false));
        }
        let Some((offset, affinity)) = layout.geometry.visual_step(cursor.offset, from, right)
        else {
            // Leaving the visual line: its right end is the logical end only when LTR.
            return Some(logical(right != rtl_line, word));
        };
        if word {
            let forward = offset > cursor.offset || (offset == cursor.offset && right != rtl_line);
            return Some(logical(forward, true));
        }
        self.set_rich_affinity(id, affinity);
        // As the logical motion does, this ends a run of vertical moves.
        if let Some(state) = self
            .nodes
            .get_mut(&id)
            .and_then(|node| node.rich_editor.as_mut())
        {
            state.goal_x = None;
        }
        Some(RichOp::SetCursor {
            position: RichPosition {
                block: cursor.block,
                offset,
            },
            select,
            granularity: RichGranularity::Char,
        })
    }

    /// Where a visual-line key takes the cursor, from the shaped text.
    fn rich_visual(&mut self, id: NodeId, key: Key) -> Option<RichPosition> {
        let node = self.nodes.get(&id)?;
        let Control::RichEditor { cursor, .. } = node.control else {
            return None;
        };
        let state = node.rich_editor.as_ref()?;
        let (cursor, from) = state.origin(cursor);
        let layout = state.layouts.get(cursor.block)?;
        let caret = layout.geometry.caret_at(cursor.offset, from);
        let x = state.goal_x.unwrap_or(caret.x + layout.left);
        let page = node.content_box().height;
        let in_block = |block: usize, x: f32, y: f32| {
            let layout = &state.layouts[block];
            let (offset, affinity) = layout.geometry.hit_affinity(Point {
                x: x - layout.left,
                y,
            });
            (
                RichPosition {
                    block,
                    offset: offset.min(layout.view.text.len()),
                },
                affinity,
            )
        };
        // Logical start and end of the visual line; the end keeps an upstream
        // affinity, so the caret stays on this line when the text wraps.
        let edge = |end: bool| {
            let (offset, affinity) = layout.geometry.line_edge(cursor.offset, from, end);
            (
                RichPosition {
                    block: cursor.block,
                    offset,
                },
                affinity,
            )
        };
        let (target, affinity) = match key {
            Key::Home => edge(false),
            Key::End => edge(true),
            Key::ArrowUp if caret.y > 0.5 => in_block(cursor.block, x, caret.y - 1.0),
            Key::ArrowUp if cursor.block > 0 => {
                let above = state.layouts[cursor.block - 1].height;
                in_block(cursor.block - 1, x, above - 1.0)
            }
            Key::ArrowUp => (RichPosition::default(), Affinity::Downstream),
            Key::ArrowDown if caret.y + caret.height < layout.geometry.size.height - 0.5 => {
                in_block(cursor.block, x, caret.y + caret.height + 1.0)
            }
            Key::ArrowDown if cursor.block + 1 < state.layouts.len() => {
                in_block(cursor.block + 1, x, 1.0)
            }
            Key::ArrowDown => (
                RichPosition {
                    block: cursor.block,
                    offset: layout.view.text.len(),
                },
                Affinity::Upstream,
            ),
            Key::PageUp | Key::PageDown => {
                let delta = if key == Key::PageUp { -page } else { page };
                let origin = node.content_box();
                // The caret's middle on screen, from the cursor: the last
                // frame's caret rectangle is not where queued moves lead.
                let middle =
                    origin.y + layout.y + caret.y + caret.height / 2.0 - node.scroll.offset;
                self.rich_position(
                    id,
                    Point {
                        x: origin.x + x,
                        y: middle + delta,
                    },
                )?
            }
            _ => return None,
        };
        if matches!(
            key,
            Key::ArrowUp | Key::ArrowDown | Key::PageUp | Key::PageDown
        ) && let Some(state) = self
            .nodes
            .get_mut(&id)
            .and_then(|node| node.rich_editor.as_mut())
        {
            state.goal_x = Some(x);
        }
        self.set_rich_affinity(id, affinity);
        Some(target)
    }

    pub(super) fn rich_editor_event(&mut self, event: &Event) -> Option<bool> {
        match event {
            Event::PointerDown { .. } => self.rich_pointer_down(event.extends_selection()),
            Event::PointerMoved {
                position: point, ..
            } => {
                let id = self.pointer.captured?;
                if self.nodes.get(&id)?.kind != Kind::RichEditor {
                    return None;
                }
                self.pointer.position = Some(*point);
                self.rich_drag(id, *point)
            }
            Event::Editor(command) => {
                let id = self.editor_area()?;
                if self.nodes.get(&id)?.kind != Kind::RichEditor {
                    return None;
                }
                let mark = match command {
                    EditorCommand::ToggleBold => Mark::Bold,
                    EditorCommand::ToggleItalic => Mark::Italic,
                    EditorCommand::ToggleUnderline => Mark::Underline,
                    EditorCommand::ToggleStrikethrough => Mark::Strikethrough,
                    EditorCommand::ToggleCode => Mark::Code,
                    // Search and cursor commands belong to the code editor.
                    _ => return Some(false),
                };
                self.rich_op(id, RichOp::Toggle(mark));
                Some(true)
            }
            Event::Text(edit) => {
                let id = self.focused_rich()?;
                Some(self.rich_text_edit(id, edit))
            }
            Event::KeyDown { key, modifiers, .. } => self.rich_key_down(*key, modifiers.shift),
            _ => None,
        }
    }

    /// A press in a rich editor: it takes focus and the pointer, and a second or
    /// third click in the same place selects the word or the block.
    fn rich_pointer_down(&mut self, select: bool) -> Option<bool> {
        if self.census.rich_editor_count == 0 {
            return None;
        }
        let point = self.pointer.position?;
        let id = self.hit_test(point)?;
        let node = self.nodes.get(&id)?;
        if node.kind != Kind::RichEditor || !node.enabled {
            return None;
        }
        let (mut position, affinity) = self.rich_position(id, point)?;
        self.set_rich_affinity(id, affinity);
        let now = self.now;
        let state = self.nodes.get_mut(&id)?.rich_editor.as_mut()?;
        let count = press_count::next(state.last_click, now, point, Some(id));
        state.last_click = Some(press_count::Press {
            when: now,
            point,
            node: Some(id),
            count,
        });
        // With Shift the press extends the selection whatever its count.
        let count = if select { 1 } else { count };
        state.taking = count > 1;
        state.taken = None;
        state.goal_x = None;
        if count == 2
            && let Some(layout) = state.layouts.get(position.block)
        {
            // The word of the letter that was hit, not the one that ends at
            // the side of it the caret is on.
            let before = affinity == Affinity::Upstream;
            position.offset = word_around(&layout.view.text, position.offset, before).end;
        }
        self.focus_in_place(id);
        self.pointer.captured = Some(id);
        self.rich_op(
            id,
            RichOp::SetCursor {
                position,
                select,
                granularity: match count {
                    2 => RichGranularity::Word,
                    3 => RichGranularity::Block,
                    _ => RichGranularity::Char,
                },
            },
        );
        Some(true)
    }

    /// A key pressed while a rich editor has focus: a motion, a deletion or a new
    /// block.
    fn rich_key_down(&mut self, key: Key, shift: bool) -> Option<bool> {
        let id = self.focused_rich()?;
        let read_only = matches!(
            self.nodes[&id].control,
            Control::RichEditor {
                read_only: true,
                ..
            }
        );
        let motion = |motion| RichOp::Move {
            motion,
            select: shift,
        };
        if matches!(key, Key::ArrowLeft | Key::ArrowRight)
            && let Some(op) = self.rich_horizontal(id, key == Key::ArrowRight, shift, false)
        {
            self.rich_op(id, op);
            return Some(true);
        }
        let op = match key {
            Key::ArrowLeft => motion(RichMotion::Left),
            Key::ArrowRight => motion(RichMotion::Right),
            Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End | Key::PageUp | Key::PageDown => {
                RichOp::SetCursor {
                    position: self.rich_visual(id, key)?,
                    select: shift,
                    granularity: RichGranularity::Char,
                }
            }
            Key::Backspace => RichOp::Backspace { word: false },
            Key::Delete => RichOp::Delete { word: false },
            Key::Enter if !read_only => RichOp::Newline,
            _ => return None,
        };
        self.rich_op(id, op);
        Some(true)
    }

    fn rich_text_edit(&mut self, id: NodeId, edit: &TextEdit) -> bool {
        let preedit = |context: &mut Self, text: Option<String>| {
            if let Some(state) = context
                .nodes
                .get_mut(&id)
                .and_then(|node| node.rich_editor.as_mut())
            {
                state.preedit = text;
            }
            context.invalidate_paint(id);
        };
        let op = match edit {
            TextEdit::Insert(text) | TextEdit::Paste(text) => RichOp::Insert(text.clone()),
            TextEdit::Backspace { word } => RichOp::Backspace { word: *word },
            TextEdit::Delete { word } => RichOp::Delete { word: *word },
            TextEdit::Move {
                direction,
                select,
                word,
            } => {
                if matches!(direction, TextMove::Left | TextMove::Right)
                    && let Some(op) =
                        self.rich_horizontal(id, *direction == TextMove::Right, *select, *word)
                {
                    self.rich_op(id, op);
                    return true;
                }
                let motion = match (direction, word) {
                    (TextMove::Left, false) => RichMotion::Left,
                    (TextMove::Left, true) => RichMotion::WordLeft,
                    (TextMove::Right, false) => RichMotion::Right,
                    (TextMove::Right, true) => RichMotion::WordRight,
                    (TextMove::DocumentStart, _) => RichMotion::DocumentStart,
                    (TextMove::DocumentEnd, _) => RichMotion::DocumentEnd,
                    (TextMove::Start | TextMove::End, _) => {
                        let key = if *direction == TextMove::Start {
                            Key::Home
                        } else {
                            Key::End
                        };
                        let Some(position) = self.rich_visual(id, key) else {
                            return false;
                        };
                        self.rich_op(
                            id,
                            RichOp::SetCursor {
                                position,
                                select: *select,
                                granularity: RichGranularity::Char,
                            },
                        );
                        return true;
                    }
                };
                RichOp::Move {
                    motion,
                    select: *select,
                }
            }
            TextEdit::SelectAll => RichOp::SelectAll,
            TextEdit::Undo => RichOp::Undo,
            TextEdit::Redo => RichOp::Redo,
            TextEdit::Select { .. } => return false,
            TextEdit::Preedit { text, .. } => {
                preedit(self, (!text.is_empty()).then(|| text.clone()));
                return true;
            }
            TextEdit::Commit(text) => {
                preedit(self, None);
                RichOp::Insert(text.clone())
            }
            TextEdit::CancelComposition => {
                preedit(self, None);
                return true;
            }
        };
        self.rich_op(id, op);
        true
    }

    /// Shapes the blocks that changed at the content width, stacks all of
    /// them, keeps the caret in view and publishes the scroll range.
    // The first frame and a change of width shape every block, not just the
    // visible ones, so documents of thousands of paragraphs would need
    // per-block virtualization.
    pub(super) fn prepare_rich_editors(
        &mut self,
        ids: &[NodeId],
        measurer: &mut impl TextMeasurer,
    ) {
        for id in ids.iter().copied() {
            // Operations still queued have not reached the document.
            let queued = self.dispatch.updates.contains_key(&id);
            let node = live_mut(&mut self.nodes, id);
            let Control::RichEditor {
                blocks,
                anchor,
                cursor,
                font_size,
                ..
            } = &node.control
            else {
                continue;
            };
            let base = editor_style(node);
            let area = node.content_box();
            let mut state = node.rich_editor.take().unwrap_or_default();
            if !queued {
                state.pending = None;
            }
            let same_frame = state.width == area.width
                && state.font_size == *font_size
                && state.style.as_ref() == Some(&base);
            let old = core::mem::take(&mut state.layouts);
            let mut changed = !same_frame || old.len() != blocks.len();
            let composing = state.preedit.as_ref().map(|_| cursor.block);
            let (prefix, suffix) = carried_run(&old, blocks, same_frame, composing);
            let mut old: Vec<Option<BlockLayout>> = old.into_iter().map(Some).collect();
            let mut y = 0.0;
            for (index, view) in blocks.iter().enumerate() {
                let preedit = (index == cursor.block)
                    .then_some(state.preedit.as_ref())
                    .flatten();
                let carried = if index < prefix {
                    Some(index)
                } else if index >= blocks.len() - suffix {
                    Some(old.len() - (blocks.len() - index))
                } else {
                    None
                };
                let reused = carried.and_then(|was| old[was].take());
                let indent = node.px(RichBlockView::indent(view.kind));
                let mut layout = reused.unwrap_or_else(|| {
                    changed = true;
                    let style = block_style(&base, view.kind, *font_size);
                    let mut spans = view.spans.clone();
                    let splice = preedit.map(|text| {
                        let at = cursor.offset.min(view.text.len());
                        insert_span(&mut spans, at, text);
                        (at, text.len())
                    });
                    let geometry = measurer.geometry_rich(
                        &spans,
                        &style,
                        Some((area.width - indent).max(1.0)),
                    );
                    let mut shaped = view.clone();
                    shaped.spans = spans;
                    BlockLayout {
                        height: geometry
                            .size
                            .height
                            .max(style.font_size * style.line_height),
                        geometry,
                        view: shaped,
                        preedit: splice,
                        y: 0.0,
                        indent,
                        left: 0.0,
                        reading: OnceCell::new(),
                    }
                });
                layout.left = if mirrored(&base, view.kind) {
                    0.0
                } else {
                    indent
                };
                // A reused layout takes the number and rules declared now.
                if layout.preedit.is_none() && layout.view != *view {
                    layout.view = view.clone();
                }
                if index > 0 {
                    y += node.px(gap(blocks[index - 1].kind, view.kind));
                }
                changed |= layout.y != y;
                layout.y = y;
                y += layout.height;
                state.layouts.push(layout);
            }
            state.width = area.width;
            state.font_size = *font_size;
            if state.style.as_ref() != Some(&base) {
                state.style = Some(base);
            }
            state.note_taken(*anchor, *cursor, queued);
            changed |= state.place_caret(&mut node.scroll, *cursor, area, y, queued, node.zoom);
            node.rich_editor = Some(state);
            self.census.editable.insert(id);
            if changed {
                self.invalidate_paint(id);
            }
        }
    }

    pub(super) fn paint_rich_editor(&self, id: NodeId, ink: Color, scene: &mut Scene) {
        let node = &self.nodes[&id];
        let (
            Control::RichEditor {
                anchor,
                cursor,
                font_size,
                ..
            },
            Some(state),
        ) = (&node.control, node.rich_editor.as_ref())
        else {
            return;
        };
        let theme = &self.config.theme;
        // A disabled editor shows no caret or selection of a live one.
        let focused = self.focus.current == Some(id) && node.enabled;
        let area = node.content_box();
        let base = editor_style(node);
        let marks = Marks::new(theme, node.enabled, ink);
        let (start, end) = (*anchor.min(cursor), *anchor.max(cursor));
        scene.primitives.push(Primitive::PushClip(area));
        for (index, layout) in state.layouts.iter().enumerate() {
            let top = area.y + layout.y - node.scroll.offset;
            if top + layout.height < area.y || top > area.y + area.height {
                continue;
            }
            let kind = layout.view.kind;
            let style = block_style(&base, kind, *font_size);
            let origin = Point {
                x: area.x + layout.left,
                y: top,
            };
            Self::paint_block_marker(
                &marks,
                scene,
                layout,
                &style,
                base.rtl,
                (area, node.zoom),
                top,
            );
            if node.enabled && start != end && index >= start.block && index <= end.block {
                self.paint_block_selection(
                    scene,
                    layout,
                    index,
                    (start, end),
                    (origin, node.zoom),
                    focused,
                );
            }
            for rule in layout.view.rules.iter().filter(|rule| rule.code) {
                let range = layout.shifted(rule.range.start)..layout.shifted(rule.range.end);
                for rect in line_boxes(&layout.geometry, range) {
                    scene.primitives.push(Primitive::Quad {
                        rect: rect.translated(origin),
                        color: marks.code,
                        radius: node.px(3.0),
                    });
                }
            }
            if !layout.view.text.is_empty() || layout.preedit.is_some() {
                scene.primitives.push(Primitive::RichText {
                    rect: Rect {
                        x: origin.x,
                        y: top,
                        width: (area.width - layout.indent).max(1.0),
                        height: layout.height,
                    },
                    spans: layout.view.spans.clone(),
                    style: style.clone(),
                    color: ink,
                });
            }
            self.paint_block_rules(scene, layout, origin, ink, node.zoom);
        }
        if focused && let Some(caret) = state.caret {
            scene.primitives.push(Primitive::Quad {
                rect: caret,
                color: theme.text,
                radius: 0.0,
            });
            let direction = state
                .layouts
                .get(cursor.block)
                .filter(|layout| layout.preedit.is_none())
                .and_then(|layout| {
                    layout
                        .geometry
                        .mixed_direction(cursor.offset, state.affinity)
                });
            super::control_paint::caret_flag(scene, caret, direction, theme.text, node.zoom);
        }
        scene.primitives.push(Primitive::PopClip);
    }

    /// What stands beside a block: the panel behind code, the bar beside a quote, or
    /// the bullet or number of a list item.
    fn paint_block_marker(
        marks: &Marks,
        scene: &mut Scene,
        layout: &BlockLayout,
        style: &TextStyle,
        rtl: bool,
        (area, zoom): (Rect, f32),
        top: f32,
    ) {
        let kind = layout.view.kind;
        match kind {
            BlockKind::Code => scene.primitives.push(Primitive::Quad {
                rect: Rect {
                    x: area.x,
                    y: top - 4.0 * zoom,
                    width: area.width,
                    height: layout.height + 8.0 * zoom,
                },
                color: marks.code,
                radius: 6.0 * zoom,
            }),
            BlockKind::Quote => scene.primitives.push(Primitive::Quad {
                rect: Rect {
                    x: if rtl {
                        area.x + area.width - 3.0 * zoom
                    } else {
                        area.x
                    },
                    y: top,
                    width: 3.0 * zoom,
                    height: layout.height,
                },
                color: marks.quote,
                radius: 1.5 * zoom,
            }),
            BlockKind::Bullet | BlockKind::Numbered => {
                scene.primitives.push(Primitive::StyledText {
                    rect: Rect {
                        x: if rtl {
                            area.x + area.width - layout.indent + 4.0 * zoom
                        } else {
                            area.x + 4.0 * zoom
                        },
                        y: top,
                        width: layout.indent,
                        height: style.font_size * style.line_height,
                    },
                    text: if kind == BlockKind::Bullet {
                        "•".into()
                    } else {
                        format!("{}.", layout.view.number)
                    },
                    style: TextStyle {
                        wrap: TextWrap::None,
                        rtl: false,
                        ..style.clone()
                    },
                    color: marks.bullet,
                });
            }
            _ => {}
        }
    }

    /// The highlight of the selection over the part of a block it covers. `index`
    /// is the block's place in the document, `selection` its start and end.
    fn paint_block_selection(
        &self,
        scene: &mut Scene,
        layout: &BlockLayout,
        index: usize,
        (start, end): (RichPosition, RichPosition),
        (origin, zoom): (Point, f32),
        focused: bool,
    ) {
        let theme = &self.config.theme;
        let from = if index == start.block {
            start.offset
        } else {
            0
        };
        let to = if index == end.block {
            end.offset
        } else {
            layout.view.text.len()
        };
        let color = if focused {
            theme.highlight
        } else {
            theme.selection_inactive
        };
        let mut rects = selection_boxes(&layout.geometry, layout.shifted(from)..layout.shifted(to));
        if rects.is_empty() && index < end.block {
            // A block inside the selection with nothing to highlight still
            // shows: an empty one at its start, one selected from its end
            // after its text.
            rects.push(if layout.view.text.is_empty() {
                Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 6.0 * zoom,
                    height: layout.height,
                }
            } else {
                Rect {
                    width: 6.0 * zoom,
                    ..layout.geometry.caret(layout.shifted(to))
                }
            });
        }
        for rect in rects {
            scene.primitives.push(Primitive::Quad {
                rect: rect.translated(origin),
                color,
                radius: 0.0,
            });
        }
    }

    /// The underlines, strikethroughs and link lines of a block, and the line under
    /// the text being composed.
    fn paint_block_rules(
        &self,
        scene: &mut Scene,
        layout: &BlockLayout,
        origin: Point,
        foreground: Color,
        zoom: f32,
    ) {
        let theme = &self.config.theme;
        let mut rule = |range: core::ops::Range<usize>, at: f32, color: Color| {
            for rect in line_boxes(&layout.geometry, range) {
                scene.primitives.push(Primitive::Quad {
                    rect: Rect {
                        y: rect.y + rect.height * at,
                        height: zoom,
                        ..rect
                    }
                    .translated(origin),
                    color,
                    radius: 0.0,
                });
            }
        };
        for decorated in &layout.view.rules {
            let range = layout.shifted(decorated.range.start)..layout.shifted(decorated.range.end);
            let color = if decorated.link {
                theme.accent
            } else {
                foreground
            };
            if decorated.underline || decorated.link {
                rule(range.clone(), 0.88, color);
            }
            if decorated.strikethrough {
                rule(range, rich_text::STRIKETHROUGH_AT, color);
            }
        }
        if let Some((at, len)) = layout.preedit {
            rule(at..at + len, 0.92, theme.text);
        }
    }
}

/// The colours of what stands behind and beside the blocks of an editor. A
/// disabled editor's are washed out like its text: the code panel of an
/// enabled one would hide the dimmed text on it.
struct Marks {
    code: Color,
    quote: Color,
    bullet: Color,
}

impl Marks {
    fn new(theme: &crate::Theme, enabled: bool, ink: Color) -> Self {
        if enabled {
            Self {
                code: theme.text_fill(theme.control),
                quote: theme.accent,
                bullet: theme.text_muted,
            }
        } else {
            Self {
                code: crate::animation::lerp_color(theme.track, theme.control_disabled, 0.85),
                quote: ink,
                bullet: ink,
            }
        }
    }
}

/// What a screen reader reads of `layout` alone.
fn block_reading(layout: &BlockLayout) -> Reading {
    let paragraph = editor_text::Paragraph {
        text: layout
            .view
            .spans
            .iter()
            .map(|span| span.text.as_str())
            .collect(),
        geometry: &layout.geometry,
        origin: Point { x: 0.0, y: 0.0 },
        breaks: false,
    };
    let read = editor_text::build(
        0,
        &[paragraph],
        crate::EditorPoint::default(),
        crate::EditorPoint::default(),
    )?;
    Some(read.lines.into_boxed_slice())
}

/// A line of a reading as it is read in its block's place: numbered, moved to
/// where the block is, and ending in a line break when another block follows.
/// The copy is made with room for the break, which a clone would have to grow.
fn placed(
    line: &crate::EditorLine,
    paragraph: usize,
    origin: Point,
    breaks: bool,
) -> crate::EditorLine {
    let mut text = String::with_capacity(line.text.len() + usize::from(breaks));
    text.push_str(&line.text);
    let mut characters = Vec::with_capacity(line.characters.len() + usize::from(breaks));
    characters.extend_from_slice(&line.characters);
    if breaks {
        text.push('\n');
        characters.push(crate::EditorCharacter {
            len: 1,
            position: line.bounds.width,
            width: 0.0,
        });
    }
    crate::EditorLine {
        paragraph,
        start: line.start,
        text,
        bounds: Rect {
            x: origin.x + line.bounds.x,
            y: origin.y + line.bounds.y,
            ..line.bounds
        },
        rtl: line.rtl,
        characters,
        word_starts: line.word_starts.clone(),
    }
}

impl Context {
    /// The blocks as assistive technology reads them, once they have been
    /// shaped as declared. What a block reads as is made once for its layout;
    /// here it is put in its place.
    pub(super) fn rich_editor_text(&self, id: NodeId) -> Option<crate::EditorText> {
        let node = self.nodes.get(&id)?;
        let Control::RichEditor {
            blocks,
            anchor,
            cursor,
            ..
        } = &node.control
        else {
            return None;
        };
        let state = node.rich_editor.as_ref()?;
        if state.layouts.len() != blocks.len()
            || state
                .layouts
                .iter()
                .zip(blocks)
                .any(|(layout, block)| layout.preedit.is_none() && layout.view != *block)
        {
            return None;
        }
        // No block is no reading, not an empty one.
        if state.layouts.is_empty() {
            return None;
        }
        let content = node.content_box();
        let mut lines = Vec::with_capacity(state.layouts.len());
        for (index, layout) in state.layouts.iter().enumerate() {
            let reading = layout
                .reading
                .get_or_init(|| {
                    #[cfg(test)]
                    state.fills.set(state.fills.get() + 1);
                    block_reading(layout)
                })
                .as_deref()?;
            let origin = Point {
                x: content.x + layout.left,
                y: content.y + layout.y - node.scroll.offset,
            };
            let breaks = index + 1 < blocks.len();
            for (position, line) in reading.iter().enumerate() {
                lines.push(placed(
                    line,
                    index,
                    origin,
                    breaks && position + 1 == reading.len(),
                ));
            }
        }
        let point = |position: RichPosition| crate::EditorPoint {
            paragraph: position.block,
            byte: position.offset,
        };
        let composing = state
            .layouts
            .get(cursor.block)
            .and_then(|layout| layout.preedit);
        let (anchor, focus) = match composing {
            // While composing, the caret is after the text being composed.
            Some((at, len)) => {
                let caret = crate::EditorPoint {
                    paragraph: cursor.block,
                    byte: at + len,
                };
                (caret, caret)
            }
            None => (point(*anchor), point(*cursor)),
        };
        // The text of a block includes what is being composed in it.
        let inside = |point: crate::EditorPoint| {
            let layout = state.layouts.get(point.paragraph)?;
            let len = layout
                .view
                .spans
                .iter()
                .map(|span| span.text.len())
                .sum::<usize>();
            Some(crate::EditorPoint {
                byte: point.byte.min(len),
                ..point
            })
        };
        Some(crate::EditorText {
            lines,
            selection: inside(anchor)
                .zip(inside(focus))
                .map(|(anchor, focus)| crate::EditorSelection { anchor, focus }),
        })
    }

    /// The blocks read over again from their geometry, to compare what is kept
    /// with what it was made of.
    #[cfg(test)]
    fn rich_editor_text_uncached(&self, id: NodeId) -> Option<crate::EditorText> {
        let node = self.nodes.get(&id)?;
        let Control::RichEditor {
            blocks,
            anchor,
            cursor,
            ..
        } = &node.control
        else {
            return None;
        };
        let state = node.rich_editor.as_ref()?;
        if state.layouts.len() != blocks.len()
            || state
                .layouts
                .iter()
                .zip(blocks)
                .any(|(layout, block)| layout.preedit.is_none() && layout.view != *block)
        {
            return None;
        }
        let content = node.content_box();
        let paragraphs: Vec<_> = state
            .layouts
            .iter()
            .enumerate()
            .map(|(index, layout)| editor_text::Paragraph {
                text: layout
                    .view
                    .spans
                    .iter()
                    .map(|span| span.text.as_str())
                    .collect(),
                geometry: &layout.geometry,
                origin: Point {
                    x: content.x + layout.left,
                    y: content.y + layout.y - node.scroll.offset,
                },
                breaks: index + 1 < blocks.len(),
            })
            .collect();
        let point = |position: RichPosition| crate::EditorPoint {
            paragraph: position.block,
            byte: position.offset,
        };
        let composing = state
            .layouts
            .get(cursor.block)
            .and_then(|layout| layout.preedit);
        let (anchor, focus) = match composing {
            // While composing, the caret is after the text being composed.
            Some((at, len)) => {
                let caret = crate::EditorPoint {
                    paragraph: cursor.block,
                    byte: at + len,
                };
                (caret, caret)
            }
            None => (point(*anchor), point(*cursor)),
        };
        editor_text::build(0, &paragraphs, anchor, focus)
    }

    /// Whether a block holds text being composed.
    pub(super) fn rich_composing_in(&self, id: NodeId) -> bool {
        self.nodes
            .get(&id)
            .and_then(|node| node.rich_editor.as_ref())
            .is_some_and(|state| state.preedit.is_some())
    }

    /// Selects from `anchor` to `focus` in blocks and bytes.
    pub(super) fn rich_select(
        &mut self,
        id: NodeId,
        anchor: crate::EditorPoint,
        focus: crate::EditorPoint,
    ) {
        let cursor = |point: crate::EditorPoint, select| RichOp::SetCursor {
            position: RichPosition {
                block: point.paragraph,
                offset: point.byte,
            },
            select,
            granularity: RichGranularity::Char,
        };
        if let Some(state) = self
            .nodes
            .get_mut(&id)
            .and_then(|node| node.rich_editor.as_mut())
        {
            state.goal_x = None;
        }
        self.rich_op(id, cursor(anchor, false));
        if focus != anchor {
            self.rich_op(id, cursor(focus, true));
        }
    }
}

#[cfg(test)]
mod tests;
