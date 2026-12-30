//! The text area's side of the tree: shaping the lines the application
//! declares, turning pointer, key and text input into `TextOp`s for the
//! application's document, painting the text, gutter and carets, and the
//! text assistive technology reads. The tree keeps only view state; the
//! document stays with the application.

use super::paint::stroke_inside;
use super::rich_text::selection_boxes;
use super::*;
use crate::contrast::{legible, over};
use crate::text_area::{AreaLine, Granularity, MarkKind, TextOp};
use crate::{EditorCommand, Modifiers, Motion, TextEdit, TextMove};
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use glassmere_scene::{Affinity, FontFamily, TextGeometry, TextSpan};

/// One declared line as it was shaped.
struct LineLayout {
    line: AreaLine,
    /// Byte offset where preedit text was spliced in, and its length.
    preedit: Option<(usize, usize)>,
    geometry: TextGeometry,
}

/// Retained view state of a text area; the document itself stays with the app.
#[derive(Default)]
pub(super) struct AreaState {
    layouts: Vec<LineLayout>,
    /// The paragraph direction the layouts were shaped with.
    base: Option<bool>,
    first_line: usize,
    /// Width of the line numbers and marks left of the text.
    pub(super) gutter: f32,
    /// Advance of one digit, for right-aligned line numbers.
    digit: f32,
    line_height: f32,
    /// The widest line of the document with the font size and width it was
    /// shaped at, kept while the same line is declared.
    widest: Option<(String, f32, f32)>,
    /// The primary cursor the last preparation saw, as `(line, byte)`.
    primary: Option<(usize, usize)>,
    preedit: Option<String>,
    caret: Option<Rect>,
    last_click: Option<press_count::Press>,
    /// A double or triple press waits for the frame that shows what it took.
    taking: bool,
    /// The word or line that press took, which a drag extends from.
    taken: Option<((usize, usize), (usize, usize))>,
    /// The font size the layouts were shaped with.
    font_size: f32,
    /// Escape was pressed: the next Tab moves focus instead of indenting.
    tab_escape: bool,
    /// Which neighbour the primary caret belongs to. The document only knows
    /// offsets, so this lives with the view and follows the primary cursor.
    affinity: Affinity,
    /// Affinity for the position the queued operations will lead to.
    pending_affinity: Option<Affinity>,
    /// Where the moves queued since the last frame lead, as `(line, byte)`, so
    /// that a visual move queued after them starts there and not at the last
    /// shaped cursor.
    pending: Option<(usize, usize)>,
    /// Where a drag put the caret since the last frame. That is under the
    /// pointer, or at the edge the pointer is past, which scrolls by the
    /// clock, so nothing else scrolls to it.
    dragged: Option<(usize, usize)>,
    /// A press put the caret where it is since the last frame.
    pressed: bool,
}

impl AreaState {
    /// Forgets what holds only while the area has the keyboard: an Escape
    /// and the text being composed. Whether there was any of the latter.
    pub(super) fn leave(&mut self) -> bool {
        self.tab_escape = false;
        self.preedit.take().is_some()
    }

    /// Once the document has what was sent, records what a double or triple
    /// click took and forgets where the caret was to go.
    fn settle(&mut self, selections: &[crate::text_area::AreaSelection], queued: bool) {
        if queued {
            return;
        }
        self.pending = None;
        self.dragged = None;
        self.pressed = false;
        if core::mem::take(&mut self.taking) {
            self.taken = selections
                .iter()
                .find(|selection| selection.primary)
                .map(|selection| (selection.start, selection.end));
        }
    }

    /// The caret of the primary cursor, in its line's own coordinates, when that
    /// line is among the shaped ones.
    fn primary_caret(&self, first_line: usize, primary: (usize, usize)) -> Option<Rect> {
        let affinity = self.affinity;
        primary
            .0
            .checked_sub(first_line)
            .and_then(|index| self.layouts.get(index))
            .map(|layout| match layout.preedit {
                Some((_, len)) => layout.geometry.caret(primary.1 + len),
                None => layout.geometry.caret_at(primary.1, affinity),
            })
    }

    /// How much room scrolling sideways leaves beside a caret that has come to
    /// `primary`; `None` where a drag put it, which the view does not follow.
    /// Beside one that a press put there only the caret needs room: more would
    /// take the text from under the pointer, and its next move would select.
    fn room_beside(&self, primary: (usize, usize), digit: f32, caret: f32) -> Option<f32> {
        if self.dragged == Some(primary) {
            None
        } else if self.pressed {
            Some(caret)
        } else {
            Some(digit * 2.0)
        }
    }

    /// The width of the widest line, shaped or kept from the document.
    fn widest_line_width(
        &mut self,
        widest: &String,
        font_size: f32,
        style: &TextStyle,
        measurer: &mut impl TextMeasurer,
    ) -> f32 {
        // Lines are not wrapped; the widest one sets the range, with room
        // for the caret after its last character. The widest of the whole
        // document is shaped too, so that the range does not depend on
        // which lines are declared; a declared line wider still counts.
        let document_widest = match &self.widest {
            Some((text, size, width)) if text == widest && *size == font_size => *width,
            _ => {
                let width = measurer.measure_styled(widest, style, None).width;
                self.widest = Some((widest.clone(), font_size, width));
                width
            }
        };
        self.layouts
            .iter()
            .map(|layout| layout.geometry.size.width)
            .fold(document_widest, f32::max)
    }
}

impl LineLayout {
    /// A byte range of the line in the offsets of the shaped text, which the
    /// text being composed pushes on.
    fn shifted(&self, range: core::ops::Range<usize>) -> core::ops::Range<usize> {
        let Some((at, len)) = self.preedit else {
            return range;
        };
        let start = range.start + if range.start >= at { len } else { 0 };
        let end = range.end + if range.end > at { len } else { 0 };
        start..end.max(start)
    }
}

/// The anchor and cursor of a drag that began by taking `taken`, a word or a
/// line, with the pointer at `at`: what was taken stays selected.
pub(super) fn drag_from<P: Ord + Copy>((start, end): (P, P), at: P) -> (P, P) {
    if at < start {
        (end, at)
    } else if at > end {
        (start, at)
    } else {
        (start, end)
    }
}

/// What a declaration needs to know about the previous frame.
#[derive(Clone, Copy)]
#[cfg_attr(
    not(feature = "std"),
    allow(dead_code, reason = "used only with the `std` feature")
)]
pub(crate) struct AreaView {
    pub scroll_y: f32,
    pub viewport: f32,
    pub primary: Option<(usize, usize)>,
    pub dragged: Option<(usize, usize)>,
}

