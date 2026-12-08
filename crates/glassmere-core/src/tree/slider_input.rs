//! Input for sliders and range sliders: a press or drag on the track, and the
//! numbers that assistive technology and widgets of the application's own set.

use super::*;
use crate::controls::slider_track;

impl Context {
    /// A number asked of a widget of the application's own, which hears it as
    /// `UiEvent::SetNumber`. A step is the number the widget declared, moved
    /// by its step; either way it stays in the widget's range.
    pub(super) fn custom_number(&mut self, id: NodeId, action: &Action) -> bool {
        let numeric = self.nodes[&id]
            .custom
            .as_ref()
            .and_then(|widget| widget.semantics.numeric);
        let number = match (action, numeric) {
            (Action::SetNumber(number), _) if !number.is_finite() => return false,
            (Action::SetNumber(number), Some(range)) => number.max(range.min).min(range.max),
            (Action::SetNumber(number), None) => *number,
            (Action::Increment, Some(range)) => (range.value + range.step).min(range.max),
            (Action::Decrement, Some(range)) => (range.value - range.step).max(range.min),
            _ => return false,
        };
        // A widget with nothing to answer with has no handler to take it.
        if self.nodes[&id].handler.is_none() {
            return false;
        }
        self.send_to_area(id, crate::UiEvent::SetNumber(number));
        true
    }

    pub(super) fn set_number(&mut self, id: NodeId, number: f64) -> bool {
        let Some(node) = self.nodes.get_mut(&id).filter(|node| node.enabled) else {
            return false;
        };
        if node.kind != Kind::Slider || !number.is_finite() {
            return false;
        }
        let Control::Widget(widget) = &mut node.control else {
            return false;
        };
        let Some(next) = widget.set_number(number) else {
            return false;
        };
        self.queue_update(id, ControlUpdate::Number(next));
        self.pending |= Dirty::ACCESSIBILITY;
        self.invalidate_paint(id);
        true
    }

    pub(super) fn slider_pointer(&mut self, id: NodeId, position: Point) -> bool {
        let node = &self.nodes[&id];
        let Some((_, (low, high))) = node.slider() else {
            return false;
        };
        let track = slider_track(node.bounds);
        let fraction = ((position.x - track.x) / track.width).clamp(0.0, 1.0);
        // A right-to-left slider has its minimum on the right.
        let fraction = if node.resolved.rtl() {
            1.0 - fraction
        } else {
            fraction
        };
        self.set_number(id, low + f64::from(fraction) * (high - low))
    }

    /// The thumb of a range slider that a press at `position` takes: the
    /// nearer of its two, and of two on top of each other the one that can
    /// move toward the press. Anything else is taken as it is.
    pub(super) fn range_thumb_at(&self, id: NodeId, position: Point) -> NodeId {
        let Some(owner) = self.nodes[&id]
            .parent
            .filter(|parent| self.nodes[parent].kind == Kind::RangeSlider)
        else {
            return id;
        };
        let [low, high] = self.nodes[&owner].children[..] else {
            return id;
        };
        let x = |thumb: NodeId| {
            let node = &self.nodes[&thumb];
            let Some((value, (from, to))) = node.range_thumb() else {
                return node.bounds.x;
            };
            let fraction = ((value - from) / (to - from)) as f32;
            let track = slider_track(node.bounds);
            track.x
                + track.width
                    * if node.resolved.rtl() {
                        1.0 - fraction
                    } else {
                        fraction
                    }
        };
        let (near, far) = (x(low) - position.x, x(high) - position.x);
        match near.abs().total_cmp(&far.abs()) {
            core::cmp::Ordering::Less => low,
            core::cmp::Ordering::Greater => high,
            // On the thumbs or midway between them: toward the greater value.
            core::cmp::Ordering::Equal => {
                let greater_is_right = !self.nodes[&low].resolved.rtl();
                if (position.x > x(low)) == greater_is_right {
                    high
                } else {
                    low
                }
            }
        }
    }

    /// Where a slider's thumb is now: the value it was declared with, or
    /// the one the user moved it to since.
    pub(crate) fn slider_number(&self, id: NodeId) -> Option<f64> {
        Some(self.nodes.get(&id)?.slider()?.0.value)
    }
}
