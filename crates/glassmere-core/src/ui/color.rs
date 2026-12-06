//! Picking a colour: a panel of swatches, hue, saturation, brightness and
//! opacity sliders and a hex field, as Qt's `QColorDialog`, GTK's colour
//! chooser and the web's `<input type="color">`, and a swatch button that
//! opens it in a popover.

use super::controls::FieldExtra;
use super::*;
use crate::app::Handler;
// Needed where `core` lacks the method (the MSRV); unused where `core` has it.
#[cfg(not(feature = "std"))]
#[allow(
    unused_imports,
    reason = "newer compilers have these float methods in `core`; older ones, down to the MSRV, need the trait"
)]
use crate::float::DoubleExt as _;
use crate::{Length, PopoverOptions};
use alloc::format;
use alloc::rc::Rc;
use alloc::vec::Vec;

/// The swatches a [`ColorPicker`] offers unless told otherwise.
pub const DEFAULT_SWATCHES: [Color; 12] = [
    Color::rgb(0, 0, 0),
    Color::rgb(255, 255, 255),
    Color::rgb(128, 128, 128),
    Color::rgb(220, 38, 38),
    Color::rgb(234, 88, 12),
    Color::rgb(234, 179, 8),
    Color::rgb(22, 163, 74),
    Color::rgb(13, 148, 136),
    Color::rgb(37, 99, 235),
    Color::rgb(79, 70, 229),
    Color::rgb(147, 51, 234),
    Color::rgb(219, 39, 119),
];

/// What a [`Ui::color_picker`] or [`Ui::color_button`] offers.
/// `ui.color_picker("Accent", ..)` is the short form of
/// `ColorPicker::new("Accent")`.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorPicker {
    pub(crate) label: String,
    pub(crate) alpha: bool,
    pub(crate) swatches: Vec<Color>,
}

impl Default for ColorPicker {
    fn default() -> Self {
        Self {
            label: String::new(),
            alpha: false,
            swatches: DEFAULT_SWATCHES.to_vec(),
        }
    }
}

impl ColorPicker {
    /// A picker named `label` for assistive technology, of opaque colours,
    /// with the [`DEFAULT_SWATCHES`].
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            ..Self::default()
        }
    }

    /// Whether the colour can be see-through: adds an opacity slider, and
    /// the hex field takes and writes `#rrggbbaa`. Without it, a pick is
    /// always opaque.
    pub fn alpha(mut self, alpha: bool) -> Self {
        self.alpha = alpha;
        self
    }

    /// The colours offered as one-click swatches, in place of the
    /// [`DEFAULT_SWATCHES`]; none leaves the row out.
    pub fn swatches(mut self, swatches: impl IntoIterator<Item = Color>) -> Self {
        self.swatches = swatches.into_iter().collect();
        self
    }
}

from_text!(ColorPicker);