/// The room a text area keeps below its last line for the bar it shows when it
/// scrolls sideways (`maximum_x` above zero).
pub(super) fn bar_below(maximum_x: f32) -> f32 {
    if maximum_x > 0.0 {
        super::scrollbar_input::BAR_ROOM
    } else {
        0.0
    }
}

fn text_style(font_size: f32, base: Option<bool>) -> TextStyle {
    TextStyle {
        font_size,
        family: FontFamily::Monospace,
        wrap: TextWrap::None,
        base,
        ..TextStyle::default()
    }
}

/// The shaped line for `line`, with the text being composed spliced in at byte
/// `cursor_byte` when `preedit` is given.
fn shape_line(
    measurer: &mut impl TextMeasurer,
    line: &AreaLine,
    style: &TextStyle,
    preedit: Option<&String>,
    cursor_byte: usize,
) -> LineLayout {
    let mut spans = line.spans.clone();
    let splice = preedit.map(|text| {
        let at = cursor_byte.min(line.text.len());
        insert_span(&mut spans, at, text);
        (at, text.len())
    });
    LineLayout {
        geometry: measurer.geometry_rich(&spans, style, None),
        line: AreaLine {
            text: line.text.clone(),
            spans,
        },
        preedit: splice,
    }
}

/// Takes the layout the last frame shaped for line `number` out of `old`, which
/// starts at line `old_first`, when `line` is the same and nothing is composed.
fn reusable_layout(
    old: &mut [Option<LineLayout>],
    number: usize,
    old_first: usize,
    line: &AreaLine,
    same_base: bool,
    preedit: Option<&String>,
) -> Option<LineLayout> {
    number
        .checked_sub(old_first)
        .and_then(|slot| old.get_mut(slot))
        .and_then(|slot| {
            slot.take_if(|layout| {
                same_base && layout.line == *line && layout.preedit.is_none() && preedit.is_none()
            })
        })
}

