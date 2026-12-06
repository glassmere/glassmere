//! An on/off switch: a pill whose thumb slides to the other end when it is
//! turned on, read as a checkbox that is on or off.

use crate::app::Handler;
use crate::controls::Control;
use crate::ui::{Element, Kind, Response, Ui, from_text};
use crate::widget_kind::{PaintCx, WidgetKind};
use crate::{Style, TextWrap, Transition};
use alloc::boxed::Box;
use alloc::string::String;
use glassmere_scene::{Primitive, Rect, Scene};

/// An on/off switch. `ui.switch("Wi-Fi", on, Msg::Wifi)` is the short form of
/// `Switch::new("Wi-Fi")`; the label is written beside the switch and is its
/// accessible name.
#[derive(Clone, Debug, Default)]
pub struct Switch {
    label: String,
    style: Option<Style>,
}

impl Switch {
    /// A switch. The label is written beside it and is its accessible name.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            style: None,
        }
    }

    /// Replaces the default style, which is a button's padding with a short
    /// transition that moves the thumb. The label stays on one line whatever
    /// the style's wrapping says.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

from_text!(Switch);

impl<'a, M: 'static> Ui<'a, M> {
    /// An on/off switch showing `on`: a click, Space or Enter sends
    /// `on_toggle(!on)`. The label is written beside it and names it.
    #[track_caller]
    pub fn switch(
        &mut self,
        switch: impl Into<Switch>,
        on: bool,
        on_toggle: impl Fn(bool) -> M,
    ) -> Response<'a> {
        let switch = switch.into();
        let key = self.next_key();
        let response = self.push(Element {
            text: switch.label.clone(),
            style: Style {
                wrap: TextWrap::None,
                ..switch.style.unwrap_or(Style {
                    transition: Some(Box::new(Transition::new(120))),
                    ..Style::button()
                })
            },
            enabled: self.enabled,
            control: Control::Widget(Box::new(SwitchWidget {
                label: switch.label,
                on,
            })),
            ..Element::new(key, Kind::Switch)
        });
        self.set_handler(Handler::Message(on_toggle(!on)));
        response
    }
}

/// What a declared switch holds between declarations.
#[derive(Clone, Debug, PartialEq)]
struct SwitchWidget {
    label: String,
    on: bool,
}

impl WidgetKind for SwitchWidget {
    fn label(&self) -> Option<&str> {
        Some(&self.label)
    }

    fn checked(&self) -> Option<bool> {
        Some(self.on)
    }

    fn knob(&self) -> f32 {
        if self.on { 1.0 } else { 0.0 }
    }

    /// A pill and a thumb at the start edge, the thumb moving to the other
    /// end as `knob` goes from 0 to 1, in both directions of writing.
    fn paint(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        let knob = cx.knob();
        let (width, height) = crate::ui::SWITCH_TRACK;
        let content = cx.content_box();
        let rtl = cx.rtl();
        let track = Rect {
            x: if rtl {
                content.x + content.width - width
            } else {
                content.x
            },
            y: content.y + (content.height - height) / 2.0,
            width,
            height,
        };
        // On the accent the knob takes the window's colour, as the tick of a
        // checkbox does: `thumb` may be the accent itself.
        let theme = cx.theme();
        let (off, on, thumb, thumb_on) = if cx.enabled() {
            // Off, a knob in the accent reads as on, so where `thumb` is the
            // accent (the light theme's) the knob takes the window's colour.
            let thumb = if theme.thumb == theme.accent {
                theme.window
            } else {
                theme.thumb
            };
            (theme.track, theme.accent, thumb, theme.window)
        } else {
            (
                theme.control_disabled,
                theme.text_disabled,
                theme.text_muted,
                theme.text_muted,
            )
        };
        scene.primitives.push(Primitive::Quad {
            rect: track,
            color: crate::animation::lerp_color(off, on, knob),
            radius: height / 2.0,
        });
        let inset = 3.0;
        let diameter = height - 2.0 * inset;
        let along = if rtl { 1.0 - knob } else { knob };
        scene.primitives.push(Primitive::Quad {
            rect: Rect {
                x: track.x + inset + (width - height) * along,
                y: track.y + inset,
                width: diameter,
                height: diameter,
            },
            color: crate::animation::lerp_color(thumb, thumb_on, knob),
            radius: diameter / 2.0,
        });
    }
}
