//! Dragging a scrollbar's thumb, and clicking its track to page.

use super::*;

/// How far in from a scrolling node's edge a press takes its scrollbar. The
/// bar is drawn thinner; this is the part a pointer can reliably hit.
const GRIP: f32 = 12.0;
const THIN: f32 = 4.0;
/// While hovered or held, so it is seen to be what the pointer has.
const WIDE: f32 = 8.0;
/// How far a bar keeps from the border and from the ends of its track.
const MARGIN: f32 = 2.0;
/// How far from its edge a bar reaches at its widest: what a view keeps
/// free of content that must not run under it.
pub(super) const BAR_ROOM: f32 = WIDE + MARGIN;
/// The shortest a thumb gets, however long the content, so that it stays
/// something a pointer can take. A grid's sideways bar keeps to it too.
pub(crate) const MIN_THUMB: f32 = 32.0;
/// How long a press on the track rests before it pages again, and then how
/// often it does.
const REPEAT_DELAY: Duration = Duration::from_millis(400);
const REPEAT_INTERVAL: Duration = Duration::from_millis(50);

/// A thumb being dragged: which node, on which axis, and where in the thumb
/// it was taken, along the axis. For a grid's bar, the node is the track and
/// `within` is where the pointer last was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ScrollbarGrab {
    pub node: NodeId,
    pub vertical: bool,
    pub within: f32,
}

/// A press held on a track: which node pages, on which axis, toward which
/// end, and when it pages next. For a grid's bar, the node is the track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TrackHold {
    pub node: NodeId,
    vertical: bool,
    toward_end: bool,
    next: Duration,
}

/// One axis of a node's scrollbar, in window coordinates.
pub(super) struct Bar {
    pub vertical: bool,
    /// The strip along the edge that takes a press.
    pub grip: Rect,
    /// Where the thumb can be along the axis: its start, and its length.
    pub track: (f32, f32),
    pub thumb: Rect,
}

impl Bar {
    fn along(&self, point: Point) -> f32 {
        if self.vertical { point.y } else { point.x }
    }

    fn thumb_start(&self) -> f32 {
        if self.vertical {
            self.thumb.y
        } else {
            self.thumb.x
        }
    }

    fn thumb_length(&self) -> f32 {
        if self.vertical {
            self.thumb.height
        } else {
            self.thumb.width
        }
    }
}

impl Context {
    /// The scrollbars `id` shows, drawn `width` of its own pixels thick:
    /// sideways, then up and down.
    pub(super) fn bars(&self, id: NodeId, width: f32) -> [Option<Bar>; 2] {
        let node = &self.nodes[&id];
        let [width, grip, margin, room, min_thumb] =
            [width, GRIP, MARGIN, BAR_ROOM, MIN_THUMB].map(|length| node.px(length));
        let bounds = node.bounds;
        // The bars run inside the border, a little clear of it and of the
        // ends, as native overlay scrollbars do.
        let border = node.border_edges();
        let inner = Rect {
            x: bounds.x + border.left,
            y: bounds.y + border.top,
            width: (bounds.width - border.left - border.right).max(0.0),
            height: (bounds.height - border.top - border.bottom).max(0.0),
        };
        let rtl = node.resolved.rtl();
        // A tab strip scrolls without a bar: there is no room for one.
        let across = node.scroll.maximum_x > 0.0 && node.kind != Kind::TabList;
        let down = node.scroll.maximum > 0.0;
        // With both bars, each stops short of the corner the other runs into.
        let corner = |other: bool| if other { room } else { 0.0 };
        // The thumb is the part of the track that the view is of the content.
        let thumb_length = |track: f32, view: f32, maximum: f32| {
            (track * view / (view + maximum)).max(min_thumb).min(track)
        };
        let mut bars = [None, None];
        if across {
            let start = inner.x + margin + if rtl { corner(down) } else { 0.0 };
            let track = (inner.width - 2.0 * margin - corner(down)).max(0.0);
            let length = thumb_length(track, bounds.width, node.scroll.maximum_x);
            let travelled = (track - length) * node.scroll.offset_x / node.scroll.maximum_x;
            bars[0] = Some(Bar {
                vertical: false,
                grip: Rect {
                    y: bounds.y + bounds.height - grip,
                    height: grip,
                    ..bounds
                },
                track: (start, track),
                thumb: Rect {
                    // The thumb starts at the start side, like the content.
                    x: if node.scrolls_x_from_end() {
                        start + track - length - travelled
                    } else {
                        start + travelled
                    },
                    y: inner.y + inner.height - margin - width,
                    width: length,
                    height: width,
                },
            });
        }
        if down {
            let start = inner.y + margin;
            let track = (inner.height - 2.0 * margin - corner(across)).max(0.0);
            let length = thumb_length(track, bounds.height, node.scroll.maximum);
            // The corner belongs to the vertical bar.
            if let Some(across) = &mut bars[0] {
                across.grip.width -= grip;
                if rtl {
                    across.grip.x += grip;
                }
            }
            bars[1] = Some(Bar {
                vertical: true,
                grip: Rect {
                    x: if rtl {
                        bounds.x
                    } else {
                        bounds.x + bounds.width - grip
                    },
                    width: grip,
                    ..bounds
                },
                track: (start, track),
                thumb: Rect {
                    x: if rtl {
                        inner.x + margin
                    } else {
                        inner.x + inner.width - margin - width
                    },
                    y: start + (track - length) * node.scroll.offset / node.scroll.maximum,
                    width,
                    height: length,
                },
            });
        }
        bars
    }

