//! A progress bar: how far some work is, or a segment that keeps moving
//! while the work cannot say.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use core::time::Duration;
use glassmere_core::Ui;
use glassmere_core::kernel::Control;
use glassmere_core::kernel::{Element, Kind};
use glassmere_core::kernel::{PaintCx, WidgetKind};
use glassmere_core::{Length, NumericValue, Role, Style, Theme};
use glassmere_scene::{Color, Primitive, Rect, Scene};

/// A progress bar. `ui.progress("Upload", Some(0.4))` is the short form of
/// `Progress::new("Upload")`; the label is what a screen reader announces, and
/// is not drawn.
///
/// # Examples
///
/// ```
/// use glassmere_core::Style;
/// use glassmere_widgets::{Progress, UiWidgets};
/// # use glassmere_core::{Context, MonospaceMeasurer};
/// # use glassmere_scene::Size;
/// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
/// let upload = Progress::new("Upload").style(Style::default().padding(4.0));
/// ui.progress(upload, Some(0.4));
/// # });
/// ```
#[derive(Clone, Debug, Default)]
#[must_use]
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

/// A progress bar: `Some(fraction)` fills that share of it, clamped to
/// `0.0..=1.0`, and `None` shows a segment that keeps moving, for work
/// that cannot say how far it is. It is read as a progress bar with a
/// percentage in the first case and without a value in the second.
#[track_caller]
pub(crate) fn progress<M: 'static>(
    ui: &mut Ui<'_, M>,
    progress: impl Into<Progress>,
    value: Option<f64>,
) {
    let progress = progress.into();
    let key = ui.next_key();
    let value = value.map(|fraction| {
        if fraction.is_nan() {
            0.0
        } else {
            fraction.clamp(0.0, 1.0)
        }
    });
    ui.push(Element {
        style: progress.style.unwrap_or(Style {
            width: Length::Px(280.0),
            height: Length::Px(8.0),
            radius: 4.0,
            ..Style::default()
        }),
        enabled: ui.enabled,
        control: Control::Widget(Box::new(ProgressWidget {
            label: progress.label,
            value,
        })),
        ..Element::new(key, Kind::Widget)
    });
}

/// What a declared progress bar holds between declarations: the fraction
/// done, from 0 to 1, or `None` while the work cannot tell.
#[derive(Clone, Debug, PartialEq)]
struct ProgressWidget {
    label: String,
    value: Option<f64>,
}

impl WidgetKind for ProgressWidget {
    fn name(&self) -> &'static str {
        "Progress"
    }

    fn label(&self) -> Option<&str> {
        Some(&self.label)
    }

    fn role(&self) -> Option<Role> {
        Some(Role::ProgressBar)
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

    // A disabled bar is filled in `text_disabled`, which is lighter than the
    // light theme's `track`.
    fn background(
        &self,
        theme: &Theme,
        enabled: bool,
        _hovered: bool,
        _pressed: bool,
    ) -> Option<Color> {
        Some(if enabled { theme.track } else { theme.control })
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
