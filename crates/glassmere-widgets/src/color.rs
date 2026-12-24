//! Picking a colour: a panel of swatches, hue, saturation, brightness and
//! opacity sliders and a hex field, as Qt's `QColorDialog`, GTK's colour
//! chooser and the web's `<input type="color">`, and a swatch button that
//! opens it in a popover.

use crate::UiWidgets as _;
// Needed where `core` lacks the method (the MSRV); unused where `core` has it.
#[cfg(not(feature = "std"))]
#[allow(
    unused_imports,
    reason = "newer compilers have these float methods in `core`; older ones, down to the MSRV, need the trait"
)]
use crate::float::DoubleExt as _;
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::Cell;
use glassmere_core::kernel::{
    Control, ControlUpdate, FieldExtra, Handler, Kind, WidgetKey, parse_hex,
};
use glassmere_core::{Button, Length, PopoverOptions, Response, Style, Ui};
use glassmere_scene::Color;

/// The swatches a [`ColorPicker`] offers unless told otherwise.
///
/// # Examples
///
/// ```
/// use glassmere_widgets::{ColorPicker, DEFAULT_SWATCHES};
///
/// // The first six of them, for a narrow picker.
/// let picker = ColorPicker::new("Accent").swatches(DEFAULT_SWATCHES.into_iter().take(6));
/// ```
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

/// What a [`UiWidgets::color_picker`](crate::UiWidgets::color_picker) or
/// [`UiWidgets::color_button`](crate::UiWidgets::color_button) offers.
/// `ui.color_picker("Accent", ..)` is the short form of
/// `ColorPicker::new("Accent")`.
///
/// # Examples
///
/// ```
/// use glassmere_scene::Color;
/// use glassmere_widgets::{ColorPicker, UiWidgets};
/// # use glassmere_core::{Context, MonospaceMeasurer};
/// # use glassmere_scene::Size;
/// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
/// let picker = ColorPicker::new("Accent")
///     .alpha(true)
///     .swatches([Color::rgb(220, 38, 38), Color::rgb(37, 99, 235)]);
/// ui.color_picker(picker, Color::rgb(37, 99, 235), |_color| ());
/// # });
/// ```
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct ColorPicker {
    label: String,
    alpha: bool,
    swatches: Vec<Color>,
    style: Option<Style>,
}

