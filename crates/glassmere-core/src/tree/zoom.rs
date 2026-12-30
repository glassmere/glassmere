//! Containers with a scale of their own: `Ui::zoomed` and `Ui::scale_to_fit`.
//!
//! The layout, the bounds and the pointer are in the window's logical pixels
//! everywhere. A length is declared in the container's own pixels, and is
//! multiplied by the scale of its node as it is reconciled, so that text and
//! vector images are drawn at the size they end up at. What is read back from
//! a node by the view or a widget, or sent to the application, is divided by
//! it again.

use super::*;
use crate::{Edges, FocusRing, Track, TrackSize, Transform};

fn length(length: &mut Length, by: f32) {
    if let Length::Px(px) = length {
        *px *= by;
    }
}

fn edges(edges: &mut Edges, by: f32) {
    for side in [
        &mut edges.top,
        &mut edges.right,
        &mut edges.bottom,
        &mut edges.left,
    ] {
        *side *= by;
    }
}

fn track_size(size: &mut TrackSize, by: f32) {
    if let TrackSize::Px(px) = size {
        *px *= by;
    }
}

fn tracks(tracks: &mut [Track], by: f32) {
    for track in tracks {
        match track {
            Track::Px(px) => *px *= by,
            Track::MinMax(min, max) => {
                track_size(min, by);
                track_size(max, by);
            }
            Track::Repeat(_, inner) | Track::AutoFill(inner) | Track::AutoFit(inner) => {
                self::tracks(inner, by);
            }
            Track::Percent(_) | Track::Fr(_) | Track::Auto => {}
        }
    }
}

fn pair(pair: &mut (f32, f32), by: f32) {
    pair.0 *= by;
    pair.1 *= by;
}

fn transform(transform: &mut Transform, by: f32) {
    pair(&mut transform.translate, by);
}

impl Style {
    /// Every length in logical pixels `by` times as long.
    pub(super) fn scale(&mut self, by: f32) {
        for side in [
            &mut self.width,
            &mut self.height,
            &mut self.min_width,
            &mut self.max_width,
            &mut self.min_height,
            &mut self.max_height,
            &mut self.basis,
        ] {
            length(side, by);
        }
        for px in [
            &mut self.padding,
            &mut self.border,
            &mut self.gap,
            &mut self.radius,
        ] {
            *px *= by;
        }
        for px in [
            &mut self.row_gap,
            &mut self.column_gap,
            &mut self.font_size,
            &mut self.letter_spacing,
        ]
        .into_iter()
        .flatten()
        {
            *px *= by;
        }
        edges(&mut self.margin, by);
        for sides in [&mut self.padding_sides, &mut self.border_sides]
            .into_iter()
            .flatten()
        {
            edges(sides, by);
        }
        if let Some(corners) = &mut self.radius_corners {
            **corners = scaled_corners(**corners, by);
        }
        for list in [
            &mut self.columns,
            &mut self.rows,
            &mut self.auto_columns,
            &mut self.auto_rows,
        ] {
            tracks(list, by);
        }
        if let Some(shadow) = &mut self.shadow {
            **shadow = scaled_shadow(**shadow, by);
        }
        if let Some(states) = &mut self.states {
            for paint in [
                &mut states.hover,
                &mut states.pressed,
                &mut states.focused,
                &mut states.disabled,
            ] {
                if let Some(radius) = &mut paint.radius {
                    *radius *= by;
                }
                if let Some(moved) = &mut paint.transform {
                    transform(moved, by);
                }
            }
        }
        transform(&mut self.transform, by);
        for effect in [&mut self.enter, &mut self.exit].into_iter().flatten() {
            transform(&mut effect.transform, by);
        }
        if let Some(animation) = &mut self.animation {
            for frame in &mut animation.keyframes {
                if let Some(moved) = &mut frame.transform {
                    transform(moved, by);
                }
            }
        }
        for offset in [&mut self.offset, &mut self.offset_end]
            .into_iter()
            .flatten()
        {
            pair(offset, by);
        }
        if let Some(ring) = &mut self.focus_ring {
            ring.width *= by;
            ring.inset *= by;
        }
    }
}

