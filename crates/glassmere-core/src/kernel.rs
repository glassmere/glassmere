//! What `glassmere-widgets` builds its widgets from: the elements a view
//! declares, the controls the tree keeps, and the hooks through which the
//! kernel asks a widget to paint and to answer input.
//!
//! None of this is a stable interface. It is public only so that the
//! widgets can live in a crate of their own; an application has no use for
//! it, and it changes with the kernel, release by release.

pub use crate::animation::lerp_color;
pub use crate::app::handler::Handler;
pub use crate::controls::{
    Control, ControlUpdate, SLIDER_INSET, slider_track, slider_value, step_decimals,
};
pub use crate::tree::FieldState;
pub use crate::ui::color::parse_hex;
pub use crate::ui::{Element, FieldExtra, Kind, MARK, SWITCH_TRACK, WidgetKey};
pub use crate::widget_kind::{InputCx, NodeRef, PaintCx, WidgetFlags, WidgetKind, WidgetValue};
pub use crate::widgets::mark::paint_mark;