    /// How thick `id`'s bars are drawn, in its own pixels: wide while the pointer is on one.
    pub(super) fn bar_width(&self, id: NodeId) -> f32 {
        let held = self
            .pointer
            .scrollbar_grab
            .is_some_and(|grab| grab.node == id);
        if held || self.input.bar_hovered == Some(id) {
            WIDE
        } else {
            THIN
        }
    }

    /// The innermost scrolling node whose bar is under `point`.
    fn bar_under(&self, point: Point) -> Option<(NodeId, Bar)> {
        self.bar_over(self.hit_test(point), point)
    }

    /// The innermost scrolling node, from the node `hit` and up, whose bar is
    /// under `point`.
    fn bar_over(&self, hit: Option<NodeId>, point: Point) -> Option<(NodeId, Bar)> {
        let mut at = hit;
        while let Some(id) = at {
            let node = &self.nodes[&id];
            if node.clip.contains(point)
                && let Some(bar) = self
                    .bars(id, THIN)
                    .into_iter()
                    .flatten()
                    .find(|bar| bar.grip.contains(point))
            {
                return Some((id, bar));
            }
            // The bars around a layer are under it.
            at = node.parent.filter(|_| !self.covers(node));
        }
        None
    }

    /// The bar that the pointer was on is thin again once something covers it
    /// or it has moved.
    pub(super) fn repair_bar_hover(&mut self) {
        let Some(bar) = self.input.bar_hovered else {
            return;
        };
        let under = self
            .pointer
            .position
            .and_then(|point| self.bar_over(self.pointer.hovered, point));
        if under.is_none_or(|(id, _)| id != bar) {
            self.input.bar_hovered = None;
            self.invalidate_paint(bar);
        }
    }

    /// The rows of the grid whose scrollbar track `track` is.
    fn grid_of_track(&self, track: NodeId) -> Option<NodeId> {
        let bar = self.nodes.get(&track)?.parent?;
        let grid = self.nodes.get(&bar)?.parent?;
        self.nodes[&grid].children.iter().copied().find(|id| {
            matches!(
                self.nodes[id].control,
                Control::Collection {
                    kind: crate::collection::CollectionKind::Grid,
                    ..
                }
            )
        })
    }

    /// A press on a grid's track, where `hit` is the node under `point`: the
    /// thumb is taken, anywhere else pages.
    fn grid_bar_press(&mut self, hit: Option<NodeId>, point: Point) -> Option<bool> {
        let track =
            hit.filter(|id| matches!(self.nodes[id].control, Control::GridScrollbar { .. }))?;
        self.grid_of_track(track)?;
        let node = &self.nodes[&track];
        let thumb = self.nodes[node.children.first()?].bounds;
        if (thumb.x..=thumb.x + thumb.width).contains(&point.x) {
            self.pointer.scrollbar_grab = Some(ScrollbarGrab {
                node: track,
                vertical: false,
                within: point.x,
            });
            return Some(true);
        }
        Some(self.press_track(track, false, point.x > thumb.x))
    }

