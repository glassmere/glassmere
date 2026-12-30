//! Scrolling an editor or a single-line field while a selection drag is held
//! outside its viewport.

use super::pointer::PointerState;
use super::*;

/// How often a host is asked to run a context that is scrolling by the clock.
const TICK: Duration = Duration::from_millis(16);
/// Speed, in pixels per second, just past the edge, and what each pixel
/// further out adds, up to the fastest.
const BASE_SPEED: f32 = 120.0;
const SPEED_PER_PIXEL: f32 = 10.0;
const TOP_SPEED: f32 = 1500.0;
/// A frame that comes late scrolls as far as this much time, not further.
const LONGEST_STEP: Duration = Duration::from_millis(100);

impl Context {
    /// The part of an editor's box that shows text: the content box, less the
    /// gutter and the horizontal scrollbar of a code editor. Rich editors
    /// wrap, so they only scroll up and down.
    fn editor_viewport(&self, id: NodeId) -> Option<Rect> {
        let node = self.nodes.get(&id)?;
        let content = node.content_box();
        match node.kind {
            Kind::TextArea => {
                let gutter = node.area.as_ref()?.gutter.min(content.width);
                Some(Rect {
                    x: content.x + gutter,
                    width: content.width - gutter,
                    height: content.height
                        - node.px(super::text_area_input::bar_below(node.scroll.maximum_x)),
                    ..content
                })
            }
            Kind::RichEditor => Some(content),
            _ => None,
        }
    }

    /// `point` moved inside the viewport of the editor `id`.
    pub(super) fn clamp_to_viewport(&self, id: NodeId, point: Point) -> Option<Point> {
        let view = self.editor_viewport(id)?;
        Some(Point {
            x: point
                .x
                .clamp(view.x, (view.x + view.width - 1.0).max(view.x)),
            y: point
                .y
                .clamp(view.y, (view.y + view.height - 1.0).max(view.y)),
        })
    }

    /// The editor a held pointer is selecting in, and how far the pointer is
    /// past its viewport on each axis (negative above and left of it), while
    /// the editor can still scroll that way.
    fn edge_drag(&self, held: &PointerState) -> Option<(NodeId, Point)> {
        let id = held.captured?;
        let pointer = held.position?;
        let view = self.editor_viewport(id)?;
        let past = |value: f32, start: f32, length: f32| {
            if value < start {
                value - start
            } else if value > start + length {
                value - start - length
            } else {
                0.0
            }
        };
        let scroll = self.nodes[&id].scroll;
        // Scrolling that has reached the end of the text goes nowhere.
        let room = |distance: f32, offset: f32, maximum: f32| {
            if (distance < 0.0 && offset > 0.0) || (distance > 0.0 && offset < maximum) {
                distance
            } else {
                0.0
            }
        };
        let over = Point {
            x: room(
                past(pointer.x, view.x, view.width),
                scroll.offset_x,
                scroll.maximum_x,
            ),
            y: room(
                past(pointer.y, view.y, view.height),
                scroll.offset,
                scroll.maximum,
            ),
        };
        (over.x != 0.0 || over.y != 0.0).then_some((id, over))
    }

    /// The single-line field a held pointer is selecting in, and how far the
    /// pointer is past its text box (negative to the left of it), while the
    /// field can still scroll that way.
    fn field_drag(&self, held: &PointerState) -> Option<(NodeId, f32)> {
        let id = held.captured?;
        let pointer = held.position?;
        let node = self.nodes.get(&id)?;
        if node.kind != Kind::TextInput {
            return None;
        }
        let editor = node.editor.as_ref()?;
        let view = node.content_box();
        let maximum = editor.scroll_limit(view.width);
        let over = if pointer.x < view.x && editor.scroll_x > 0.0 {
            pointer.x - view.x
        } else if pointer.x > view.x + view.width && editor.scroll_x < maximum {
            pointer.x - view.x - view.width
        } else {
            return None;
        };
        Some((id, over))
    }

