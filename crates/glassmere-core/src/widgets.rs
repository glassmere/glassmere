//! Built-in widgets that use the kernel only through
//! [`WidgetKind`](crate::widget_kind::WidgetKind): each file holds a
//! widget's builder, its declaration on `Ui` and how it paints, together.
//! The other built-in widgets are still variants of `Control`, with their
//! code in `ui/` and `tree/`; they move here one family at a time.

pub(crate) mod calendar;
pub(crate) mod checkbox;
pub(crate) mod collapsible;
pub(crate) mod collections;
pub(crate) mod dock;
pub(crate) mod mark;
pub(crate) mod progress;
pub(crate) mod radio;
pub(crate) mod rich_editor;
pub(crate) mod slider;
pub(crate) mod spinner;
pub(crate) mod split;
pub(crate) mod switch;
pub(crate) mod tabs;
#[cfg(feature = "std")]
pub(crate) mod text_area;
