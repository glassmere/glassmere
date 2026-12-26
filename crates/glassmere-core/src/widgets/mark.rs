//! The box of a check box and the ring of a radio button, drawn rather than
//! taken from a font, so that they are the same size set and unset and the
//! same on every platform and renderer.

use crate::widget_kind::PaintCx;
use glassmere_scene::{Primitive, Rect, Scene};

/// The box of a checkbox or the ring of a radio button at the start
/// edge, drawn rather than taken from a font, so that it is the same
/// size set and unset and the same on every platform and renderer.
pub fn paint_mark(cx: &PaintCx<'_>, round: bool, set: bool, scene: &mut Scene) {
    paint_sized(cx, crate::ui::MARK, round, set, scene);
}

/// [`paint_mark`] with a box or ring `side` wide and tall. Its corners and
/// lines keep their share of it.
pub(super) fn paint_sized(cx: &PaintCx<'_>, side: f32, round: bool, set: bool, scene: &mut Scene) {
    let theme = cx.theme();
    let content = cx.content_box();
    let rect = Rect {
        x: if cx.rtl() {
            content.x + content.width - side
        } else {
            content.x
        },
        y: content.y + (content.height - side) / 2.0,
        width: side,
        height: side,
    };
    let (rim, fill, tick) = if cx.enabled() {
        (theme.text_muted, cx.accent(), cx.on_accent())
    } else {
        (
            theme.text_disabled,
            theme.text_disabled,
            theme.control_disabled,
        )
    };
    let radius = if round { side / 2.0 } else { side * 4.0 / 18.0 };
    if set && !round {
        scene.primitives.push(Primitive::Quad {
            rect,
            color: fill,
            radius,
        });
        let point = |dx: f32, dy: f32| glassmere_scene::Point {
            x: rect.x + side * dx,
            y: rect.y + side * dy,
        };
        let mut path = glassmere_scene::Path::new();
        path.move_to(point(0.24, 0.52))
            .line_to(point(0.43, 0.70))
            .line_to(point(0.77, 0.31));
        scene.primitives.push(Primitive::Path {
            path,
            fill: None,
            stroke: Some(glassmere_scene::Stroke {
                width: side / 9.0,
                color: tick,
                ..glassmere_scene::Stroke::default()
            }),
        });
        return;
    }
    // A rim of one and a half pixels: the shape, and the same shape
    // inside it in whatever is behind the control.
    let rim_width = side / 12.0;
    scene.primitives.push(Primitive::Path {
        path: rounded(
            Rect {
                x: rect.x + rim_width / 2.0,
                y: rect.y + rim_width / 2.0,
                width: side - rim_width,
                height: side - rim_width,
            },
            radius - rim_width / 2.0,
        ),
        fill: None,
        stroke: Some(glassmere_scene::Stroke {
            width: rim_width,
            color: if set { fill } else { rim },
            ..glassmere_scene::Stroke::default()
        }),
    });
    if set {
        let dot = side * 0.5;
        scene.primitives.push(Primitive::Quad {
            rect: Rect {
                x: rect.x + (side - dot) / 2.0,
                y: rect.y + (side - dot) / 2.0,
                width: dot,
                height: dot,
            },
            color: fill,
            radius: dot / 2.0,
        });
    }
}

/// The outline of a rectangle with round corners; a circle when `radius` is
/// half its side.
fn rounded(rect: Rect, radius: f32) -> glassmere_scene::Path {
    // How far a cubic's handles reach to follow a quarter circle.
    const ARC: f32 = 0.552_284_8;
    let r = radius.min(rect.width / 2.0).min(rect.height / 2.0);
    let k = r * (1.0 - ARC);
    let (left, top) = (rect.x, rect.y);
    let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
    let point = |x: f32, y: f32| glassmere_scene::Point { x, y };
    let mut path = glassmere_scene::Path::new();
    path.move_to(point(left + r, top))
        .line_to(point(right - r, top))
        .cubic_to(
            point(right - k, top),
            point(right, top + k),
            point(right, top + r),
        )
        .line_to(point(right, bottom - r))
        .cubic_to(
            point(right, bottom - k),
            point(right - k, bottom),
            point(right - r, bottom),
        )
        .line_to(point(left + r, bottom))
        .cubic_to(
            point(left + k, bottom),
            point(left, bottom - k),
            point(left, bottom - r),
        )
        .line_to(point(left, top + r))
        .cubic_to(
            point(left, top + k),
            point(left + k, top),
            point(left + r, top),
        )
        .close();
    path
}
