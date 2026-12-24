//! A slider: a thumb on a track, dragged, pressed or stepped with the keys
//! to a value between a minimum and a maximum. The two thumbs of a range
//! slider are sliders too, each with the whole track as its span. The
//! kernel maps a press or a key to a number; the slider keeps it in range.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use core::ops::RangeInclusive;
use glassmere_core::kernel::{
    Control, ControlUpdate, Element, Handler, Kind, PaintCx, SLIDER_INSET, WidgetKind,
    slider_track, slider_value, step_decimals,
};
use glassmere_core::{Length, NumericValue, Response, Style, Ui};
use glassmere_scene::{Primitive, Rect, Scene};

/// A slider. `ui.slider("Volume", value, range, step, Msg::Volume)` is
/// [`UiWidgets::slider_with`](crate::UiWidgets::slider_with) with
/// `Slider::new("Volume")`. The label names the slider and is written with
/// its value.
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct Slider {
    label: String,
    style: Option<Style>,
}

impl Slider {
    /// A slider with a label.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            style: None,
        }
    }

    /// Replaces the default style: 280 by 64 pixels, narrower in a narrower
    /// box, with a padding of 10 around the label and the track.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

from_text!(Slider);

/// How many decimals write `values` of a slider from `min` to `max`: those of
/// its steps and of `min`, which they count from, and at `max`, which may lie
/// between two steps, those of `max`. Not those of the value, in which the
/// rounding errors of its steps add up.
fn decimals(values: &[f64], min: f64, max: f64, step: f64) -> usize {
    let decimals = step_decimals(step).max(step_decimals(min));
    if values.contains(&max) {
        decimals.max(step_decimals(max))
    } else {
        decimals
    }
}

/// `value` with `decimals`, without the sign of a zero that rounding left.
fn written(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    match text.strip_prefix('-') {
        Some(zero) if zero.bytes().all(|byte| matches!(byte, b'0' | b'.')) => zero.into(),
        _ => text,
    }
}

/// What a slider writes over its track: `label` and the value, or the value
/// alone without a label.
fn caption(label: &str, value: String) -> String {
    if label.is_empty() {
        value
    } else {
        format!("{label}: {value}")
    }
}

/// The style of a slider that has none of its own.
fn track_style() -> Style {
    Style {
        width: Length::Px(280.0),
        // A narrower box takes the track with it, rather than
        // cutting off its end and the thumb there.
        max_width: Length::Percent(1.0),
        height: Length::Px(64.0),
        padding: SLIDER_INSET,
        ..Style::button()
    }
}

/// A slider with two thumbs. `ui.range_slider("Price", low..=high, range,
/// step, Msg::Price)` is the short form of `RangeSlider::new("Price")`; the
/// label is written above the track, and names each thumb as "Price minimum"
/// and "Price maximum".
///
/// # Examples
///
/// ```
/// use glassmere_core::Style;
/// use glassmere_widgets::{RangeSlider, UiWidgets};
/// # use glassmere_core::{Context, MonospaceMeasurer};
/// # use glassmere_scene::Size;
/// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
/// let price = RangeSlider::new("Price").style(Style::default().padding(4.0));
/// ui.range_slider(price, 20.0..=60.0, 0.0..=100.0, 5.0, |_range| ());
/// # });
/// ```
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct RangeSlider {
    label: String,
    style: Option<Style>,
}

impl RangeSlider {
    /// A range slider. The label is written above the track and names the two
    /// thumbs.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            style: None,
        }
    }

    /// Replaces the default style, which is 280 by 64 pixels, narrower in a
    /// narrower box, with the caption in its padding. The thumbs fill the
    /// box, so give it a size.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

from_text!(RangeSlider);

#[track_caller]
pub(crate) fn slider<'a, M: 'static>(
    ui: &mut Ui<'a, M>,
    label: impl Into<String>,
    value: f64,
    range: RangeInclusive<f64>,
    step: f64,
    on_change: impl Fn(f64) -> M + 'static,
) -> Response<'a> {
    slider_with(ui, Slider::new(label), value, range, step, on_change)
}

#[track_caller]
pub(crate) fn slider_with<'a, M: 'static>(
    ui: &mut Ui<'a, M>,
    slider: impl Into<Slider>,
    value: f64,
    range: RangeInclusive<f64>,
    step: f64,
    on_change: impl Fn(f64) -> M + 'static,
) -> Response<'a> {
    let (min, max) = (*range.start(), *range.end());
    if !(min.is_finite() && max.is_finite() && min < max && step.is_finite() && step > 0.0) {
        ui.misuse(format!(
            "slider requires finite ordered bounds and a positive step (min {min}, max {max}, step {step})"
        ));
        return Response::default();
    }
    let slider = slider.into();
    let key = ui.next_key();
    let label = slider.label;
    let value = slider_value(value, min, max, step);
    let response = ui.control(
        key,
        Kind::Slider,
        caption(&label, written(value, decimals(&[value], min, max, step))),
        slider.style.unwrap_or_else(track_style),
        Control::Widget(Box::new(SliderWidget {
            label,
            value,
            min,
            max,
            step,
            span: None,
        })),
    );
    ui.set_handler(Handler::Map(Box::new(move |update| match update {
        ControlUpdate::Number(number) => Some(on_change(slider_value(number, min, max, step))),
        _ => None,
    })));
    response
}

