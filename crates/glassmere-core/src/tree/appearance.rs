//! How a node looks in the state it is in: the colours, radius, opacity and
//! transform its kind, style and interaction give it.

use super::*;

impl Context {
    /// Background, text color and radius for the node's current interaction
    /// state: theme defaults for the widget kind, then the style's overrides.
    pub(super) fn appearance(&self, id: NodeId, node: &Node) -> crate::animation::Shown {
        let theme = &self.config.theme;
        // A menu is held down while its dropdown is open.
        let pressed = self.pressed(id)
            || (node.kind == Kind::MenuButton
                && self.overlays.popup.is_some_and(|popup| popup.owner == id));
        let hovered = self.pointer.hovered == Some(id);
        let focused = self.focus.current == Some(id);
        let mut background = node
            .style
            .background
            .or(self.default_background(node, hovered, pressed));
        let mut foreground = node.resolved.foreground;
        let mut radius = node.style.corners();
        // A drop-down list or menu is rounded unless its style says.
        if node.kind == Kind::Popup && radius == Corners::ZERO {
            radius = Corners::all(node.px(6.0));
        }
        let mut opacity = node.style.opacity;
        let mut transform = node.style.transform;
        if node.kind == Kind::Button {
            if !node.enabled {
                background = Some(disabled_fill(node.style.background, theme));
            } else if pressed || hovered {
                // An opaque background of the style's own is shaded rather
                // than replaced: the text colour was chosen to be read on it.
                background = Some(match node.style.background.filter(|own| own.3 == u8::MAX) {
                    Some(own) => shade(own, foreground, if pressed { 0.3 } else { 0.15 }),
                    None if pressed => theme.control_pressed,
                    None => theme.control_hover,
                });
            }
        } else if node.kind.is_field() && !node.enabled {
            background = Some(theme.control_disabled);
        } else if node.kind == Kind::CollectionRow
            && hovered
            && node.enabled
            && matches!(
                node.control,
                Control::CollectionRow {
                    selected: false,
                    ..
                }
            )
        {
            // A selected row keeps the selection's fill under the pointer.
            background = background.map(|rest| row_hover(theme, rest));
        }
        if node.kind == Kind::Link && node.style.foreground.is_none() && node.enabled {
            foreground = theme.accent;
        }
        // A date picker with no value dims its placeholder here and not in its
        // style, which the calendar in its popup would inherit.
        if matches!(&node.control, Control::Widget(widget) if widget.shows_placeholder())
            && node.style.foreground.is_none()
        {
            foreground = theme.text_muted;
        }
        // Muted ink is too faint on the fill under the pointer.
        if node.kind == Kind::Button && (hovered || pressed) && foreground == theme.text_muted {
            foreground = theme.text;
        }
        if !node.enabled {
            foreground = disabled_ink(node, background, theme);
        }
        foreground = self.content_ink_of(node).unwrap_or(foreground);
        if let Some(states) = &node.style.states {
            let mut apply = |paint: &Paint| {
                if let Some(color) = paint.background {
                    background = Some(color);
                }
                if let Some(color) = paint.foreground {
                    foreground = color;
                }
                if let Some(value) = paint.radius {
                    radius = Corners::all(value);
                }
                if let Some(value) = paint.opacity {
                    opacity = value;
                }
                if let Some(value) = paint.transform {
                    transform = value;
                }
            };
            if focused {
                apply(&states.focused);
            }
            if hovered && node.enabled {
                apply(&states.hover);
            }
            if pressed && node.enabled {
                apply(&states.pressed);
            }
            if !node.enabled {
                apply(&states.disabled);
            }
        }
        opacity *= self.picked_up_opacity(id);
        crate::animation::Shown {
            background,
            foreground,
            radius,
            opacity,
            transform,
            knob: match &node.control {
                Control::Widget(widget) => widget.knob(),
                _ => 0.0,
            },
        }
    }