impl Default for ColorPicker {
    fn default() -> Self {
        Self {
            label: String::new(),
            alpha: false,
            swatches: DEFAULT_SWATCHES.to_vec(),
            style: None,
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
    /// the hex field takes `#rgba` and takes and writes `#rrggbbaa`. Without it, a pick is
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

    /// Replaces the default style of the picker's column, which is 280
    /// pixels wide with a gap of 8. Its text is the theme's unless the style
    /// has a `foreground`. The sliders are at most 280 wide, narrower in a
    /// narrower column, and the hex field fills its row; in a
    /// [`color_button`](crate::UiWidgets::color_button) a pixel width sets the
    /// popover's.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

from_text!(ColorPicker);

/// Where the hue, saturation and brightness sliders stand, and the colour.
type Now = Rc<Cell<((f64, f64, f64), Color)>>;

/// `color` as the picker takes it: opaque unless it has an alpha.
fn taken(picker: &ColorPicker, color: Color) -> Color {
    if picker.alpha {
        color
    } else {
        Color(color.0, color.1, color.2, 255)
    }
}

/// Hue in degrees, and saturation and brightness (HSV value) in percent.
fn to_hsv(color: Color) -> (f64, f64, f64) {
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
fn from_hsv(hue: f64, saturation: f64, value: f64, alpha: u8) -> Color {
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

/// Whether sliders standing at `hsv` still stand for `color`, whose saturation
/// is `saturation`: exactly, or as near as their whole steps come to it.
fn stands_for((h, s, v): (f64, f64, f64), color: Color, saturation: f64) -> bool {
    let made = from_hsv(h, s, v, color.3);
    let near = [(made.0, color.0), (made.1, color.1), (made.2, color.2)]
        .iter()
        .all(|(a, b)| a.abs_diff(*b) <= 3);
    made == color || (s == 0.0) == (saturation == 0.0) && near
}

#[track_caller]
pub(crate) fn color_picker<M: 'static>(
    ui: &mut Ui<'_, M>,
    picker: impl Into<ColorPicker>,
    color: Color,
    on_change: impl Fn(Color) -> M + 'static,
) {
    let mut picker = picker.into();
    let color = taken(&picker, color);
    let key = ui.next_key();
    // The sliders stay where the user left them while that is still this
    // colour: RGB is too coarse to give a dark or pale colour's hue back, and
    // has no hue of 360. What the colour leaves undefined (the hue of a grey,
    // the hue and saturation of black) is where those sliders are, too.
    let kept = |part: &str| {
        let slider = WidgetKey::named(part);
        let id = ui.node_under(&[(&key, Kind::Column), (&slider, Kind::Slider)])?;
        ui.slider_number(id)
    };
    let (mut hue, mut saturation, mut value) = to_hsv(color);
    match (kept("$hue"), kept("$saturation"), kept("$brightness")) {
        (Some(h), Some(s), Some(v)) if stands_for((h, s, v), color, saturation) => {
            (hue, saturation, value) = (h, s, v);
        }
        (h, s, _) => {
            if saturation == 0.0 || value == 0.0 {
                hue = h.unwrap_or(hue);
            }
            if value == 0.0 {
                saturation = s.unwrap_or(saturation);
            }
        }
    }
    let on: Rc<dyn Fn(Color) -> M> = Rc::new(on_change);
    // What the sliders and the hex field stand for: a message holds a whole
    // colour, and any of them can have sent one since they were declared. A
    // press on a slider leaves the field, which then sends what was typed.
    let now: Now = Rc::new(Cell::new(((hue, saturation, value), color)));
    let ink = ui.theme().text;
    let mut column = picker.style.take().unwrap_or_else(|| Style {
        width: Length::Px(280.0),
        gap: 8.0,
        ..Style::default()
    });
    // Its text is the theme's, whatever the text around it is coloured.
    column.foreground.get_or_insert(ink);
    let label = picker.label.clone();
    ui.group(key, Kind::Column, column, |ui| {
        if !picker.swatches.is_empty() {
            color_swatches(ui, &picker, color, ink, &on);
        }
        color_sliders(ui, picker.alpha, &now, &on);
        color_code(ui, &picker, &now, ink, &on);
    });
    ui.set_control(Control::ColorPicker { label });
}

/// The row of swatches to choose from; the one that is `color` is marked.
fn color_swatches<M: 'static>(
    ui: &mut Ui<'_, M>,
    picker: &ColorPicker,
    color: Color,
    ink: Color,
    on: &Rc<dyn Fn(Color) -> M>,
) {
    let row = Style {
        gap: 6.0,
        wrap_items: true,
        ..Style::default()
    };
    ui.keyed("$swatches", |ui| {
        ui.row(row, |ui| {
            for (index, swatch) in picker.swatches.iter().enumerate() {
                let swatch = taken(picker, *swatch);
                let chosen = swatch == color;
                let style = Style {
                    width: Length::Px(24.0),
                    height: Length::Px(24.0),
                    padding: 0.0,
                    radius: 4.0,
                    border: if chosen { 2.0 } else { 1.0 },
                    border_color: Some(if chosen {
                        ink
                    } else {
                        Color(ink.0, ink.1, ink.2, 60)
                    }),
                    background: Some(swatch),
                    ..Style::default()
                };
                ui.keyed(format!("{index}"), |ui| {
                    ui.button(Button::new("").style(style).on_click(on(swatch)));
                    ui.tooltip(swatch.hex());
                });
            }
        });
    });
}

/// The sliders of hue, saturation, brightness and, when the picker has an
/// alpha, opacity.
fn color_sliders<M: 'static>(
    ui: &mut Ui<'_, M>,
    has_alpha: bool,
    now: &Now,
    on: &Rc<dyn Fn(Color) -> M>,
) {
    let ((hue, saturation, value), Color(.., alpha)) = now.get();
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
        if slot == 3 && !has_alpha {
            break;
        }
        let name = ui.tr(message);
        let on = on.clone();
        let now = now.clone();
        ui.keyed(part, |ui| {
            ui.slider(name, shown, 0.0..=max, 1.0, move |next| {
                let ((mut h, mut s, mut v), mut color) = now.get();
                match slot {
                    0 => h = next,
                    1 => s = next,
                    2 => v = next,
                    _ => color.3 = (next * 255.0 / 100.0).round().clamp(0.0, 255.0) as u8,
                }
                if slot < 3 {
                    color = from_hsv(h, s, v, color.3);
                }
                now.set(((h, s, v), color));
                on(color)
            });
        });
    }
}

/// The row with the preview of the colour and the field of its hex code.
fn color_code<M: 'static>(
    ui: &mut Ui<'_, M>,
    picker: &ColorPicker,
    now: &Now,
    ink: Color,
    on: &Rc<dyn Fn(Color) -> M>,
) {
    let (_, color) = now.get();
    let row = Style {
        width: Length::Percent(1.0),
        gap: 8.0,
        align_items: glassmere_core::Align::Center,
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
                        border_color: Some(Color(ink.0, ink.1, ink.2, 60)),
                        background: Some(color),
                        ..Style::default()
                    },
                    |_| {},
                );
            });
            // What was typed stays while the field has focus, whether
            // or not it is a colour yet, and is read on Enter or when the
            // field is left; the field then shows the colour in full.
            let field = ui
                .node_under(&[(&WidgetKey::named("$hex"), Kind::TextInput)])
                .and_then(|id| ui.field_draft(id));
            let (text, drafting) = match field {
                Some(text) => (text, true),
                None => (color.hex(), false),
            };
            let (on, now) = (on.clone(), now.clone());
            let alpha_allowed = picker.alpha;
            let name = ui.tr("glassmere-color-hex");
            let style = Style {
                width: Length::Auto,
                grow: 1.0,
                ..Ui::<M>::field_style()
            };
            ui.text_field(
                WidgetKey::named("$hex"),
                name,
                &text,
                "",
                style,
                FieldExtra {
                    draft: drafting,
                    commit: true,
                    ..FieldExtra::default()
                },
            );
            // Text that is no colour sends nothing.
            ui.set_handler(Handler::Field {
                change: Some(Box::new(move |update| match update {
                    ControlUpdate::Text(text) => {
                        let (_, Color(.., alpha)) = now.get();
                        parse_hex(&text, alpha_allowed, alpha).map(|typed| {
                            now.set((to_hsv(typed), typed));
                            on(typed)
                        })
                    }
                    _ => None,
                })),
                submit: None,
            });
        });
    });
}