    /// When the scrolling of a drag held outside an editor or a field is
    /// next due.
    pub(super) fn edge_scroll_wake(&self) -> Option<Duration> {
        let fingers = self.touch.touches.values().map(|touch| &touch.pointer);
        let mut held = core::iter::once(&self.pointer).chain(fingers);
        if !held.any(|pointer| self.scrolls_at_edge(pointer)) {
            return None;
        }
        Some(self.input.edge_scroll_at.unwrap_or(self.now) + TICK)
    }

    fn scrolls_at_edge(&self, held: &PointerState) -> bool {
        self.edge_drag(held).is_some() || self.field_drag(held).is_some()
    }

    /// Scrolls the field under a held drag by `step` and extends the
    /// selection to the character now at the edge the pointer is past.
    fn scroll_field(&mut self, id: NodeId, step: f32) {
        let Some(node) = self.nodes.get_mut(&id) else {
            return;
        };
        let view = node.content_box();
        let Some(editor) = node.editor.as_mut() else {
            return;
        };
        self.census.editors_due = true;
        let maximum = editor.scroll_limit(view.width);
        editor.scroll_x = (editor.scroll_x + step).clamp(0.0, maximum);
        let edge = Point {
            x: if step < 0.0 {
                view.x
            } else {
                (view.x + view.width - 1.0).max(view.x)
            },
            y: view.y + view.height / 2.0,
        };
        self.editor_pointer(id, edge, true);
        self.invalidate_paint(id);
    }

    /// Scrolls what the mouse, or else a finger, holds a selection drag in.
    pub(crate) fn update_edge_scroll(&mut self) {
        let finger = (!self.scrolls_at_edge(&self.pointer))
            .then(|| {
                let mut touches = self.touch.touches.iter();
                touches.find(|(_, touch)| self.scrolls_at_edge(&touch.pointer))
            })
            .flatten()
            .map(|(id, _)| *id);
        let Some((id, mut touch)) = finger.and_then(|id| self.touch.touches.remove_entry(&id))
        else {
            self.edge_scroll_step();
            return;
        };
        self.as_touch(&mut touch, |context| {
            context.edge_scroll_step();
            true
        });
        self.touch.touches.insert(id, touch);
    }

    /// Scrolls the editor under a held drag toward the pointer by the time
    /// since it last did, faster the further out the pointer is, and extends
    /// the selection to the text that comes into view.
    fn edge_scroll_step(&mut self) {
        let field = self.field_drag(&self.pointer);
        let Some((id, over)) = self
            .edge_drag(&self.pointer)
            .or(field.map(|(id, over)| (id, Point { x: over, y: 0.0 })))
        else {
            self.input.edge_scroll_at = None;
            return;
        };
        let last = *self.input.edge_scroll_at.get_or_insert(self.now);
        let seconds = self
            .now
            .saturating_sub(last)
            .min(LONGEST_STEP)
            .as_secs_f32();
        if seconds <= 0.0 {
            return;
        }
        self.input.edge_scroll_at = Some(self.now);
        let zoom = self.nodes[&id].zoom;
        let step = |distance: f32| {
            let speed = (BASE_SPEED + SPEED_PER_PIXEL * distance.abs() / zoom).min(TOP_SPEED);
            distance.signum() * speed * seconds * zoom
        };
        if field.is_some() {
            self.scroll_field(id, step(over.x));
            return;
        }
        let offset = self.nodes[&id].scroll.offset;
        let offset_x = self.nodes[&id].scroll.offset_x;
        let vertical = over.y != 0.0 && self.set_scroll(id, offset + step(over.y));
        let horizontal = over.x != 0.0 && self.set_scroll_x(id, offset_x + step(over.x));
        if !(vertical || horizontal) {
            return;
        }
        let Some(pointer) = self.pointer.position else {
            return;
        };
        if self.nodes[&id].kind == Kind::TextArea {
            self.area_drag(id, pointer);
        } else {
            self.rich_drag(id, pointer);
        }
    }
}