    /// The tab strip and the side of the scroll button under `point`.
    fn strip_button_at(&self, point: Point) -> Option<(NodeId, bool)> {
        self.strip_button_of(self.hit_test(point))
    }

    /// The tab strip and the side of the scroll button, if the node `hit` is
    /// one.
    fn strip_button_of(&self, hit: Option<NodeId>) -> Option<(NodeId, bool)> {
        let node = &self.nodes[&hit?];
        let Control::StripScroll { end } = node.control else {
            return None;
        };
        Some((node.parent?, end))
    }

    /// Pages `node` toward an end, a view at a time. For a grid's bar, `node`
    /// is the track and pages the columns. A tab strip moves by a tab.
    fn page_track(&mut self, node: NodeId, vertical: bool, toward_end: bool) -> bool {
        if self.nodes[&node].kind == Kind::TabList {
            return self.scroll_strip_step(node, toward_end);
        }
        let sign = if toward_end { 1.0 } else { -1.0 };
        let bounds = self.nodes[&node].bounds;
        if matches!(self.nodes[&node].control, Control::GridScrollbar { .. }) {
            let Some(rows) = self.grid_of_track(node) else {
                return false;
            };
            return self.grid_scroll_x(rows, sign * bounds.width);
        }
        let scroll = self.nodes[&node].scroll;
        if vertical {
            self.set_scroll(node, scroll.offset + sign * bounds.height)
        } else {
            self.set_scroll_x(node, scroll.offset_x + sign * bounds.width)
        }
    }

    /// A press on a track: it pages once, and again while it is held.
    fn press_track(&mut self, node: NodeId, vertical: bool, toward_end: bool) -> bool {
        self.pointer.track_hold = Some(TrackHold {
            node,
            vertical,
            toward_end,
            next: self.now + REPEAT_DELAY,
        });
        self.page_track(node, vertical, toward_end)
    }

    /// Which way the held press would page from `point`, or `None` where it
    /// would not: off its track, or on the thumb, which has reached it. A
    /// press on a tab strip's button goes on while the pointer is over it.
    fn hold_direction(&self, hold: &TrackHold, point: Point) -> Option<bool> {
        let node = self.nodes.get(&hold.node)?;
        if node.kind == Kind::TabList {
            return self
                .strip_button_at(point)
                .filter(|(strip, _)| *strip == hold.node)
                .map(|(_, end)| end);
        }
        if matches!(node.control, Control::GridScrollbar { .. }) {
            let thumb = self.nodes[node.children.first()?].bounds;
            return (node.bounds.contains(point)
                && !(thumb.x..=thumb.x + thumb.width).contains(&point.x))
            .then_some(point.x > thumb.x);
        }
        let bar = self
            .bars(hold.node, THIN)
            .into_iter()
            .flatten()
            .find(|bar| bar.vertical == hold.vertical)?;
        let along = bar.along(point);
        let start = bar.thumb_start();
        (bar.grip.contains(point) && !(start..=start + bar.thumb_length()).contains(&along))
            .then_some((along > start) != (!bar.vertical && node.scrolls_x_from_end()))
    }

    /// Pages again where a held press is due, until the thumb reaches the
    /// pointer, which lets go or leaves the track.
    pub(crate) fn update_track_hold(&mut self) {
        let Some(hold) = self.pointer.track_hold else {
            return;
        };
        if self.now < hold.next {
            return;
        }
        let direction = self
            .pointer
            .position
            .and_then(|point| self.hold_direction(&hold, point));
        if direction != Some(hold.toward_end)
            || !self.page_track(hold.node, hold.vertical, hold.toward_end)
        {
            self.pointer.track_hold = None;
            return;
        }
        self.pointer.track_hold = Some(TrackHold {
            next: self.now + REPEAT_INTERVAL,
            ..hold
        });
        self.redeclare.view_stale = true;
    }

    pub(super) fn track_wake(&self) -> Option<Duration> {
        self.pointer.track_hold.map(|hold| hold.next)
    }

