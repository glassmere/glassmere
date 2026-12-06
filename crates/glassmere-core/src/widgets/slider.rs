//! A slider: a thumb on a track, dragged, pressed or stepped with the keys
//! to a value between a minimum and a maximum. The two thumbs of a range
//! slider are sliders too, each with the whole track as its span.

use crate::app::Handler;
use crate::controls::{Control, ControlUpdate, slider_value, step_decimals};
use crate::ui::{Kind, Response, Ui};
use crate::widget_kind::{PaintCx, WidgetKind};
use crate::{Length, NumericValue, Style};
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use core::ops::RangeInclusive;
use glassmere_scene::{Primitive, Rect, Scene};

impl<'a, M: 'static> Ui<'a, M> {
    /// A slider showing `value` over `range`: a drag sends `on_change` of
    /// the value it reaches, snapped to `step`.
    #[track_caller]
    pub fn slider(
        &mut self,
        label: impl Into<String>,
        value: f64,
        range: RangeInclusive<f64>,
        step: f64,
        on_change: impl Fn(f64) -> M + 'static,
    ) -> Response<'a> {
        let (min, max) = (*range.start(), *range.end());
        if !(min.is_finite() && max.is_finite() && min < max && step.is_finite() && step > 0.0) {
            self.misuse("slider requires finite ordered bounds and a positive step".to_owned());
            return Response::default();
        }
        let key = self.next_key();
        let label = label.into();
        let value = slider_value(value, min, max, step);
        let response = self.control(
            key,
            Kind::Slider,
            format!("{label}: {value:.0$}", step_decimals(step)),
            Style {
                width: Length::Px(280.0),
                // A narrower box takes the track with it, rather than
                // cutting off its end and the thumb there.
                max_width: Length::Percent(1.0),
                height: Length::Px(64.0),
                padding: 10.0,
                ..Style::button()
            },
            Control::Widget(Box::new(SliderWidget {
                label,
                value,
                min,
                max,
                step,
                span: None,
            })),
        );
        self.set_handler(Handler::Map(Box::new(move |update| match update {
            ControlUpdate::Number(number) => Some(on_change(slider_value(number, min, max, step))),
            _ => None,
        })));
        response
    }
}

/// The control of a slider, or of a range slider's thumb when `span` is the
/// whole track it sits on.
pub(crate) fn control(
    label: String,
    value: f64,
    (min, max): (f64, f64),
    step: f64,
    span: Option<(f64, f64)>,
) -> Control {
    Control::Widget(Box::new(SliderWidget {
        label,
        value,
        min,
        max,
        step,
        span,
    }))
}

/// Where a slider's track runs: along the bottom of its box, inset to leave
/// room for the thumb at either end.
pub(crate) fn slider_track(bounds: Rect) -> Rect {
    Rect {
        x: bounds.x + 12.0,
        y: bounds.y + bounds.height - 17.0,
        width: (bounds.width - 24.0).max(1.0),
        height: 4.0,
    }
}

/// What a declared slider holds between declarations; input moves `value`
/// until the next declaration says what it is.
#[derive(Clone, Debug, PartialEq)]
struct SliderWidget {
    label: String,
    value: f64,
    /// The lowest and highest value this slider can be given.
    min: f64,
    max: f64,
    step: f64,
    /// For a thumb of a range slider, the whole range of the track that it
    /// sits on, which `min` and `max` are narrowed from by the other thumb.
    /// A slider of its own has none.
    span: Option<(f64, f64)>,
}

impl WidgetKind for SliderWidget {
    fn label(&self) -> Option<&str> {
        Some(&self.label)
    }

    fn numeric(&self) -> Option<NumericValue> {
        Some(NumericValue {
            value: self.value,
            min: self.min,
            max: self.max,
            step: self.step,
        })
    }

    fn track_span(&self) -> Option<(f64, f64)> {
        self.span
    }

    fn set_number(&mut self, number: f64) -> Option<f64> {
        let next = slider_value(number, self.min, self.max, self.step);
        (next != self.value).then(|| {
            self.value = next;
            next
        })
    }

    /// The track with the part up to the thumb filled, and the thumb. A
    /// range slider's thumb draws only itself, and its own focus ring, on
    /// the track its range slider draws.
    fn paint(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        let theme = cx.theme();
        let (value, span) = (self.value, self.span);
        let (low, high) = span.unwrap_or((self.min, self.max));
        let track = slider_track(cx.bounds());
        let fraction = ((value - low) / (high - low)) as f32;
        let rtl = cx.rtl();
        let thumb = if rtl { 1.0 - fraction } else { fraction };
        let enabled = cx.enabled();
        // A disabled slider is muted as a whole, its filled part included.
        let fill = if enabled {
            theme.accent
        } else {
            theme.text_disabled
        };
        // The thumbs of a range slider sit on the track that the control
        // holding them draws.
        if span.is_none() {
            scene.primitives.push(Primitive::Quad {
                rect: track,
                color: theme.track,
                radius: 2.0,
            });
            scene.primitives.push(Primitive::Quad {
                rect: Rect {
                    x: if rtl {
                        track.x + track.width * thumb
                    } else {
                        track.x
                    },
                    width: track.width * fraction,
                    ..track
                },
                color: fill,
                radius: 2.0,
            });
        } else if cx.focus_ring_shown() {
            scene.primitives.push(Primitive::Quad {
                rect: Rect {
                    x: track.x + track.width * thumb - 9.0,
                    y: track.y - 7.0,
                    width: 18.0,
                    height: 18.0,
                },
                color: theme.focus,
                radius: 9.0,
            });
        }
        let centre = (track.x + track.width * thumb, track.y + track.height / 2.0);
        // Under the pointer the thumb grows a halo in the accent, and a
        // stronger one while it is dragged, as native sliders answer the
        // pointer. The halo stays inside the box the track is inset in.
        let dragged = enabled && cx.captured();
        let hovered = enabled && cx.hovered();
        if dragged || hovered {
            let halo = 12.0;
            scene.primitives.push(Primitive::Quad {
                rect: Rect {
                    x: centre.0 - halo,
                    y: centre.1 - halo,
                    width: halo * 2.0,
                    height: halo * 2.0,
                },
                color: {
                    let accent = theme.accent;
                    glassmere_scene::Color(
                        accent.0,
                        accent.1,
                        accent.2,
                        if dragged { 0x59 } else { 0x33 },
                    )
                },
                radius: halo,
            });
        }
        let size = if dragged || hovered { 8.0 } else { 7.0 };
        scene.primitives.push(Primitive::Quad {
            rect: Rect {
                x: centre.0 - size,
                y: centre.1 - size,
                width: size * 2.0,
                height: size * 2.0,
            },
            color: if enabled {
                theme.thumb
            } else {
                theme.text_muted
            },
            radius: size,
        });
    }
}
