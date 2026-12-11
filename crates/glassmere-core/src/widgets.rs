//! The built-in widgets that stay in the core, declared through
//! [`WidgetKind`](crate::widget_kind::WidgetKind): the dock and the tabs and
//! split panes it is built from, which share the dock's engine in `tree/`,
//! the check box control the text area's find bar declares, and the mark a
//! check box and a radio button paint. Each file holds a widget's builder,
//! its declaration on `Ui` and how it paints. The self-contained widgets
//! are in `glassmere-widgets`.

pub(crate) mod checkbox;
pub(crate) mod dock;
pub(crate) mod mark;
pub(crate) mod split;
pub(crate) mod tabs;

/// The colour of a splitter or divider: the track at rest, half way to the
/// accent under the pointer and the accent while held, so a press never
/// looks like a hover.
pub(crate) fn splitter_fill(
    theme: &crate::Theme,
    hovered: bool,
    pressed: bool,
) -> glassmere_scene::Color {
    if pressed {
        theme.accent
    } else if hovered {
        crate::animation::lerp_color(theme.track, theme.accent, 0.5)
    } else {
        theme.track
    }
}