    /// The ink a node inside a button that holds content is drawn in: the one
    /// the button is shown in, unless the node sets its own.
    fn content_ink_of(&self, node: &Node) -> Option<Color> {
        let (resolved, shown) = self.paint.content_ink?;
        (node.style.foreground.is_none() && node.resolved.foreground == resolved).then_some(shown)
    }

    /// The theme's background for the kind of widget `node` is, in the state it
    /// is in.
    fn default_background(&self, node: &Node, hovered: bool, pressed: bool) -> Option<Color> {
        let theme = &self.config.theme;
        match node.kind {
            Kind::Button
            | Kind::TextInput
            | Kind::TextArea
            | Kind::RichEditor
            | Kind::ComboBox
            | Kind::MenuButton => Some(theme.control),
            Kind::Popup | Kind::Popover => (!node.bare()).then_some(theme.popup),
            Kind::Widget => match &node.control {
                Control::Widget(widget) => widget.background(theme, node.enabled, hovered, pressed),
                _ => None,
            },
            Kind::Divider => Some(crate::widgets::splitter_fill(theme, hovered, pressed)),
            Kind::Dialog => {
                matches!(node.control, Control::Dialog { modal: true, .. }).then_some(theme.scrim)
            }
            _ => None,
        }
    }
}

/// The fill of a disabled button: its style's own background half way to
/// `control_disabled`, at the opacity it had. A transparent one is left alone.
fn disabled_fill(own: Option<Color>, theme: &crate::Theme) -> Color {
    match own {
        Some(own) if own.3 == 0 => own,
        Some(own) => {
            let faded = crate::animation::lerp_color(own, theme.control_disabled, 0.5);
            Color(faded.0, faded.1, faded.2, own.3)
        }
        None => theme.control_disabled,
    }
}

/// The ink of a disabled node that shows `fill`: `text_disabled`, but on a
/// button with a background of its own only where it can be seen.
/// It can vanish into a faded colour (1:1 on the dark theme's accent); there
/// the ink is whichever of the theme's two shows. Not when `on_disabled`
/// replaces the fill, which was chosen with `text_disabled` on it.
fn disabled_ink(node: &Node, fill: Option<Color>, theme: &crate::Theme) -> Color {
    let replaced = node
        .style
        .states
        .as_ref()
        .is_some_and(|states| states.disabled.background.is_some());
    let own = node.kind == Kind::Button && node.style.background.is_some_and(|own| own.3 > 0);
    let Some(fill) = fill.filter(|_| own && !replaced) else {
        return theme.text_disabled;
    };
    let seen = crate::contrast::over(fill, theme.window);
    let ratio = |ink: &Color| ink.contrast_ratio(seen);
    if ratio(&theme.text_disabled) >= crate::contrast::MIN_NON_TEXT_CONTRAST {
        theme.text_disabled
    } else if ratio(&theme.window) > ratio(&theme.text) {
        theme.window
    } else {
        theme.text
    }
}

/// A row of a list, tree or grid whose fill at rest is `rest`, under the
/// pointer: half way to `control_hover`, so that text stays as readable on it
/// as on both.
pub(crate) fn row_hover(theme: &crate::Theme, rest: Color) -> Color {
    crate::animation::lerp_color(rest, theme.control_hover, 0.5)
}

/// `color` taken `amount` of the way to white or black, whichever leads away
/// from the lightness of `text` on it. A colour already about there is taken
/// the other way, or the change would not be seen.
fn shade(color: Color, text: Color, amount: f32) -> Color {
    let luma =
        |c: Color| 0.2126 * f32::from(c.0) + 0.7152 * f32::from(c.1) + 0.0722 * f32::from(c.2);
    let mut to = if luma(text) < luma(color) { 255 } else { 0 };
    if (f32::from(to) - luma(color)).abs() < 40.0 {
        to = 255 - to;
    }
    crate::animation::lerp_color(color, Color(to, to, to, color.3), amount)
}
