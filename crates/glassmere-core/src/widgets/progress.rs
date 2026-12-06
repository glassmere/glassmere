//! A progress bar: how far some work is, or a segment that keeps moving
//! while the work cannot say.

use crate::controls::Control;
use crate::ui::{Element, Kind, Ui, from_text};
use crate::widget_kind::{PaintCx, WidgetKind};
use crate::{Length, NumericValue, Style};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use core::time::Duration;
use glassmere_scene::{Primitive, Rect, Scene};

/// A progress bar. `ui.progress("Upload", Some(0.4))` is the short form of
/// `Progress::new("Upload")`; the label is what a screen reader announces, and
/// is not drawn.
#[derive(Clone, Debug, Default)]
pub struct Progress {
    label: String,
    style: Option<Style>,
}

impl Progress {
    /// A progress bar. The label is what a screen reader announces, and is not
    /// drawn.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            style: None,
        }
    }

    /// Replaces the default style, which is a bar 280 wide and 8 high. The
    /// style's background is the track, its foreground is the filled part,
    /// and its radius rounds both ends.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

from_text!(Progress);

impl<'a, M: 'static> Ui<'a, M> {
    /// A progress bar: `Some(fraction)` fills that share of it, clamped to
    /// `0.0..=1.0`, and `None` shows a segment that keeps moving, for work
    /// that cannot say how far it is. It is read as a progress bar with a
    /// percentage in the first case and without a value in the second.
    #[track_caller]
    pub fn progress(&mut self, progress: impl Into<Progress>, value: Option<f64>) {
        let progress = progress.into();
        let key = self.next_key();
        let value = value.map(|fraction| {
            if fraction.is_nan() {
                0.0
            } else {
                fraction.clamp(0.0, 1.0)
            }
        });
        self.push(Element {
            style: progress.style.unwrap_or(Style {
                width: Length::Px(280.0),
                height: Length::Px(8.0),
                radius: 4.0,
                ..Style::default()
            }),
            enabled: self.enabled,
            control: Control::Widget(Box::new(ProgressWidget {
                label: progress.label,
                value,
            })),
            ..Element::new(key, Kind::Progress)
        });
    }
}

/// What a declared progress bar holds between declarations: the fraction
/// done, from 0 to 1, or `None` while the work cannot tell.
#[derive(Clone, Debug, PartialEq)]
struct ProgressWidget {
    label: String,
    value: Option<f64>,
}

impl WidgetKind for ProgressWidget {
    fn label(&self) -> Option<&str> {
        Some(&self.label)
    }

    fn busy(&self) -> bool {
        self.value.is_none()
    }

    fn value(&self) -> Option<String> {
        self.value.map(|value| format!("{:.0}%", value * 100.0))
    }

    fn numeric(&self) -> Option<NumericValue> {
        self.value.map(|value| NumericValue {
            value: value * 100.0,
            min: 0.0,
            max: 100.0,
            step: 1.0,
        })
    }

    fn paint(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        let (value, radius) = (self.value, cx.radius());
        let bounds = cx.bounds();
        let (offset, width) = match value {
            Some(fraction) => (0.0, bounds.width * fraction as f32),
            None => {
                let segment = bounds.width * 0.4;
                // Out of the box at one end and in at the other, easing
                // at both so that it does not look mechanical.
                let phase = cx.busy_phase(Duration::from_millis(1400));
                let eased = if cx.reduced_motion() {
                    0.5
                } else {
                    phase * phase * (3.0 - 2.0 * phase)
                };
                ((bounds.width + segment) * eased - segment, segment)
            }
        };
        // Both measured from the start edge.
        let (from, to) = (offset.max(0.0), (offset + width).min(bounds.width));
        if to <= from {
            return;
        }
        let rtl = cx.rtl();
        let span = |from: f32, width: f32| Rect {
            x: if rtl {
                bounds.x + bounds.width - from - width
            } else {
                bounds.x + from
            },
            width,
            ..bounds
        };
        let radius = radius.min(bounds.height / 2.0).min(bounds.width / 2.0);
        // A part shorter than its round ends is cut from a whole pill:
        // squared off, it would stick out of the track's round end.
        let whole = (to - from).max(radius * 2.0);
        let at = if to < bounds.width { from } else { to - whole };
        let cut = whole > to - from;
        if cut {
            scene
                .primitives
                .push(Primitive::PushClip(span(from, to - from)));
        }
        scene.primitives.push(Primitive::Quad {
            rect: span(at, whole),
            color: cx.busy_color(),
            radius,
        });
        if cut {
            scene.primitives.push(Primitive::PopClip);
        }
    }
}
