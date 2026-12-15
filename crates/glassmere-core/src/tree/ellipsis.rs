//! A line of text that is wider than its box, ended with an ellipsis.

use super::*;
use alloc::string::String;
use unicode_segmentation::UnicodeSegmentation;

/// What `TextOverflow::Ellipsis` made of a node's text the last time it was
/// worked out, and what it was worked out for: it is done again only when the
/// room, the text or the style is not the same.
pub(super) struct Ellipsis {
    available: f32,
    text: String,
    style: TextStyle,
    /// The text cut short and ended with `…`, or `None` when it all fits.
    shown: Option<String>,
    /// The `changed_frame` and the box width of the node when this was worked
    /// out. A node that has both still has the text, style and control it
    /// was cut for, which change only with a declaration, and so the room
    /// that it was cut to: that is the room of its box, less what its style
    /// and its control take.
    changed_frame: u64,
    width: f32,
}

const ELLIPSIS: &str = "\u{2026}";

/// Whether `text` is one line: text with a line break is never cut short.
pub(super) fn one_line(text: &str) -> bool {
    !text.contains(['\n', '\r', '\u{2028}', '\u{2029}'])
}

impl Node {
    /// Whether this node ends an overlong line with an ellipsis.
    pub(super) fn ellipsizes(&self) -> bool {
        self.style.text_overflow == crate::TextOverflow::Ellipsis
            && self.style.wrap == TextWrap::None
            && self.kind.text_leaf(&self.control)
            && one_line(&self.text)
    }

    /// The text the node draws: all of it, or the part that fits and `…`. A
    /// node that no longer ellipsizes keeps its old cut but does not use it.
    pub(super) fn shown_text(&self) -> &str {
        self.ellipsis
            .as_ref()
            .filter(|_| self.ellipsizes())
            .and_then(|ellipsis| ellipsis.shown.as_deref())
            .unwrap_or(&self.text)
    }
}

/// The longest start of `text` that, with `…` after it, fits in `available`,
/// cut between grapheme clusters; `None` when all of `text` fits.
///
/// `known` is the width of all of `text` when the caller has it from the
/// measurement layout made of it; a text that is plainly narrower than
/// `available` fits without being measured again.
fn fit(
    text: &str,
    style: &TextStyle,
    available: f32,
    known: Option<f32>,
    measurer: &mut impl TextMeasurer,
) -> Option<String> {
    let mut width = |text: &str| measurer.measure_styled(text, style, None).width;
    // The margin is more than the error of taking the room before the text
    // off a width that has it added, and than the 0.01 allowed below.
    if known.is_some_and(|known| known + 0.02 <= available) {
        return None;
    }
    if width(text) <= available + 0.01 {
        return None;
    }
    // Where each cluster ends, the last being the whole text.
    let ends: Vec<usize> = text
        .grapheme_indices(true)
        .map(|(at, cluster)| at + cluster.len())
        .collect();
    let candidate = |count: usize| {
        let mut out = String::with_capacity(ends[count.saturating_sub(1)] + ELLIPSIS.len());
        if count > 0 {
            out.push_str(&text[..ends[count - 1]]);
        }
        out.push_str(ELLIPSIS);
        out
    };
    // The widest start that fits, if any: the width only grows with the start.
    let (mut low, mut high) = (0, ends.len().saturating_sub(1));
    while low < high {
        let middle = (low + high).div_ceil(2);
        if width(&candidate(middle)) <= available + 0.01 {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    Some(candidate(low))
}

impl Context {
    /// How wide layout measured the text of `node`, without the room before
    /// it, when that is the width of its text in its style: a plain text leaf
    /// is measured so each time its text or style is not as it was, and its
    /// control, which gives the room before it, changes only with a
    /// declaration unless `all` says that one did. Nothing is known of a
    /// rich text, whose runs are measured, or of a text that reveals another.
    fn measured_text_width(&self, node: &Node, all: bool) -> Option<f32> {
        if all
            || !node.kind.text_leaf(&node.control)
            || matches!(
                node.control,
                Control::RichText { .. } | Control::Reveal { .. }
            )
        {
            return None;
        }
        let measured = self.layout.get_node_context(node.layout_id)?;
        Some(measured.size.width - node.lead())
    }

    /// Cuts the lines of `ids` that no longer fit their boxes. With `due`
    /// false the caller knows that no width, text or style of theirs has
    /// changed since they were last cut, and none is looked at; a debug build
    /// looks at them all the same and holds the caller to it.
    ///
    /// With `all` false a line that was cut before, that no declaration has
    /// changed since and whose box is as wide as it was is left as it is
    /// without working out its room again: a frame that declared a form and
    /// changed one row would otherwise look at every line of it. `all` is for
    /// a change made outside a declaration, which does not say which.
    pub(super) fn prepare_ellipsis(
        &mut self,
        ids: &[NodeId],
        measurer: &mut impl TextMeasurer,
        due: bool,
        all: bool,
    ) {
        if !due && !cfg!(debug_assertions) {
            return;
        }
        for &id in ids {
            let Some(node) = self.nodes.get(&id) else {
                continue;
            };
            let kept = !all
                && node.ellipsis.as_ref().is_some_and(|done| {
                    done.changed_frame == node.changed_frame && done.width == node.bounds.width
                });
            if kept && !cfg!(debug_assertions) {
                continue;
            }
            let available = self.text_place(node).0.width;
            let style = node.text_style();
            if node.ellipsis.as_ref().is_some_and(|done| {
                done.available == available && done.text == node.text && done.style == style
            }) {
                let (changed_frame, width) = (node.changed_frame, node.bounds.width);
                if let Some(done) = &mut live_mut(&mut self.nodes, id).ellipsis {
                    done.changed_frame = changed_frame;
                    done.width = width;
                }
                continue;
            }
            debug_assert!(
                due,
                "a line's room, text or style changed without `ellipses_due`"
            );
            debug_assert!(
                !kept,
                "a line's room, text or style changed in a node its declaration did not change"
            );
            let known = self.measured_text_width(node, all);
            #[cfg(debug_assertions)]
            if let Some(known) = known {
                let measured = measurer.measure_styled(&node.text, &style, None).width;
                debug_assert!(
                    (known - measured).abs() <= 0.01,
                    "layout measured a line as {known} wide, and the measurer says {measured}"
                );
            }
            let shown = fit(&node.text, &style, available, known, measurer);
            let node = live_mut(&mut self.nodes, id);
            let before = node.ellipsis.as_ref().and_then(|done| done.shown.clone());
            let changed = before != shown;
            node.ellipsis = Some(Box::new(Ellipsis {
                available,
                text: node.text.clone(),
                style,
                shown,
                changed_frame: node.changed_frame,
                width: node.bounds.width,
            }));
            if changed {
                let bounds = node.bounds;
                self.invalidate_paint(id);
                self.add_damage(bounds);
            }
        }
    }
}