    /// Lets go of the thumb that is held. Returns whether one was.
    pub(super) fn release_thumb(&mut self) -> bool {
        let grab = self.pointer.scrollbar_grab.take();
        if let Some(grab) = grab {
            self.invalidate_paint(grab.node);
        }
        grab.is_some()
    }

    /// Ends a press whose release never came. What it holds would take the
    /// release of the next one, or go on following the pointer after it.
    fn end_lost_press(&mut self) {
        self.release_thumb();
        if let Some(id) = self.pointer.captured.take() {
            self.invalidate_paint(id);
        }
    }

    /// Takes a press on a scrollbar, the moves while it is held, and its
    /// release. `None` leaves the event to everything else.
    pub(super) fn scrollbar_event(&mut self, event: &Event) -> Option<bool> {
        match event {
            Event::PointerDown { .. } => {
                self.end_lost_press();
                let point = self.pointer.position?;
                let hit = self.hit_test(point);
                // A tab strip's scroll buttons page like a track, and a
                // press on one leaves the keyboard where it was.
                if let Some((strip, end)) = self.strip_button_of(hit) {
                    return Some(self.press_track(strip, false, end));
                }
                let Some((id, bar)) = self.bar_over(hit, point) else {
                    return self.grid_bar_press(hit, point);
                };
                let along = bar.along(point);
                let start = bar.thumb_start();
                if (start..=start + bar.thumb_length()).contains(&along) {
                    self.pointer.scrollbar_grab = Some(ScrollbarGrab {
                        node: id,
                        vertical: bar.vertical,
                        within: along - start,
                    });
                    self.invalidate_paint(id);
                    return Some(true);
                }
                // The track pages toward the press, a view at a time.
                let toward_end =
                    (along > start) != (!bar.vertical && self.nodes[&id].scrolls_x_from_end());
                Some(self.press_track(id, bar.vertical, toward_end))
            }
            Event::PointerMoved {
                position: point, ..
            } => {
                if let Some(hold) = self.pointer.track_hold
                    && self.hold_direction(&hold, *point).is_none()
                {
                    self.pointer.track_hold = None;
                }
                let over = self.bar_under(*point).map(|(id, _)| id);
                if over != self.input.bar_hovered {
                    for id in [self.input.bar_hovered, over].into_iter().flatten() {
                        self.invalidate_paint(id);
                    }
                    self.input.bar_hovered = over;
                }
                let grab = self.pointer.scrollbar_grab?;
                self.pointer.position = Some(*point);
                if !self.nodes.contains_key(&grab.node) {
                    self.pointer.scrollbar_grab = None;
                    return Some(false);
                }
                if let Control::GridScrollbar { ratio } = self.nodes[&grab.node].control {
                    let rows = self.grid_of_track(grab.node)?;
                    let moved = point.x - grab.within;
                    self.pointer.scrollbar_grab = Some(ScrollbarGrab {
                        within: point.x,
                        ..grab
                    });
                    return Some(self.grid_scroll_x(rows, moved * ratio));
                }
                let bar = self
                    .bars(grab.node, WIDE)
                    .into_iter()
                    .flatten()
                    .find(|bar| bar.vertical == grab.vertical)?;
                let (track_start, track) = bar.track;
                let room = track - bar.thumb_length();
                if room <= 0.0 {
                    return Some(false);
                }
                let fraction =
                    ((bar.along(*point) - grab.within - track_start) / room).clamp(0.0, 1.0);
                let node = &self.nodes[&grab.node];
                Some(if grab.vertical {
                    self.set_scroll(grab.node, fraction * node.scroll.maximum)
                } else {
                    let fraction = if node.scrolls_x_from_end() {
                        1.0 - fraction
                    } else {
                        fraction
                    };
                    self.set_scroll_x(grab.node, fraction * node.scroll.maximum_x)
                })
            }
            Event::PointerUp { .. } => {
                self.pointer.track_hold = None;
                self.release_thumb().then_some(true)
            }
            Event::PointerLeft | Event::FocusLost => {
                self.pointer.track_hold = None;
                for id in [
                    self.input.bar_hovered.take(),
                    self.pointer.scrollbar_grab.take().map(|grab| grab.node),
                ]
                .into_iter()
                .flatten()
                {
                    self.invalidate_paint(id);
                }
                None
            }
            _ => None,
        }
    }
}