pub(super) fn scaled_corners(corners: Corners, by: f32) -> Corners {
    Corners {
        top_left: corners.top_left * by,
        top_right: corners.top_right * by,
        bottom_right: corners.bottom_right * by,
        bottom_left: corners.bottom_left * by,
    }
}

pub(super) fn scaled_shadow(shadow: crate::Shadow, by: f32) -> crate::Shadow {
    crate::Shadow {
        blur: shadow.blur * by,
        spread: shadow.spread * by,
        offset: (shadow.offset.0 * by, shadow.offset.1 * by),
        ..shadow
    }
}

pub(super) fn scaled_size(size: Size, by: f32) -> Size {
    Size {
        width: size.width * by,
        height: size.height * by,
    }
}

pub(super) fn scaled_point(point: Point, by: f32) -> Point {
    Point {
        x: point.x * by,
        y: point.y * by,
    }
}

/// Scales what was painted from the primitive `from` on, about the window's
/// origin: what a widget paints in its own pixels.
pub(super) fn scale_painted(scene: &mut Scene, from: usize, by: f32) {
    if by != 1.0 {
        for primitive in &mut scene.primitives[from..] {
            *primitive = primitive.scaled(by);
        }
    }
}

impl Element {
    /// The scale the content of this element has within that of the element.
    pub(super) fn zoom_factor(&self) -> f32 {
        match self.control {
            Control::Zoom(factor) => factor,
            _ => 1.0,
        }
    }

    /// What this element, but none in it, is declared as in a container
    /// scaled `by`.
    pub(super) fn scale(&mut self, by: f32) {
        self.style.scale(by);
        if let Some(widget) = &mut self.custom {
            widget.size = scaled_size(widget.size, by);
            for primitive in &mut widget.primitives {
                *primitive = primitive.scaled(by);
            }
        }
        match &mut self.control {
            Control::RichEditor { font_size, .. } => *font_size *= by,
            Control::TextArea {
                font_size,
                scroll_y,
                ..
            } => {
                *font_size *= by;
                *scroll_y *= by;
            }
            Control::Collection {
                row_height, offset, ..
            } => {
                *row_height *= by;
                *offset *= by;
            }
            _ => {}
        }
    }
}

impl Context {
    /// A point of the window in the pixels of `id`.
    pub(super) fn local(&self, id: NodeId, point: Point) -> Point {
        let zoom = self.nodes.get(&id).map_or(1.0, |node| node.zoom);
        scaled_point(point, zoom.recip())
    }
}

impl Node {
    /// Gives the node another scale. Where it is scrolled to is kept by what
    /// it shows, and the rest of its lengths come from its element.
    pub(super) fn set_zoom(&mut self, zoom: f32) {
        let by = zoom / self.zoom;
        self.zoom = zoom;
        for px in [
            &mut self.scroll.offset,
            &mut self.scroll.offset_x,
            &mut self.scroll.maximum,
            &mut self.scroll.maximum_x,
        ] {
            *px *= by;
        }
        if let Some(editor) = &mut self.editor {
            editor.scroll_x *= by;
        }
    }

    /// A length the kernel draws with, in the window's pixels.
    pub(super) fn px(&self, length: f32) -> f32 {
        length * self.zoom
    }

    /// The ring the node is given while it has the focus.
    pub(super) fn focus_ring(&self) -> FocusRing {
        (self.style.focus_ring).unwrap_or_else(|| FocusRing::new(self.px(2.0)))
    }

    /// Where a slider's track runs in the node.
    pub(super) fn slider_track(&self) -> Rect {
        crate::controls::slider_track(self.local_bounds()).scaled(self.zoom)
    }

    /// The node's box in its own pixels, for what is told in them.
    pub(super) fn local_bounds(&self) -> Rect {
        self.bounds.scaled(self.zoom.recip())
    }
}
