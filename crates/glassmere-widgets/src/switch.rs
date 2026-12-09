//! An on/off switch: a pill whose thumb slides to the other end when it is
//! turned on, read as a checkbox that is on or off.

use alloc::boxed::Box;
use alloc::string::String;
use glassmere_core::kernel::Control;
use glassmere_core::kernel::Handler;
use glassmere_core::kernel::{Element, Kind};
use glassmere_core::kernel::{PaintCx, WidgetFlags, WidgetKind};
use glassmere_core::{Response, Role, Ui};
use glassmere_core::{Style, TextWrap, Transition};
use glassmere_scene::{Primitive, Rect, Scene};

/// An on/off switch. `ui.switch("Wi-Fi", on, Msg::Wifi)` is the short form of
/// `Switch::new("Wi-Fi")`; the label is written beside the switch and is its
/// accessible name.
///
/// # Examples
///
/// ```
/// use glassmere_core::Style;
/// use glassmere_widgets::{Switch, UiWidgets};
/// # use glassmere_core::{Context, MonospaceMeasurer};
/// # use glassmere_scene::Size;
/// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
/// let wifi = Switch::new("Wi-Fi").style(Style::default().padding(4.0));
/// ui.switch(wifi, true, |_on| ());
/// # });
/// ```
#[derive(Clone, Debug, Default)]
#[must_use]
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

/// An on/off switch showing `on`: a click, Space or Enter sends
/// `on_toggle(!on)`. The label is written beside it and names it.
#[track_caller]
pub(crate) fn switch<'a, M: 'static>(
    ui: &mut Ui<'a, M>,
    switch: impl Into<Switch>,
    on: bool,
    on_toggle: impl Fn(bool) -> M,
) -> Response<'a> {
    let switch = switch.into();
    let key = ui.next_key();
    let response = ui.push(Element {
        text: switch.label.clone(),
        style: Style {
            wrap: TextWrap::None,
            ..switch.style.unwrap_or(Style {
                transition: Some(Box::new(Transition::new(120))),
                ..Style::button()
            })
        },
        enabled: ui.enabled,
        control: Control::Widget(Box::new(SwitchWidget {
            label: switch.label,
            on,
        })),
        ..Element::new(key, Kind::Widget)
    });
    ui.set_handler(Handler::Message(on_toggle(!on)));
    response
}

/// What a declared switch holds between declarations.
#[derive(Clone, Debug, PartialEq)]
struct SwitchWidget {
    label: String,
    on: bool,
}

impl WidgetKind for SwitchWidget {
    fn name(&self) -> &'static str {
        "Switch"
    }

    fn label(&self) -> Option<&str> {
        Some(&self.label)
    }

    fn role(&self) -> Option<Role> {
        Some(Role::Checkbox)
    }

    fn checked(&self) -> Option<bool> {
        Some(self.on)
    }

    fn focus_stop(&self) -> bool {
        true
    }

    fn flags(&self) -> WidgetFlags {
        WidgetFlags::TEXT_LEAF | WidgetFlags::TAKES_VALUE | WidgetFlags::SWITCH
    }

    /// The track and the gap to the text.
    fn lead(&self) -> f32 {
        glassmere_core::kernel::SWITCH_TRACK.0 + 10.0
    }

    fn knob(&self) -> f32 {
        if self.on { 1.0 } else { 0.0 }
    }

    /// A pill and a thumb at the start edge, the thumb moving to the other
    /// end as `knob` goes from 0 to 1, in both directions of writing.
    fn paint(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        let knob = cx.knob();
        let (width, height) = glassmere_core::kernel::SWITCH_TRACK;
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
            color: glassmere_core::kernel::lerp_color(off, on, knob),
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
            color: glassmere_core::kernel::lerp_color(thumb, thumb_on, knob),
            radius: diameter / 2.0,
        });
    }
}
