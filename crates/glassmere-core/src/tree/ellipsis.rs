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
fn fit(
    text: &str,
    style: &TextStyle,
    available: f32,
    measurer: &mut impl TextMeasurer,
) -> Option<String> {
    let mut width = |text: &str| measurer.measure_styled(text, style, None).width;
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
    /// Cuts the lines of `ids` that no longer fit their boxes. With `due`
    /// false the caller knows that no width, text or style of theirs has
    /// changed since they were last cut, and none is looked at; a debug build
    /// looks at them all the same and holds the caller to it.
    pub(super) fn prepare_ellipsis(
        &mut self,
        ids: &[NodeId],
        measurer: &mut impl TextMeasurer,
        due: bool,
    ) {
        if !due && !cfg!(debug_assertions) {
            return;
        }
        for &id in ids {
            let Some(node) = self.nodes.get(&id) else {
                continue;
            };
            let available = self.text_place(node).0.width;
            let style = node.text_style();
            if node.ellipsis.as_ref().is_some_and(|done| {
                done.available == available && done.text == node.text && done.style == style
            }) {
                continue;
            }
            debug_assert!(
                due,
                "a line's room, text or style changed without `ellipses_due`"
            );
            let shown = fit(&node.text, &style, available, measurer);
            let node = live_mut(&mut self.nodes, id);
            let before = node.ellipsis.as_ref().and_then(|done| done.shown.clone());
            let changed = before != shown;
            node.ellipsis = Some(Box::new(Ellipsis {
                available,
                text: node.text.clone(),
                style,
                shown,
            }));
            if changed {
                let bounds = node.bounds;
                self.invalidate_paint(id);
                self.add_damage(bounds);
            }
        }
    }
}
