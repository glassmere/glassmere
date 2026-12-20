//! A key cap: a keyboard shortcut written in a small bordered box, to put
//! beside the label inside `Ui::button_with`.

use alloc::boxed::Box;
use alloc::string::String;
use glassmere_core::kernel::{Control, Element, Kind, PaintCx, WidgetFlags, WidgetKind};
use glassmere_core::{Role, Shortcut, Style, TextWrap, Ui};
use glassmere_scene::{Path, Primitive, Rect, Scene, Stroke};

/// A shortcut written as a key cap. `ui.key_cap("F2")` is the short form of
/// `KeyCap::new("F2")`, and a [`Shortcut`] makes one with `KeyCap::from(&shortcut)`,
/// written as a menu writes it (`Ctrl+S`).
///
/// The cap draws its text and a 1 px border in the ink of the widget it is
/// in, so in a button it has the contrast of the button's text in every state,
/// disabled included. Its text is a little smaller than the plain text.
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
    /// ink of the widget it is in; its `radius` shapes the border.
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
    ui.push(Element {
        text: cap.text,
        style: cap.style.unwrap_or(Style {
            font_size: Some(size),
            padding: 3.0,
            radius: 4.0,
            wrap: TextWrap::None,
            ..Style::default()
        }),
        enabled: ui.enabled,
        control: Control::Widget(Box::new(KeyCapWidget)),
        ..Element::new(key, Kind::Widget)
    });
}

/// What a declared key cap holds between declarations: nothing, as its text
/// is the text of its node.
#[derive(Clone, Debug, PartialEq)]
struct KeyCapWidget;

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

    /// The border, in the text's colour as it is shown.
    fn paint(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        let bounds = cx.bounds();
        let rect = Rect {
            x: bounds.x + 0.5,
            y: bounds.y + 0.5,
            width: bounds.width - 1.0,
            height: bounds.height - 1.0,
        };
        scene.primitives.push(Primitive::Path {
            path: Path::rounded_rect(rect, cx.radius() - 0.5),
            fill: None,
            stroke: Some(Stroke {
                width: 1.0,
                color: cx.foreground(),
                ..Stroke::default()
            }),
        });
    }
}