impl Context {
    #[cfg_attr(
        not(feature = "std"),
        allow(dead_code, reason = "used only with the `std` feature")
    )]
    pub(crate) fn area_view(&self, id: NodeId) -> Option<AreaView> {
        let node = self.nodes.get(&id)?;
        Some(AreaView {
            scroll_y: node.scroll.offset / node.zoom,
            // What a bar along the bottom covers is not part of the view, so
            // that the last line and the caret scroll clear of it.
            viewport: node.content_box().height / node.zoom - bar_below(node.scroll.maximum_x),
            primary: node.area.as_ref().and_then(|area| area.primary),
            dragged: node.area.as_ref().and_then(|area| area.dragged),
        })
    }

    /// Queues a copy or cut on the focused multi-line editor, whose text lives
    /// in an app-owned document: the editor sends it as an operation, which
    /// the application applies and copies. False when another kind of node
    /// has focus.
    pub fn request_clipboard(&mut self, cut: bool) -> bool {
        if let Some(id) = self.focused_rich() {
            self.rich_op(id, crate::rich_editor::RichOp::Clipboard { cut });
            return true;
        }
        let Some(id) = self.focused_area() else {
            return false;
        };
        self.area_op(id, TextOp::Clipboard { cut });
        true
    }

    pub(super) fn focused_area(&self) -> Option<NodeId> {
        self.focus.current.filter(|id| {
            self.nodes
                .get(id)
                .is_some_and(|node| node.kind == Kind::TextArea && node.enabled)
        })
    }

    /// The text area of the code editor that holds the focus, whether the
    /// focus is in the text or in its find bar.
    pub(super) fn editor_area(&self) -> Option<NodeId> {
        if let Some(id) = self.focused_area().or_else(|| self.focused_rich()) {
            return Some(id);
        }
        let mut next = self.focus.current;
        while let Some(id) = next {
            let node = self.nodes.get(&id)?;
            if node.kind == Kind::CodeEditor {
                return node
                    .child_by_key(&self.nodes, &WidgetKey::Named("$area".into()))
                    .copied();
            }
            next = node.parent;
        }
        None
    }

    /// Whether `Event::Editor` commands currently have a target.
    pub fn editor_focused(&self) -> bool {
        self.editor_area().is_some()
    }

    /// The message of the diagnostic under the pointer.
    pub(super) fn area_diagnostic(&self, id: NodeId) -> Option<String> {
        let node = self.nodes.get(&id)?;
        let Control::TextArea { marks, .. } = &node.control else {
            return None;
        };
        let (line, byte) = self.area_position(id, self.pointer.position?)?;
        marks.iter().find_map(|mark| match &mark.kind {
            MarkKind::Diagnostic(_, message)
                if mark.line == line && mark.from <= byte && byte < mark.to.max(mark.from + 1) =>
            {
                Some(message.clone())
            }
            _ => None,
        })
    }

    pub(super) fn area_accepts_text(&self) -> bool {
        self.focused_area().is_some_and(|id| {
            matches!(
                self.nodes[&id].control,
                Control::TextArea {
                    read_only: false,
                    ..
                }
            )
        })
    }

    pub(super) fn area_composing(&self) -> bool {
        self.focused_area()
            .and_then(|id| self.nodes[&id].area.as_ref())
            .is_some_and(|area| area.preedit.is_some())
    }

    pub(super) fn area_caret(&self) -> Option<Rect> {
        let node = &self.nodes[&self.focused_area()?];
        Some(node.area.as_ref()?.caret?.intersect(node.clip))
    }

    /// Queues an operation for the application's document, and updates the
    /// pending affinity and cursor that depend on what was queued.
    pub(super) fn area_op(&mut self, id: NodeId, op: TextOp) {
        if let Some(node) = self.nodes.get_mut(&id)
            && let Some(area) = node.area.as_mut()
        {
            // An edit brings the caret into view, also one that leaves it
            // where it was, as a forward delete does.
            if op.is_edit()
                && !matches!(
                    node.control,
                    Control::TextArea {
                        read_only: true,
                        ..
                    }
                )
            {
                area.primary = None;
            }
            area.dragged = None;
            area.pressed = false;
            area.pending_affinity = match op {
                // Typed text keeps the caret with the character just entered.
                TextOp::Insert(_) | TextOp::Paste(_) => Some(Affinity::Upstream),
                // Set by whoever resolved the position from the shaped line.
                TextOp::Pointer { .. } => area.pending_affinity,
                _ => None,
            };
            // Any other operation leaves the cursor where only the document knows.
            area.pending = match op {
                TextOp::Pointer {
                    line,
                    byte,
                    granularity: Granularity::Char,
                    add: false,
                    ..
                } => Some((line, byte)),
                _ => None,
            };
        }
        match self.dispatch.updates.get_mut(&id) {
            Some(ControlUpdate::TextOps(ops)) => ops.push(op),
            _ => {
                self.queue_update(id, ControlUpdate::TextOps(vec![op]));
            }
        }
        self.invalidate_paint(id);
    }

    /// The `(line, byte)` under a point, clamped into the declared lines.
    fn area_position(&self, id: NodeId, point: Point) -> Option<(usize, usize)> {
        self.area_hit(id, point).map(|(line, byte, _)| (line, byte))
    }

    fn area_hit(&self, id: NodeId, point: Point) -> Option<(usize, usize, Affinity)> {
        let node = self.nodes.get(&id)?;
        let area = node.area.as_ref()?;
        let Control::TextArea { total_lines, .. } = node.control else {
            return None;
        };
        let content = node.content_box();
        let row = ((point.y - content.y + node.scroll.offset) / area.line_height.max(1.0)).floor();
        let line = (row.max(0.0) as usize).min(total_lines.saturating_sub(1));
        let Some(layout) = line
            .checked_sub(area.first_line)
            .and_then(|index| area.layouts.get(index))
        else {
            return Some((line, 0, Affinity::Downstream));
        };
        let x = point.x - content.x - area.gutter + node.scroll.offset_x;
        let (mut byte, affinity) = layout.geometry.hit_affinity(Point {
            x,
            y: area.line_height / 2.0,
        });
        // Positions inside spliced preedit text map back to the splice point.
        if let Some((at, len)) = layout.preedit {
            byte = if byte <= at {
                byte
            } else {
                byte.saturating_sub(len).max(at)
            };
        }
        Some((line, byte.min(layout.line.text.len()), affinity))
    }

    /// Extends the selection of a held pointer to a point. The point is taken
    /// at the edge of the text when it is outside, so that how far an edge
    /// scroll has gone, not how far the pointer is, decides what is selected.
    pub(super) fn area_drag(&mut self, id: NodeId, point: Point) -> Option<bool> {
        let point = self.clamp_to_viewport(id, point)?;
        let (line, byte, affinity) = self.area_hit(id, point)?;
        let area = self.nodes.get(&id)?.area.as_ref()?;
        if area.taking {
            return Some(true);
        }
        let pointer = |(line, byte), select| TextOp::Pointer {
            line,
            byte,
            select,
            granularity: Granularity::Char,
            add: false,
        };
        let cursor = if let Some(taken) = area.taken {
            let (anchor, cursor) = drag_from(taken, (line, byte));
            self.area_op(id, pointer(anchor, false));
            cursor
        } else {
            (line, byte)
        };
        self.set_pending_affinity(id, affinity);
        self.area_op(id, pointer(cursor, true));
        self.nodes.get_mut(&id)?.area.as_mut()?.dragged = Some(cursor);
        Some(true)
    }

    fn set_pending_affinity(&mut self, id: NodeId, affinity: Affinity) {
        if let Some(area) = self.nodes.get_mut(&id).and_then(|node| node.area.as_mut()) {
            area.pending_affinity = Some(affinity);
        }
    }

    /// A visual Left or Right for a single cursor on a line that contains
    /// right-to-left text. Other lines, several cursors and logical movement
    /// use the document's own motions.
    fn area_visual(&mut self, id: NodeId, right: bool, select: bool, word: bool) -> Option<TextOp> {
        if self.config.caret_movement != crate::CaretMovement::Visual {
            return None;
        }
        let node = self.nodes.get(&id)?;
        let Control::TextArea {
            primary,
            first_line,
            selection_count: 1,
            ref selections,
            ..
        } = node.control
        else {
            return None;
        };
        let area = node.area.as_ref()?;
        // Where the moves queued before this one lead, if any, else the cursor
        // the last frame shaped.
        let (primary, from) = match area.pending {
            Some(position) => (position, area.pending_affinity.unwrap_or_default()),
            None => (primary, area.affinity),
        };
        let layout = area.layouts.get(primary.0.checked_sub(first_line)?)?;
        if layout.preedit.is_some() || !layout.geometry.clusters.iter().any(|cluster| cluster.rtl) {
            return None;
        }
        let rtl_line = layout.geometry.lines.first().is_some_and(|line| line.rtl);
        // A selection collapses to its edge on the side of the arrow.
        let selected = selections
            .first()
            .filter(|selection| selection.start != selection.end && area.pending.is_none());
        if let Some(selection) = selected
            && !select
            && !word
        {
            let x = |byte| layout.geometry.caret_at(byte, Affinity::Downstream).x;
            let flipped = if selection.start.0 == selection.end.0 {
                x(selection.start.1) > x(selection.end.1)
            } else {
                rtl_line
            };
            return Some(TextOp::Move {
                motion: if right == flipped {
                    Motion::Left
                } else {
                    Motion::Right
                },
                select,
            });
        }
        let step = layout.geometry.visual_step(primary.1, from, right);
        let Some((byte, affinity)) = step else {
            // Leaving the line: its right end is the logical end only when LTR.
            return Some(TextOp::Move {
                motion: if right == rtl_line {
                    Motion::Left
                } else {
                    Motion::Right
                },
                select,
            });
        };
        if word {
            // Inside a right-to-left run the arrow points against the text.
            let forward = byte > primary.1 || (byte == primary.1 && right != rtl_line);
            return Some(TextOp::Move {
                motion: if forward {
                    Motion::WordRight
                } else {
                    Motion::WordLeft
                },
                select,
            });
        }
        self.set_pending_affinity(id, affinity);
        Some(TextOp::Pointer {
            line: primary.0,
            byte,
            select,
            granularity: Granularity::Char,
            add: false,
        })
    }

    pub(super) fn text_area_event(&mut self, event: &Event) -> Option<bool> {
        match event {
            // A caret is added where Alt and a press land on a text area; on
            // anything else the press goes on as any other.
            Event::PointerDown {
                modifiers: Modifiers { alt: true, .. },
                ..
            } => self.area_add_cursor(self.pointer.position?),
            Event::PointerDown { .. } => self.area_pointer_down(event.extends_selection()),
            Event::PointerMoved {
                position: point, ..
            } => {
                let id = self.pointer.captured?;
                if self.nodes.get(&id)?.kind != Kind::TextArea {
                    return None;
                }
                self.pointer.position = Some(*point);
                self.area_drag(id, *point)
            }
            Event::Text(edit) => {
                let id = self.focused_area()?;
                Some(self.area_text(id, edit))
            }
            Event::Editor(EditorCommand::AddCursorAt(point)) => self.area_add_cursor(*point),
            Event::Editor(command) => {
                let id = self.editor_area()?;
                if self.nodes.get(&id)?.kind != Kind::TextArea {
                    return None;
                }
                self.area_op(id, TextOp::Command(*command));
                // A bar already showing does not autofocus again. Its query
                // waits for the declaration, which may change what it holds.
                if matches!(command, EditorCommand::Find | EditorCommand::Replace) {
                    self.input.find_query_wanted = Some(id);
                }
                Some(true)
            }
            // Escape in the find bar closes it; focus returns to the text.
            Event::KeyDown {
                key: Key::Escape, ..
            } if self.focused_area().is_none() && self.overlays.popup.is_none() => {
                let id = self
                    .editor_area()
                    .filter(|id| self.nodes[id].kind == Kind::TextArea)?;
                self.area_op(id, TextOp::Command(EditorCommand::CloseFind));
                Some(true)
            }
            Event::KeyDown { key, modifiers, .. } => {
                let id = self.focused_area()?;
                self.area_key(id, *key, modifiers.shift)
            }
            _ => None,
        }
    }

    /// Adds a caret under `point` in the text area there, and focuses it.
    fn area_add_cursor(&mut self, point: Point) -> Option<bool> {
        if self.census.text_area_count == 0 {
            return None;
        }
        let id = self.hit_test(point)?;
        if self.nodes.get(&id)?.kind != Kind::TextArea {
            return None;
        }
        let (line, byte) = self.area_position(id, point)?;
        self.focus_in_place(id);
        self.area_op(
            id,
            TextOp::Pointer {
                line,
                byte,
                select: false,
                granularity: Granularity::Char,
                add: true,
            },
        );
        Some(true)
    }

    /// A press in a text area: it takes focus and the pointer, and a second or
    /// third click in the same place selects the word or the line.
    fn area_pointer_down(&mut self, select: bool) -> Option<bool> {
        if self.census.text_area_count == 0 {
            return None;
        }
        let point = self.pointer.position?;
        let id = self.hit_test(point)?;
        let node = self.nodes.get(&id)?;
        if node.kind != Kind::TextArea || !node.enabled {
            return None;
        }
        let (line, mut byte, affinity) = self.area_hit(id, point)?;
        self.set_pending_affinity(id, affinity);
        let now = self.now;
        let area = self.nodes.get_mut(&id)?.area.as_mut()?;
        let count = press_count::next(area.last_click, now, point, Some(id));
        area.last_click = Some(press_count::Press {
            when: now,
            point,
            node: Some(id),
            count,
        });
        area.tab_escape = false;
        // With Shift the press extends the selection whatever its count.
        let count = if select { 1 } else { count };
        area.taking = count > 1;
        area.taken = None;
        if count == 2 && affinity == Affinity::Upstream {
            // The word of the letter that was hit, not the one that starts at
            // the side of it the caret is on.
            let shaped = line.checked_sub(area.first_line);
            let shaped = shaped.and_then(|index| area.layouts.get(index));
            let before = shaped.and_then(|it| it.line.text[..byte].char_indices().next_back());
            byte = before.map_or(byte, |(start, _)| start);
        }
        self.focus_in_place(id);
        self.pointer.captured = Some(id);
        self.area_op(
            id,
            TextOp::Pointer {
                line,
                byte,
                select,
                granularity: match count {
                    2 => Granularity::Word,
                    3 => Granularity::Line,
                    _ => Granularity::Char,
                },
                add: false,
            },
        );
        self.nodes.get_mut(&id)?.area.as_mut()?.pressed = true;
        Some(true)
    }

    /// The query field of the find bar over `area`, while the bar shows.
    fn find_query(&self, area: NodeId) -> Option<NodeId> {
        ["$find", "$search", "$fields", "$query"]
            .into_iter()
            .try_fold(self.nodes.get(&area)?.parent?, |id, key| {
                let key = WidgetKey::Named(key.into());
                self.nodes
                    .get(&id)?
                    .child_by_key(&self.nodes, &key)
                    .copied()
            })
    }

    /// Whether the next declaration opens or closes the find bar of the code
    /// editor that has the keyboard.
    pub(super) fn find_bar_changes(&self) -> bool {
        let area = self.editor_area();
        let update = area.and_then(|id| self.dispatch.updates.get(&id));
        matches!(update, Some(ControlUpdate::TextOps(ops)) if ops.iter().any(|op| matches!(
            op,
            TextOp::Command(
                EditorCommand::Find | EditorCommand::Replace | EditorCommand::CloseFind
            )
        )))
    }

    pub(super) fn focus_find_query(&mut self) {
        let area = self.input.find_query_wanted.take();
        let Some(id) = area.and_then(|area| self.find_query(area)) else {
            return;
        };
        if !self.attached(id) || !self.nodes[&id].focusable() {
            return;
        }
        self.request_focus(id);
        if let Some(editor) = self.editor_mut(id) {
            editor.apply(TextEdit::SelectAll);
        }
    }

    fn area_text(&mut self, id: NodeId, edit: &TextEdit) -> bool {
        if let TextEdit::Move {
            direction: direction @ (TextMove::Left | TextMove::Right),
            select,
            word,
        } = edit
            && let Some(op) = self.area_visual(id, *direction == TextMove::Right, *select, *word)
        {
            self.area_op(id, op);
            return true;
        }
        let op = match edit {
            TextEdit::Insert(text) => TextOp::Insert(text.clone()),
            TextEdit::Paste(text) => TextOp::Paste(text.clone()),
            TextEdit::Backspace { word } => TextOp::Backspace { word: *word },
            TextEdit::Delete { word } => TextOp::Delete { word: *word },
            TextEdit::Move {
                direction,
                select,
                word,
            } => TextOp::Move {
                motion: match (direction, word) {
                    (TextMove::Left, false) => Motion::Left,
                    (TextMove::Left, true) => Motion::WordLeft,
                    (TextMove::Right, false) => Motion::Right,
                    (TextMove::Right, true) => Motion::WordRight,
                    (TextMove::Start, _) => Motion::LineStart,
                    (TextMove::End, _) => Motion::LineEnd,
                    (TextMove::DocumentStart, _) => Motion::DocumentStart,
                    (TextMove::DocumentEnd, _) => Motion::DocumentEnd,
                },
                select: *select,
            },
            TextEdit::SelectAll => TextOp::SelectAll,
            TextEdit::Undo => TextOp::Undo,
            TextEdit::Redo => TextOp::Redo,
            // Byte selections address single-line inputs only.
            TextEdit::Select { .. } => return false,
            TextEdit::Preedit { text, .. } => {
                let area = self.nodes.get_mut(&id).and_then(|node| node.area.as_mut());
                if let Some(area) = area {
                    area.preedit = (!text.is_empty()).then(|| text.clone());
                }
                self.invalidate_paint(id);
                return true;
            }
            TextEdit::Commit(text) => {
                if let Some(area) = self.nodes.get_mut(&id).and_then(|node| node.area.as_mut()) {
                    area.preedit = None;
                }
                TextOp::Insert(text.clone())
            }
            TextEdit::CancelComposition => {
                if let Some(area) = self.nodes.get_mut(&id).and_then(|node| node.area.as_mut()) {
                    area.preedit = None;
                }
                self.invalidate_paint(id);
                return true;
            }
        };
        self.area_op(id, op);
        true
    }

    fn area_key(&mut self, id: NodeId, key: Key, shift: bool) -> Option<bool> {
        let node = &self.nodes[&id];
        let Control::TextArea {
            read_only,
            selection_count,
            ..
        } = node.control
        else {
            return None;
        };
        let area = node.area.as_ref()?;
        let page = ((node.content_box().height / area.line_height.max(1.0)) as isize - 1).max(1);
        let escaped = area.tab_escape;
        let motion = |motion| TextOp::Move {
            motion,
            select: shift,
        };
        if matches!(key, Key::ArrowLeft | Key::ArrowRight)
            && let Some(op) = self.area_visual(id, key == Key::ArrowRight, shift, false)
        {
            self.area_op(id, op);
            return Some(true);
        }
        let op = match key {
            Key::ArrowLeft => motion(Motion::Left),
            Key::ArrowRight => motion(Motion::Right),
            Key::ArrowUp => motion(Motion::Up),
            Key::ArrowDown => motion(Motion::Down),
            Key::Home => motion(Motion::LineStart),
            Key::End => motion(Motion::LineEnd),
            Key::PageUp => motion(Motion::Lines(-page)),
            Key::PageDown => motion(Motion::Lines(page)),
            Key::Backspace => TextOp::Backspace { word: false },
            Key::Delete => TextOp::Delete { word: false },
            Key::Enter if !read_only => TextOp::Newline,
            // Keyboard users leave the editor with Escape, then Tab.
            Key::Tab if !read_only && !escaped => {
                if shift {
                    TextOp::Outdent
                } else {
                    TextOp::Indent
                }
            }
            Key::Escape => {
                if let Some(area) = self.nodes.get_mut(&id).and_then(|node| node.area.as_mut()) {
                    area.tab_escape = true;
                }
                if selection_count > 1 {
                    self.area_op(id, TextOp::CollapseSelections);
                    return Some(true);
                }
                // Dialogs and popups still see Escape.
                return None;
            }
            _ => return None,
        };
        if let Some(area) = self.nodes.get_mut(&id).and_then(|node| node.area.as_mut()) {
            area.tab_escape = false;
        }
        self.area_op(id, op);
        Some(true)
    }

    /// Shapes the declared lines, sizes the gutter, keeps the primary caret in
    /// view horizontally and publishes the scroll range.
    pub(super) fn prepare_text_areas(&mut self, ids: &[NodeId], measurer: &mut impl TextMeasurer) {
        for id in ids.iter().copied() {
            // Operations still queued have not reached the document.
            let queued = self.dispatch.updates.contains_key(&id);
            let node = live_mut(&mut self.nodes, id);
            let Control::TextArea {
                lines,
                first_line,
                total_lines,
                widest,
                primary,
                selections,
                font_size,
                line_numbers,
                ..
            } = &node.control
            else {
                continue;
            };
            let base = node.text_style().base;
            let mut area = node.area.take().unwrap_or_default();
            let style = text_style(*font_size, base);
            let line_height = font_size * 1.4;
            let digit = measurer.measure_styled("0", &style, None).width;
            let room = area.room_beside(*primary, digit, node.px(2.0));
            let gutter = if *line_numbers {
                // Room for a diagnostic dot on the left and a gap on the right.
                digit * (total_lines.to_string().len().max(2) as f32) + node.px(26.0)
            } else {
                0.0
            };
            let mut old: Vec<Option<LineLayout>> = core::mem::take(&mut area.layouts)
                .into_iter()
                .map(Some)
                .collect();
            let old_first = area.first_line;
            let same_base = area.base == base && area.font_size == *font_size;
            let mut changed = gutter != area.gutter || *first_line != old_first;
            for (index, line) in lines.iter().enumerate() {
                let number = first_line + index;
                let preedit = (number == primary.0)
                    .then_some(area.preedit.as_ref())
                    .flatten();
                let reused = reusable_layout(&mut old, number, old_first, line, same_base, preedit);
                area.layouts.push(reused.unwrap_or_else(|| {
                    changed = true;
                    shape_line(measurer, line, &style, preedit, primary.1)
                }));
            }
            area.first_line = *first_line;
            area.base = base;
            area.font_size = *font_size;
            area.gutter = gutter;
            area.digit = digit;
            area.line_height = line_height;

            area.settle(selections, queued);

            // A press can ask for the other side of the offset the cursor is at.
            if area.primary != Some(*primary) || (!queued && area.pending_affinity.is_some()) {
                area.affinity = area.pending_affinity.take().unwrap_or_default();
            }
            let content = node.content_box();
            let text_width = (content.width - gutter).max(1.0);
            let mut offset_x = node.scroll.offset_x;
            let caret = area.primary_caret(*first_line, *primary);
            if let (Some(caret), Some(room)) = (caret, room)
                && (area.primary != Some(*primary) || area.preedit.is_some())
            {
                offset_x = offset_x
                    .min(caret.x)
                    .max((caret.x - text_width + room).min(caret.x))
                    .max(0.0);
            }
            let widest = area.widest_line_width(widest, *font_size, &style, measurer);
            let maximum_x = if widest > text_width {
                widest + digit * 2.0 - text_width
            } else {
                0.0
            };
            let offset_x = offset_x.clamp(0.0, maximum_x);
            changed |= node.scroll.offset_x != offset_x || node.scroll.maximum_x != maximum_x;
            node.scroll.offset_x = offset_x;
            node.scroll.maximum_x = maximum_x;
            area.caret = caret.map(|caret| Rect {
                x: content.x + gutter + caret.x - offset_x,
                y: content.y + primary.0 as f32 * line_height - node.scroll.offset,
                width: node.px(2.0),
                height: line_height,
            });
            area.primary = Some(*primary);
            let maximum = (*total_lines as f32 * line_height + node.px(bar_below(maximum_x))
                - content.height)
                .max(0.0);
            changed |= node.scroll.maximum != maximum;
            node.scroll.maximum = maximum;
            node.scroll.offset = node.scroll.offset.clamp(0.0, maximum);
            node.area = Some(area);
            self.census.editable.insert(id);
            if changed {
                self.invalidate_paint(id);
            }
        }
    }

    pub(super) fn paint_text_area(
        &self,
        id: NodeId,
        ink: Color,
        background: Option<Color>,
        scene: &mut Scene,
    ) {
        let node = &self.nodes[&id];
        let (
            Control::TextArea {
                first_line,
                selections,
                primary,
                font_size,
                line_numbers,
                marks,
                gutter_marks,
                ..
            },
            Some(area),
        ) = (&node.control, node.area.as_ref())
        else {
            return;
        };
        let theme = &self.config.theme;
        // A disabled editor shows no caret, line or selection of a live one.
        let focused = self.focus.current == Some(id) && node.enabled;
        let content = node.content_box();
        let text_x = content.x + area.gutter;
        let view = AreaPainter {
            area,
            content,
            first_line: *first_line,
            line_height: area.line_height,
            origin_x: text_x - node.scroll.offset_x,
            origin_y: content.y - node.scroll.offset,
            font_size: *font_size,
            zoom: node.zoom,
        };
        let style = text_style(*font_size, node.text_style().base);
        scene.primitives.push(Primitive::PushClip(content));
        let caret_only = selections
            .iter()
            .all(|selection| selection.start == selection.end);
        // What the text of a line is drawn on besides the editor's own fill.
        let mut underlays = Vec::new();
        if focused && caret_only && view.visible(primary.0) {
            let band = tint(theme, 16);
            scene.primitives.push(Primitive::Quad {
                rect: view.line_rect(primary.0, content.x, content.width),
                color: band,
                radius: 0.0,
            });
            underlays.push(Underlay {
                line: primary.0,
                range: 0..usize::MAX,
                color: band,
            });
        }
        let base = over(background.unwrap_or(Color::TRANSPARENT), theme.window);
        if *line_numbers {
            let current = focused.then_some(primary.0);
            let muted = if node.enabled { theme.text_muted } else { ink };
            view.paint_line_numbers(scene, &style, theme, muted, current);
        }
        view.paint_gutter_marks(scene, gutter_marks);
        scene.primitives.push(Primitive::PushClip(Rect {
            x: text_x,
            width: (content.width - area.gutter).max(0.0),
            ..content
        }));
        // Search matches and bracket marks sit under the selection and the text;
        // they are interaction state, so a disabled editor has none. Its
        // diagnostics describe the content and stay.
        if node.enabled {
            view.paint_marks(scene, marks, theme, false, &mut underlays);
            view.paint_selections(scene, selections, theme, focused, &mut underlays);
            // The current match is the selection, and is drawn over it.
            view.paint_marks(scene, marks, theme, true, &mut underlays);
        }
        view.paint_lines(scene, &style, (ink, theme.text), base, &underlays);
        view.paint_diagnostics(scene, marks);
        if focused {
            view.paint_carets(scene, selections, theme.text);
        }
        scene.primitives.push(Primitive::PopClip);
        scene.primitives.push(Primitive::PopClip);
    }
}