/// Hue in degrees, and saturation and brightness (HSV value) in percent.
pub(crate) fn to_hsv(color: Color) -> (f64, f64, f64) {
    let [r, g, b] = [color.0, color.1, color.2].map(|c| f64::from(c) / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let saturation = if max == 0.0 { 0.0 } else { delta / max };
    (hue, saturation * 100.0, max * 100.0)
}

/// The colour of a hue in degrees and a saturation and brightness in
/// percent, with `alpha`.
pub(crate) fn from_hsv(hue: f64, saturation: f64, value: f64, alpha: u8) -> Color {
    let hue = hue.rem_euclid(360.0);
    let (s, v) = (
        (saturation / 100.0).clamp(0.0, 1.0),
        (value / 100.0).clamp(0.0, 1.0),
    );
    let chroma = v * s;
    let x = chroma * (1.0 - ((hue / 60.0).rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match (hue / 60.0) as u32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = v - chroma;
    let channel = |c: f64| ((c + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color(channel(r), channel(g), channel(b), alpha)
}

/// `#rgb`, `#rrggbb` or, with `alpha`, `#rrggbbaa`, with or without the `#`
/// and in either case. A colour written without its alpha takes `opacity`.
pub(crate) fn parse_hex(text: &str, alpha: bool, opacity: u8) -> Option<Color> {
    let digits = text.trim();
    let digits = digits.strip_prefix('#').unwrap_or(digits);
    if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    match digits.len() {
        3 => {
            let short = |at: usize| {
                u8::from_str_radix(&digits[at..=at], 16)
                    .ok()
                    .map(|c| c * 17)
            };
            Some(Color(short(0)?, short(1)?, short(2)?, opacity))
        }
        6 => Some(Color(byte(0)?, byte(2)?, byte(4)?, opacity)),
        8 if alpha => Some(Color(byte(0)?, byte(2)?, byte(4)?, byte(6)?)),
        _ => None,
    }
}

impl<'a, M: 'static> Ui<'a, M> {
    /// A colour chooser showing `color`: a row of swatches, sliders for hue,
    /// saturation and brightness (and opacity, with
    /// [`ColorPicker::alpha`]), and a hex field beside a preview. Every
    /// change sends `on_change` with the new colour; the hex field sends
    /// only text that reads as a colour, and keeps what is typed as typed
    /// while it has focus. Each part is a control of its own, reached with Tab and named
    /// for assistive technology.
    ///
    /// The hue and saturation a grey or black colour has no trace of are
    /// kept by the picker, so dragging brightness to 0 and back returns to
    /// the colour it left.
    #[track_caller]
    pub fn color_picker(
        &mut self,
        picker: impl Into<ColorPicker>,
        color: Color,
        on_change: impl Fn(Color) -> M + 'static,
    ) {
        let picker = picker.into();
        let color = if picker.alpha {
            color
        } else {
            Color(color.0, color.1, color.2, 255)
        };
        let key = self.next_key();
        // What the colour leaves undefined (the hue of a grey, the hue and
        // saturation of black) is where the user left those sliders.
        let panel = self.context.child(self.parent, &key, Kind::Column);
        let kept = |part: &str| {
            let id = self
                .context
                .child(panel, &WidgetKey::named(part), Kind::Slider)?;
            self.context.slider_number(id)
        };
        let (mut hue, mut saturation, value) = to_hsv(color);
        if saturation == 0.0 || value == 0.0 {
            hue = kept("$hue").unwrap_or(hue);
        }
        if value == 0.0 {
            saturation = kept("$saturation").unwrap_or(saturation);
        }
        let on: Rc<dyn Fn(Color) -> M> = Rc::new(on_change);
        let theme = self.theme().clone();
        let alpha = color.3;
        // Its text is the theme's, whatever the text around it is coloured.
        let column = Style {
            width: Length::Px(280.0),
            gap: 8.0,
            foreground: Some(theme.text),
            ..Style::default()
        };
        let label = picker.label.clone();
        self.group(key, Kind::Column, column, |ui| {
            if !picker.swatches.is_empty() {
                let row = Style {
                    gap: 6.0,
                    wrap_items: true,
                    ..Style::default()
                };
                ui.keyed("$swatches", |ui| {
                    ui.row(row, |ui| {
                        for (index, swatch) in picker.swatches.iter().enumerate() {
                            let swatch = if picker.alpha {
                                *swatch
                            } else {
                                Color(swatch.0, swatch.1, swatch.2, 255)
                            };
                            let chosen = swatch == color;
                            let style = Style {
                                width: Length::Px(24.0),
                                height: Length::Px(24.0),
                                padding: 0.0,
                                radius: 4.0,
                                border: if chosen { 2.0 } else { 1.0 },
                                border_color: Some(if chosen {
                                    theme.text
                                } else {
                                    Color(theme.text.0, theme.text.1, theme.text.2, 60)
                                }),
                                background: Some(swatch),
                                ..Style::default()
                            };
                            ui.keyed(format!("{index}"), |ui| {
                                ui.button(Button::new("").style(style).on_click(on(swatch)));
                                ui.tooltip(swatch.hex());
                            });
                        }
                    })
                });
            }
            let sliders: [(&str, &str, f64, f64); 4] = [
                ("$hue", "glassmere-color-hue", hue.round(), 360.0),
                (
                    "$saturation",
                    "glassmere-color-saturation",
                    saturation.round(),
                    100.0,
                ),
                (
                    "$brightness",
                    "glassmere-color-brightness",
                    value.round(),
                    100.0,
                ),
                (
                    "$opacity",
                    "glassmere-color-opacity",
                    (f64::from(alpha) * 100.0 / 255.0).round(),
                    100.0,
                ),
            ];
            for (slot, (part, message, shown, max)) in sliders.into_iter().enumerate() {
                if slot == 3 && !picker.alpha {
                    break;
                }
                let name = ui.context.tr(message, &[]);
                let on = on.clone();
                let (h, s, v) = (hue, saturation, value);
                ui.keyed(part, |ui| {
                    ui.slider(name, shown, 0.0..=max, 1.0, move |next| {
                        on(match slot {
                            0 => from_hsv(next, s, v, alpha),
                            1 => from_hsv(h, next, v, alpha),
                            2 => from_hsv(h, s, next, alpha),
                            _ => {
                                let mut color = from_hsv(h, s, v, alpha);
                                color.3 = (next * 255.0 / 100.0).round().clamp(0.0, 255.0) as u8;
                                color
                            }
                        })
                    });
                });
            }
            let row = Style {
                width: Length::Percent(1.0),
                gap: 8.0,
                align_items: crate::Align::Center,
                ..Style::default()
            };
            ui.keyed("$code", |ui| {
                ui.row(row, |ui| {
                    ui.keyed("$preview", |ui| {
                        ui.container(
                            Style {
                                width: Length::Px(44.0),
                                height: Length::Px(44.0),
                                radius: 6.0,
                                border: 1.0,
                                border_color: Some(Color(
                                    theme.text.0,
                                    theme.text.1,
                                    theme.text.2,
                                    60,
                                )),
                                background: Some(color),
                                ..Style::default()
                            },
                            |_| {},
                        )
                    });
                    // What was typed stays while the field has focus, whether
                    // or not it is a colour yet; leaving the field drops it.
                    let field = ui
                        .context
                        .child(ui.parent, &WidgetKey::named("$hex"), Kind::TextInput)
                        .and_then(|id| ui.context.field_state(id));
                    let (text, drafting) = match field {
                        Some(state) if state.focused && state.draft => (state.text, true),
                        _ => (color.hex(), false),
                    };
                    let on = on.clone();
                    let alpha_allowed = picker.alpha;
                    let name = ui.context.tr("glassmere-color-hex", &[]);
                    let style = Style {
                        width: Length::Auto,
                        grow: 1.0,
                        ..Self::field_style()
                    };
                    ui.text_field(
                        WidgetKey::named("$hex"),
                        name,
                        &text,
                        "",
                        style,
                        FieldExtra {
                            draft: drafting,
                            ..FieldExtra::default()
                        },
                    );
                    // Text that is not a colour yet sends nothing.
                    ui.set_handler(Handler::Field {
                        change: Some(Box::new(move |update| match update {
                            ControlUpdate::Text(text) => {
                                parse_hex(&text, alpha_allowed, alpha).map(|typed| on(typed))
                            }
                            _ => None,
                        })),
                        submit: None,
                    });
                });
            });
        });
        self.set_control(Control::ColorPicker { label });
    }

    /// A swatch of `color` that opens a [`color_picker`](Self::color_picker)
    /// in a popover below it while `open`. A click on the swatch sends
    /// `on_open(!open)`, and Escape or a press outside sends
    /// `on_open(false)`, as [`popover`](Self::popover) does. Its accessible
    /// name is the picker's label and the colour's hex code, which is also
    /// its tooltip.
    #[track_caller]
    pub fn color_button(
        &mut self,
        picker: impl Into<ColorPicker>,
        color: Color,
        open: bool,
        on_open: impl Fn(bool) -> M + 'static,
        on_change: impl Fn(Color) -> M + 'static,
    ) -> Response<'a> {
        let picker = picker.into();
        let theme = self.theme().clone();
        let style = Style {
            width: Length::Px(44.0),
            height: Length::Px(32.0),
            padding: 0.0,
            radius: 6.0,
            border: 1.0,
            border_color: Some(Color(theme.text.0, theme.text.1, theme.text.2, 90)),
            background: Some(color),
            align_self: Some(crate::Align::Center),
            ..Style::default()
        };
        let response = self.button(Button::new("").style(style).on_click(on_open(!open)));
        let name = if picker.label.is_empty() {
            color.hex()
        } else {
            format!("{} {}", picker.label, color.hex())
        };
        self.tooltip(name);
        let options = PopoverOptions {
            width: Length::Px(304.0),
            ..PopoverOptions::default()
        };
        self.popover(open, options, on_open, |ui| {
            ui.color_picker(picker, color, on_change);
        });
        response
    }
}
