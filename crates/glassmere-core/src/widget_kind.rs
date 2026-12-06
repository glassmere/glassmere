//! The interface between the kernel and a built-in widget.
//!
//! The tree keeps one [`Control`](crate::controls::Control) per node and
//! matches on it to paint the node, take its input and describe it to
//! assistive technology. A widget that implements [`WidgetKind`] sits in
//! `Control::Widget` instead of having a variant of its own, and the kernel
//! asks it through these hooks. It sees the kernel only through the context
//! each hook is given, such as [`PaintCx`], never through `Context`'s fields,
//! so its code can live with its builder in `widgets/`.
//!
//! The trait grows as widgets move onto it: a hook is added when the first
//! widget that needs it moves, not before.

use crate::NumericValue;
use alloc::boxed::Box;
use alloc::string::String;
use core::any::Any;
use core::fmt::Debug;
use glassmere_scene::Scene;

pub(crate) use crate::tree::PaintCx;

/// What a built-in widget tells the kernel about itself. The value is what
/// the widget's last declaration said, and is replaced by the next one.
pub(crate) trait WidgetKind: WidgetValue + Any + Debug + Send + Sync {
    /// The name assistive technology reads, when it is not the node's text.
    fn label(&self) -> Option<&str> {
        None
    }

    /// Whether it draws something that keeps moving while it is on screen,
    /// so the window keeps redrawing.
    fn busy(&self) -> bool {
        false
    }

    /// What it holds, as assistive technology reads it, such as "40%".
    fn value(&self) -> Option<String> {
        None
    }

    /// Whether it is checked, for a widget that can be.
    fn checked(&self) -> Option<bool> {
        None
    }

    /// Whether it is the chosen one of a set, for a widget that can be.
    fn selected(&self) -> Option<bool> {
        None
    }

    /// Whether what it opens is open, for a widget that opens something.
    fn expanded(&self) -> Option<bool> {
        None
    }

    /// The number it holds with its range, for a widget that has one.
    fn numeric(&self) -> Option<NumericValue> {
        None
    }

    /// For a thumb that sits on a track wider than its own range, such as
    /// one of a range slider's, the range of the whole track.
    fn track_span(&self) -> Option<(f64, f64)> {
        None
    }

    /// Takes a number that input asks for, snapped and clamped as the widget
    /// does, and answers it when that changes what the widget holds.
    fn set_number(&mut self, _number: f64) -> Option<f64> {
        None
    }

    /// Where an animated thumb is heading, from 0 to 1: the kernel eases
    /// the painted thumb toward it with the style's transition, and paints
    /// with how far it has got, [`PaintCx::knob`].
    fn knob(&self) -> f32 {
        0.0
    }

    /// Paints what the widget draws over its node's box: the box itself,
    /// its background, border and text, is painted before this.
    fn paint(&self, _cx: &PaintCx<'_>, _scene: &mut Scene) {}
}

/// Cloning and comparing a widget behind `dyn WidgetKind`, which `Control`
/// needs for its own `Clone` and `PartialEq`. Every widget gets it from its
/// `Clone` and `PartialEq`; there is nothing to implement.
pub(crate) trait WidgetValue {
    fn clone_box(&self) -> Box<dyn WidgetKind>;
    fn eq_dyn(&self, other: &dyn WidgetKind) -> bool;
}

impl<T: WidgetKind + Clone + PartialEq> WidgetValue for T {
    fn clone_box(&self) -> Box<dyn WidgetKind> {
        Box::new(self.clone())
    }

    fn eq_dyn(&self, other: &dyn WidgetKind) -> bool {
        (other as &dyn Any)
            .downcast_ref::<T>()
            .is_some_and(|other| other == self)
    }
}

impl Clone for Box<dyn WidgetKind> {
    fn clone(&self) -> Self {
        self.clone_box()
    }
}

impl PartialEq for dyn WidgetKind {
    fn eq(&self, other: &Self) -> bool {
        self.eq_dyn(other)
    }
}