/// A fill drawn under the text of one line, on the bytes `range`.
struct Underlay {
    line: usize,
    range: core::ops::Range<usize>,
    color: Color,
}

/// The text colour drawn at `alpha` over the editor: the fills of the caret's
/// line, the find matches and the matching brackets.
fn tint(theme: &crate::Theme, alpha: u8) -> Color {
    let Color(r, g, b, _) = theme.text;
    Color(r, g, b, alpha)
}

/// `spans` of `line` made readable (see [`legible`]) on what they are drawn
/// on: `base` and the underlays that cover them, which cut a span where one
/// starts or ends. A span without a colour is drawn in `plain`, which is
/// moved only where an underlay is. `memo` keeps the results, as a few colours
/// come up again and again.
fn legible_spans(
    spans: &[TextSpan],
    line: usize,
    (plain, base): (Color, Color),
    underlays: &[Underlay],
    memo: &mut Vec<(Color, Color, Color)>,
) -> Vec<TextSpan> {
    let on_line: Vec<&Underlay> = underlays
        .iter()
        .filter(|underlay| underlay.line == line)
        .collect();
    let mut shown = Vec::with_capacity(spans.len());
    let mut at = 0;
    for span in spans {
        let end = at + span.text.len();
        let mut cuts: Vec<usize> = on_line
            .iter()
            .flat_map(|underlay| [underlay.range.start, underlay.range.end])
            .filter(|cut| *cut > at && *cut < end && span.text.is_char_boundary(cut - at))
            .collect();
        cuts.sort_unstable();
        cuts.dedup();
        let mut from = at;
        for to in cuts.into_iter().chain([end]) {
            let (mut under, mut covered) = (base, false);
            for underlay in &on_line {
                if underlay.range.start <= from && to <= underlay.range.end {
                    under = over(underlay.color, under);
                    covered = true;
                }
            }
            let color = match span.color {
                Some(ink) => Some(readable(memo, ink, under)),
                None if covered => Some(readable(memo, plain, under)),
                None => None,
            };
            shown.push(TextSpan {
                text: span.text[from - at..to - at].to_owned(),
                color,
                ..span.clone()
            });
            from = to;
        }
        at = end;
    }
    shown
}

