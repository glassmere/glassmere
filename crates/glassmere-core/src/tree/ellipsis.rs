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
///
/// A walk over the nodes asks this of every text, and a paragraph is thousands
/// of bytes; `str::contains` with four characters tests each of them one after
/// the other, and sets itself up for each text, which costs more than a short
/// one. This tests sixteen bytes at a time for the two ASCII breaks and for
/// `0xE2`, the first byte of U+2028 and U+2029 (and of every other character
/// from U+2000 to U+2FFF), and looks at the bytes of a block that has one.
pub(super) fn one_line(text: &str) -> bool {
    let mut rest = text.as_bytes();
    while let Some((block, after)) = rest.split_first_chunk::<16>() {
        // `|` and not `||`, so that the compiler tests the block with vector
        // instructions instead of one byte after another.
        let found = block.iter().fold(false, |found, &byte| {
            found | (byte == b'\n') | (byte == b'\r') | (byte == 0xE2)
        });
        if found && breaks_within(rest, 16) {
            return false;
        }
        rest = after;
    }
    !breaks_within(rest, rest.len())
}

/// Whether a line break starts in the first `len` bytes of `bytes`, which may
/// go on beyond them to finish one.
fn breaks_within(bytes: &[u8], len: usize) -> bool {
    (0..len).any(|at| match bytes[at] {
        b'\n' | b'\r' => true,
        // U+2028 and U+2029 are E2 80 A8 and E2 80 A9.
        0xE2 => matches!(bytes[at + 1..], [0x80, 0xA8 | 0xA9, ..]),
        _ => false,
    })
}

impl Node {
    /// Whether this node ends an overlong line with an ellipsis.
    pub(super) fn ellipsizes(&self) -> bool {
        self.style.text_overflow == crate::TextOverflow::Ellipsis
            && self.style.wrap == TextWrap::None
            && self.kind.text_leaf(&self.control)
            && self.one_line
    }

    /// Brings `one_line` up to date with `text`, which the node is about to
    /// take, and says whether it changed. A text that is the same has the same
    /// lines, and comparing two texts costs less than looking through one for
    /// a break.
    pub(super) fn update_one_line(&mut self, text: &str) -> bool {
        if self.text == text {
            return false;
        }
        let before = core::mem::replace(&mut self.one_line, one_line(text));
        before != self.one_line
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
    /// Whether what layout keeps for the node is the width `fit` would
    /// measure first, and it is no wider than `available`. It is not that
    /// width where the control draws something before the text, shows the
    /// wider of two texts, or is a custom widget of a size of its own.
    fn measured_to_fit(&self, node: &Node, available: f32) -> bool {
        node.lead() == 0.0
            && node.custom.is_none()
            && !matches!(node.control, Control::Reveal { .. })
            && self
                .layout
                .get_node_context(node.layout_id)
                .is_some_and(|measured| {
                    measured.spans.is_none() && measured.size.width <= available + 0.01
                })
    }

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
            // A line that was never cut and that layout measured to fit has
            // nothing to cut, nothing to undo and nothing worth keeping a
            // record of. Most lines are that, and a table makes hundreds of
            // them in a frame.
            if node.ellipsis.is_none() && self.measured_to_fit(node, available) {
                continue;
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MonospaceMeasurer;
    use alloc::format;
    use alloc::string::String;

    /// What `one_line` was before it tested a block at a time.
    fn by_characters(text: &str) -> bool {
        !text.contains(['\n', '\r', '\u{2028}', '\u{2029}'])
    }

    #[test]
    fn a_line_break_of_any_kind_ends_one_line_wherever_it_falls() {
        // Each break at every offset of a text longer than two blocks, so that
        // it falls at the start, in the middle and at the end of a block, and
        // in the tail that is shorter than one.
        let breaks = ["\n", "\r", "\r\n", "\u{2028}", "\u{2029}"];
        // Characters that begin with `0xE2` as a break does, and that are not
        // one, beside others of one, two and four bytes.
        let others = [
            "a",
            "\u{2026}",
            "\u{20ac}",
            "\u{2027}",
            "\u{202a}",
            "\u{e9}",
            "\u{1f600}",
        ];
        for length in 0..40 {
            for other in others {
                let base: String = other.repeat(length);
                assert!(one_line(&base), "{other:?} x {length}");
                assert_eq!(one_line(&base), by_characters(&base));
                for line_break in breaks {
                    for (at, _) in base.char_indices().chain([(base.len(), ' ')]) {
                        let mut text = base.clone();
                        text.insert_str(at, line_break);
                        assert!(
                            !one_line(&text),
                            "{line_break:?} at {at} of {other:?} x {length}"
                        );
                        assert_eq!(one_line(&text), by_characters(&text));
                    }
                }
            }
        }
    }

    #[test]
    fn a_node_knows_whether_its_text_is_one_line_as_the_text_changes() {
        let mut context = Context::new();
        for (text, one_line) in [
            ("one", true),
            ("two\nlines", false),
            ("one again", true),
            ("a\u{2028}b", false),
            ("a\u{2026}b", true),
            ("", true),
        ] {
            context.run(Size::new(320.0, 200.0), &mut MonospaceMeasurer, |ui| {
                ui.keyed("label", |ui| ui.label(text));
            });
            let node = &context.nodes[&context.find(&["label"]).unwrap()];
            assert_eq!(node.one_line, one_line, "{text:?}");
            assert_eq!(node.ellipsizes(), one_line, "{text:?}");
        }
    }

    #[test]
    fn a_truncated_break_is_not_one() {
        // `E2 80` followed by anything but A8 or A9 is another character, and
        // the end of the text cannot cut a break short: it is whole or absent.
        for text in ["\u{2000}", "\u{2010}", "\u{2027}", "\u{202f}", "\u{2100}"] {
            assert!(one_line(text) && by_characters(text), "{text:?}");
            let padded = format!("{}{text}{}", "x".repeat(15), "y".repeat(17));
            assert!(
                one_line(&padded) && by_characters(&padded),
                "{text:?} padded"
            );
        }
    }
}