#[track_caller]
pub(crate) fn color_button<'a, M: 'static>(
    ui: &mut Ui<'a, M>,
    picker: impl Into<ColorPicker>,
    color: Color,
    open: bool,
    on_open: impl Fn(bool) -> M + 'static,
    on_change: impl Fn(Color) -> M + 'static,
) -> Response<'a> {
    let picker = picker.into();
    let color = taken(&picker, color);
    let ink = ui.theme().text;
    let style = Style {
        width: Length::Px(44.0),
        height: Length::Px(32.0),
        padding: 0.0,
        radius: 6.0,
        border: 1.0,
        border_color: Some(Color(ink.0, ink.1, ink.2, 90)),
        background: Some(color),
        align_self: Some(glassmere_core::Align::Center),
        ..Style::default()
    };
    let response = ui.button(Button::new("").style(style).on_click(on_open(!open)));
    let name = if picker.label.is_empty() {
        color.hex()
    } else {
        format!("{} {}", picker.label, color.hex())
    };
    ui.tooltip(name);
    // The picker's 280 pixels and the popover's padding of 12 on each side.
    let options = PopoverOptions {
        width: match picker.style.as_ref().map(|style| style.width) {
            Some(Length::Px(width)) => Length::Px(width + 24.0),
            _ => Length::Px(304.0),
        },
        ..PopoverOptions::default()
    };
    ui.popover(open, options, on_open, |ui| {
        color_picker(ui, picker, color, on_change);
    });
    response
}