/// [`legible`] of `ink` on `under`, through `memo`.
fn readable(memo: &mut Vec<(Color, Color, Color)>, ink: Color, under: Color) -> Color {
    if let Some((_, _, color)) = memo.iter().find(|(i, u, _)| (*i, *u) == (ink, under)) {
        return *color;
    }
    let color = legible(ink, under);
    memo.push((ink, under, color));
    color
}

/// Where the lines of one text area are on screen while it paints: the
/// geometry the parts of `Context::paint_text_area` share.
struct AreaPainter<'a> {
    area: &'a AreaState,
    content: Rect,
    /// The document line of `area.layouts[0]`.
    first_line: usize,
    line_height: f32,
    /// Where x = 0 of a line's text is, after the sideways scroll.
    origin_x: f32,
    /// Where the top of line 0 is, after the scroll.
    origin_y: f32,
    font_size: f32,
    zoom: f32,
}

impl AreaPainter<'_> {
    /// The top of a document line.
    fn row(&self, line: usize) -> f32 {
        self.origin_y + line as f32 * self.line_height
    }

    /// Whether any of a document line is inside the content box.
    fn visible(&self, line: usize) -> bool {
        let y = self.row(line);
        y + self.line_height > self.content.y && y < self.content.y + self.content.height
    }

    /// The shaped layout of a document line, if it is one of those declared.
    fn layout_of(&self, line: usize) -> Option<&LineLayout> {
        line.checked_sub(self.first_line)
            .and_then(|index| self.area.layouts.get(index))
    }

    /// The layout of a line that is declared and on screen.
    fn shown(&self, line: usize) -> Option<&LineLayout> {
        self.layout_of(line).filter(|_| self.visible(line))
    }

    /// A rectangle as tall as a line, at that line's row.
    fn line_rect(&self, line: usize, x: f32, width: f32) -> Rect {
        Rect {
            x,
            y: self.row(line),
            width,
            height: self.line_height,
        }
    }

    /// Right-aligned line numbers in the gutter; `current` is drawn brighter.
    fn paint_line_numbers(
        &self,
        scene: &mut Scene,
        style: &TextStyle,
        theme: &crate::Theme,
        muted: Color,
        current: Option<usize>,
    ) {
        let area = self.area;
        for index in 0..area.layouts.len() {
            let line = self.first_line + index;
            if !self.visible(line) {
                continue;
            }
            let label = (line + 1).to_string();
            let width = area.digit * label.len() as f32;
            scene.primitives.push(Primitive::StyledText {
                rect: self.line_rect(
                    line,
                    self.content.x + (area.gutter - 12.0 * self.zoom - width).max(0.0),
                    width + 4.0 * self.zoom,
                ),
                text: label,
                style: style.clone(),
                color: if current == Some(line) {
                    theme.text
                } else {
                    muted
                },
            });
        }
    }

    /// A dot in the gutter for each line with a diagnostic.
    fn paint_gutter_marks(&self, scene: &mut Scene, marks: &[(usize, crate::Severity)]) {
        for (line, severity) in marks {
            if self.visible(*line) {
                scene.primitives.push(Primitive::Quad {
                    rect: Rect {
                        x: self.content.x + 2.0 * self.zoom,
                        y: self.row(*line) + self.line_height / 2.0 - 3.0 * self.zoom,
                        width: 6.0 * self.zoom,
                        height: 6.0 * self.zoom,
                    },
                    color: severity.color(),
                    radius: 3.0 * self.zoom,
                });
            }
        }
    }

    /// The matches and bracket marks, under the selection and the text, or
    /// with `current` the current match, over the selection: a fill and an
    /// outline, which the selection that is on it would hide.
    fn paint_marks(
        &self,
        scene: &mut Scene,
        marks: &[crate::text_area::AreaMark],
        theme: &crate::Theme,
        current: bool,
        underlays: &mut Vec<Underlay>,
    ) {
        // Dark text stays readable on a far stronger fill than light text does,
        // and a light editor needs it to show the marks at all.
        let strength = if theme.text.relative_luminance() < 0.5 {
            3
        } else {
            1
        };
        for mark in marks {
            let color = match mark.kind {
                MarkKind::Match if !current => tint(theme, 24 * strength),
                MarkKind::Bracket if !current => tint(theme, 28 * strength),
                MarkKind::CurrentMatch if current => theme.selection,
                _ => continue,
            };
            let Some(layout) = self.shown(mark.line) else {
                continue;
            };
            let range = layout.shifted(mark.from..mark.to);
            for rect in selection_boxes(&layout.geometry, range.clone()) {
                let rect = self.line_rect(mark.line, self.origin_x + rect.x, rect.width);
                scene.primitives.push(Primitive::Quad {
                    rect,
                    color,
                    radius: 2.0 * self.zoom,
                });
                if current {
                    let (radius, width) = (2.0 * self.zoom, 1.5 * self.zoom);
                    stroke_inside(rect, radius, width, theme.accent, 0.0, scene);
                }
                underlays.push(Underlay {
                    line: mark.line,
                    range: range.clone(),
                    color,
                });
            }
        }
    }

    /// The selected ranges, dimmed when the area does not have the focus.
    fn paint_selections(
        &self,
        scene: &mut Scene,
        selections: &[crate::text_area::AreaSelection],
        theme: &crate::Theme,
        focused: bool,
        underlays: &mut Vec<Underlay>,
    ) {
        let color = if focused {
            theme.highlight
        } else {
            theme.selection_inactive
        };
        for selection in selections {
            if selection.start == selection.end {
                continue;
            }
            for line in selection.start.0..=selection.end.0 {
                let Some(layout) = self.shown(line) else {
                    continue;
                };
                let from = if line == selection.start.0 {
                    selection.start.1
                } else {
                    0
                };
                let to = if line == selection.end.0 {
                    selection.end.1
                } else {
                    layout.line.text.len()
                };
                let shaped = layout.shifted(from..to);
                let mut rects = selection_boxes(&layout.geometry, shaped.clone());
                // A selected line break shows as a short tail after the text,
                // part of the rectangle that reaches it.
                if line < selection.end.0 {
                    let end = layout.geometry.size.width;
                    let past = end + self.font_size * 0.5;
                    match rects.last_mut() {
                        Some(last) if last.x + last.width >= end - 0.5 => {
                            last.width = past - last.x;
                        }
                        _ => rects.push(Rect {
                            x: end,
                            width: past - end,
                            ..Rect::default()
                        }),
                    }
                }
                for rect in rects {
                    scene.primitives.push(Primitive::Quad {
                        rect: self.line_rect(line, self.origin_x + rect.x, rect.width),
                        color,
                        radius: 0.0,
                    });
                }
                underlays.push(Underlay {
                    line,
                    range: shaped,
                    color,
                });
            }
        }
    }

    /// The text of each line on screen, with the underline of text being
    /// composed by an input method.
    fn paint_lines(
        &self,
        scene: &mut Scene,
        style: &TextStyle,
        (foreground, underline): (Color, Color),
        base: Color,
        underlays: &[Underlay],
    ) {
        let mut readable = Vec::new();
        for (index, layout) in self.area.layouts.iter().enumerate() {
            let line = self.first_line + index;
            if !self.visible(line) || layout.line.text.is_empty() && layout.preedit.is_none() {
                continue;
            }
            scene.primitives.push(Primitive::RichText {
                rect: self.line_rect(line, self.origin_x, layout.geometry.size.width + 2.0),
                spans: legible_spans(
                    &layout.line.spans,
                    line,
                    (foreground, base),
                    underlays,
                    &mut readable,
                ),
                style: style.clone(),
                color: foreground,
            });
            if let Some((at, len)) = layout.preedit {
                let (from, to) = (layout.geometry.caret(at), layout.geometry.caret(at + len));
                scene.primitives.push(Primitive::Quad {
                    rect: Rect {
                        x: self.origin_x + from.x,
                        y: self.row(line) + self.line_height - 2.0 * self.zoom,
                        width: (to.x - from.x).max(self.zoom),
                        height: self.zoom,
                    },
                    color: underline,
                    radius: 0.0,
                });
            }
        }
    }

    /// The underline of each diagnostic's range, over the text.
    fn paint_diagnostics(&self, scene: &mut Scene, marks: &[crate::text_area::AreaMark]) {
        for mark in marks {
            let MarkKind::Diagnostic(severity, _) = &mark.kind else {
                continue;
            };
            let Some(layout) = self.shown(mark.line) else {
                continue;
            };
            let range = layout.shifted(mark.from..mark.to);
            let (from, to) = (
                layout.geometry.caret(range.start),
                layout.geometry.caret(range.end),
            );
            scene.primitives.push(Primitive::Quad {
                rect: Rect {
                    x: self.origin_x + from.x.min(to.x),
                    y: self.row(mark.line) + self.line_height - 3.0 * self.zoom,
                    width: (to.x - from.x).abs().max(self.font_size * 0.5),
                    height: 2.0 * self.zoom,
                },
                color: severity.color(),
                radius: self.zoom,
            });
        }
    }

    /// A caret for each cursor, with the flag that shows which way text runs
    /// where directions mix.
    fn paint_carets(
        &self,
        scene: &mut Scene,
        selections: &[crate::text_area::AreaSelection],
        color: Color,
    ) {
        for selection in selections {
            let Some(layout) = self.layout_of(selection.cursor.0) else {
                continue;
            };
            let shift = layout
                .preedit
                .filter(|_| selection.primary)
                .map_or(0, |(_, len)| len);
            let affinity = if selection.primary && shift == 0 {
                self.area.affinity
            } else {
                Affinity::Downstream
            };
            let caret = layout
                .geometry
                .caret_at(selection.cursor.1 + shift, affinity);
            let rect = self.line_rect(selection.cursor.0, self.origin_x + caret.x, 2.0 * self.zoom);
            scene.primitives.push(Primitive::Quad {
                rect,
                color,
                radius: 0.0,
            });
            super::control_paint::caret_flag(
                scene,
                rect,
                layout
                    .geometry
                    .mixed_direction(selection.cursor.1 + shift, affinity),
                color,
                self.zoom,
            );
        }
    }
}