#[track_caller]
pub(crate) fn range_slider<'a, M: 'static>(
    ui: &mut Ui<'a, M>,
    slider: impl Into<RangeSlider>,
    value: RangeInclusive<f64>,
    range: RangeInclusive<f64>,
    step: f64,
    on_change: impl Fn(RangeInclusive<f64>) -> M + 'static,
) -> Response<'a> {
    let (min, max) = (*range.start(), *range.end());
    if !(min.is_finite() && max.is_finite() && min < max && step.is_finite() && step > 0.0) {
        ui.misuse(format!(
            "range_slider requires finite ordered bounds and a positive step (min {min}, max {max}, step {step})"
        ));
        return Response::default();
    }
    let slider = slider.into();
    let accent = slider.style.as_ref().and_then(|style| style.accent_color);
    let key = ui.next_key();
    let mut low = slider_value(*value.start(), min, max, step);
    let mut high = slider_value(*value.end(), min, max, step);
    if low > high {
        core::mem::swap(&mut low, &mut high);
    }
    let on_change = alloc::rc::Rc::new(on_change);
    // Where the ends are: a message holds both, and either can have moved
    // since they were declared.
    let ends = alloc::rc::Rc::new(core::cell::Cell::new((low, high)));
    let element = Element {
        text: {
            let decimals = decimals(&[low, high], min, max, step);
            let (low, high) = (written(low, decimals), written(high, decimals));
            caption(&slider.label, format!("{low} \u{2013} {high}"))
        },
        style: slider.style.unwrap_or_else(track_style),
        enabled: ui.enabled,
        control: Control::RangeSlider {
            label: slider.label.clone(),
        },
        ..Element::new(key, Kind::RangeSlider)
    };
    ui.declare_with(element, |inner| {
        // Each thumb can reach as far as the other, and covers the whole
        // box so that the track is one place to press.
        for (name, message, thumb, reach, is_low) in [
            (
                "$minimum",
                "glassmere-range-minimum",
                low,
                (min, high),
                true,
            ),
            (
                "$maximum",
                "glassmere-range-maximum",
                high,
                (low, max),
                false,
            ),
        ] {
            inner.keyed(name, |ui| {
                let key = ui.next_key();
                let label = ui.tr_args(message, &[("name", slider.label.as_str().into())]);
                ui.push(Element {
                    // The thumb draws its halo in the accent of the slider.
                    style: Style {
                        width: Length::Percent(1.0),
                        height: Length::Percent(1.0),
                        accent_color: accent,
                        ..Style::default().offset(0.0, 0.0)
                    },
                    enabled: ui.enabled,
                    control: Control::Widget(Box::new(SliderWidget {
                        label,
                        value: thumb,
                        min: reach.0,
                        max: reach.1,
                        step,
                        span: Some((min, max)),
                    })),
                    ..Element::new(key, Kind::Slider)
                });
                let on_change = alloc::rc::Rc::clone(&on_change);
                let ends = alloc::rc::Rc::clone(&ends);
                ui.set_handler(Handler::Map(Box::new(move |update| match update {
                    ControlUpdate::Number(number) => {
                        let (mut low, mut high) = ends.get();
                        if is_low {
                            low = slider_value(number, min, high, step);
                        } else {
                            high = slider_value(number, low, max, step);
                        }
                        ends.set((low, high));
                        Some(on_change(low..=high))
                    }
                    _ => None,
                })));
            });
        }
    })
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
        // A disabled slider is muted as a whole, its filled part included,
        // and its groove is the control's colour: `text_disabled` is lighter
        // than the light theme's `track`.
        let (groove, fill) = if enabled {
            (theme.track, cx.accent())
        } else {
            (theme.control, theme.text_disabled)
        };
        // The thumbs of a range slider sit on the track that the control
        // holding them draws.
        if span.is_none() {
            scene.primitives.push(Primitive::Quad {
                rect: track,
                color: groove,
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
        // pointer. The halo stays inside the slider's box, which is where the
        // renderer repaints it from: at either end of the track it is cut
        // short by the box's edge, 2 px of its 12.
        let dragged = enabled && cx.captured();
        let hovered = enabled && cx.hovered();
        if dragged || hovered {
            let halo = 12.0;
            let bounds = cx.bounds();
            let left = (centre.0 - halo).max(bounds.x);
            let right = (centre.0 + halo).min(bounds.x + bounds.width);
            scene.primitives.push(Primitive::Quad {
                rect: Rect {
                    x: left,
                    y: centre.1 - halo,
                    width: right - left,
                    height: halo * 2.0,
                },
                color: {
                    let accent = cx.accent();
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
        // The thumb grows under the pointer and is pressed in while held,
        // so a press never looks like a hover.
        let size = if dragged {
            6.0
        } else if hovered {
            8.0
        } else {
            7.0
        };
        scene.primitives.push(Primitive::Quad {
            rect: Rect {
                x: centre.0 - size,
                y: centre.1 - size,
                width: size * 2.0,
                height: size * 2.0,
            },
            color: if !enabled {
                theme.text_muted
            } else if theme.thumb == theme.accent {
                cx.accent()
            } else {
                theme.thumb
            },
            radius: size,
        });
    }
}
