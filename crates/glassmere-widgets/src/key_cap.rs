//! A key cap: a keyboard shortcut written in a small bordered box, to put
//! beside the label inside `Ui::button_with`.

use alloc::boxed::Box;
use alloc::string::String;
use glassmere_core::kernel::{Control, Element, Kind, PaintCx, WidgetFlags, WidgetKind};
use glassmere_core::{Role, Shortcut, Style, TextWrap, Ui};
use glassmere_scene::{Color, Path, Primitive, Rect, Scene, Stroke};

/// A shortcut written as a key cap. `ui.key_cap("F2")` is the short form of
/// `KeyCap::new("F2")`, and a [`Shortcut`] makes one with `KeyCap::from(&shortcut)`,
/// written as a menu writes it (`Ctrl+S`).
///
/// The cap draws its text and a 1 px border in the ink of the widget it is
/// in, so in a button it has the contrast of the button's text in every state,
/// disabled included. Its text is a little smaller than the plain text. The
/// `border_color` and `border` of a [`style`](Self::style) replace the colour
/// and the width of that border, and its `background` fills the cap.
///
/// # Examples
///
/// ```
/// use glassmere_core::{Button, Style};
/// use glassmere_widgets::UiWidgets;
/// # use glassmere_core::{Context, MonospaceMeasurer};
/// # use glassmere_scene::Size;
/// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
/// ui.button_with(Button::new("Edit"), |ui| {
///     ui.label("Edit");
///     ui.key_cap("F2");
/// });
/// # });
/// ```
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct KeyCap {
    text: String,
    style: Option<Style>,
}

impl KeyCap {
    /// A key cap that shows `text`.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            style: None,
        }
    }

    /// Replaces the default style: 3 px of padding, a radius of 4 and text
    /// 15% smaller than the theme's. A style with no foreground takes the
    /// ink of the widget it is in; its `radius` shapes the border. A
    /// `border_color` keeps its colour in every state; a `border` over 0 is
    /// the border's width, which is 1 px otherwise.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

from_text!(KeyCap);

impl From<&Shortcut> for KeyCap {
    fn from(shortcut: &Shortcut) -> Self {
        Self::new(shortcut.describe())
    }
}

/// A key cap: its text in a box, as wide as the text and the padding.
#[track_caller]
pub(crate) fn key_cap<M: 'static>(ui: &mut Ui<'_, M>, cap: impl Into<KeyCap>) {
    let cap = cap.into();
    let key = ui.next_key();
    let size = ui.theme().font_size * 0.85;
    let mut style = cap.style.unwrap_or(Style {
        font_size: Some(size),
        padding: 3.0,
        radius: 4.0,
        wrap: TextWrap::None,
        ..Style::default()
    });
    // The cap draws the one border itself. The node keeps `border` for the
    // room it takes, and its own stroke is not to be seen.
    let widget = KeyCapWidget {
        width: if style.border > 0.0 {
            style.border
        } else {
            1.0
        },
        color: style.border_color.replace(Color::TRANSPARENT),
    };
    ui.push(Element {
        text: cap.text,
        style,
        enabled: ui.enabled,
        control: Control::Widget(Box::new(widget)),
        ..Element::new(key, Kind::Widget)
    });
}

/// What a declared key cap holds between declarations: its border, as its
/// text is the text of its node.
#[derive(Clone, Debug, PartialEq)]
struct KeyCapWidget {
    width: f32,
    /// `None` is the ink the text is shown in.
    color: Option<Color>,
}

impl WidgetKind for KeyCapWidget {
    fn name(&self) -> &'static str {
        "KeyCap"
    }

    fn role(&self) -> Option<Role> {
        Some(Role::Label)
    }

    fn flags(&self) -> WidgetFlags {
        WidgetFlags::TEXT_LEAF
    }

    /// The border, inside the cap's box.
    fn paint(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        let bounds = cx.bounds();
        let width = self.width.min(bounds.width.min(bounds.height) / 2.0);
        let rect = Rect {
            x: bounds.x + width / 2.0,
            y: bounds.y + width / 2.0,
            width: bounds.width - width,
            height: bounds.height - width,
        };
        scene.primitives.push(Primitive::Path {
            path: Path::rounded_rect(rect, (cx.radius() - width / 2.0).max(0.0)),
            fill: None,
            stroke: Some(Stroke {
                width,
                color: self.color.unwrap_or_else(|| cx.foreground()),
                ..Stroke::default()
            }),
        });
    }
}