/// Inserts `text` as its own span at byte `at` of the concatenated spans.
pub(super) fn insert_span(spans: &mut Vec<TextSpan>, mut at: usize, text: &str) {
    let mut index = 0;
    while index < spans.len() && at > spans[index].text.len() {
        at -= spans[index].text.len();
        index += 1;
    }
    let inserted = TextSpan::new(text);
    if index == spans.len() {
        spans.push(inserted);
        return;
    }
    let tail = spans[index].text.split_off(at);
    let rest = TextSpan {
        text: tail,
        ..spans[index].clone()
    };
    spans.insert(index + 1, inserted);
    spans.insert(index + 2, rest);
    spans.retain(|span| !span.text.is_empty());
}

impl Context {
    /// The declared lines as assistive technology reads them, once they have
    /// been shaped as declared. The primary selection is the one reported.
    pub(super) fn area_editor_text(&self, id: NodeId) -> Option<crate::EditorText> {
        let node = self.nodes.get(&id)?;
        let Control::TextArea {
            lines,
            first_line,
            total_lines,
            selections,
            primary,
            ..
        } = &node.control
        else {
            return None;
        };
        let area = node.area.as_ref()?;
        if area.first_line != *first_line
            || area.layouts.len() != lines.len()
            || area
                .layouts
                .iter()
                .zip(lines)
                .any(|(layout, line)| layout.line.text != line.text)
        {
            return None;
        }
        let content = node.content_box();
        let paragraphs: Vec<_> = area
            .layouts
            .iter()
            .enumerate()
            .map(|(index, layout)| editor_text::Paragraph {
                text: layout
                    .line
                    .spans
                    .iter()
                    .map(|span| span.text.as_str())
                    .collect(),
                geometry: &layout.geometry,
                origin: Point {
                    x: content.x + area.gutter - node.scroll.offset_x,
                    y: content.y + (first_line + index) as f32 * area.line_height
                        - node.scroll.offset,
                },
                breaks: first_line + index + 1 < *total_lines,
            })
            .collect();
        let point = |(paragraph, byte)| crate::EditorPoint { paragraph, byte };
        let (anchor, focus) = match (
            area.layouts.iter().find_map(|layout| layout.preedit),
            selections.iter().find(|selection| selection.primary),
        ) {
            // While composing, the caret is after the text being composed.
            (Some((at, len)), _) => ((primary.0, at + len), (primary.0, at + len)),
            (None, Some(selection)) if selection.cursor == selection.start => {
                (selection.end, selection.start)
            }
            (None, Some(selection)) => (selection.start, selection.end),
            (None, None) => (*primary, *primary),
        };
        editor_text::build(*first_line, &paragraphs, point(anchor), point(focus))
    }

    /// Whether the area holds text being composed.
    pub(super) fn area_composing_in(&self, id: NodeId) -> bool {
        self.nodes
            .get(&id)
            .and_then(|node| node.area.as_ref())
            .is_some_and(|area| area.preedit.is_some())
    }

    /// Selects from `anchor` to `focus` in document lines and bytes.
    pub(super) fn area_select(
        &mut self,
        id: NodeId,
        anchor: crate::EditorPoint,
        focus: crate::EditorPoint,
    ) {
        let pointer = |point: crate::EditorPoint, select| TextOp::Pointer {
            line: point.paragraph,
            byte: point.byte,
            select,
            granularity: Granularity::Char,
            add: false,
        };
        self.area_op(id, pointer(anchor, false));
        if focus != anchor {
            self.area_op(id, pointer(focus, true));
        }
    }
}
