//! Read-only rich text: shaping a block of styled runs, painting it, and
//! following its links with the pointer or the keyboard. The helpers that
//! turn a byte range of shaped text into rectangles are shared with the
//! editors.

use super::*;
use crate::RichRun;
use crate::rich_text::link_numbers;
use alloc::vec::Vec;
use core::ops::Range;
use glassmere_scene::{FontFamily, TextGeometry, TextSpan};

/// Where a strikethrough runs, as a fraction of the line box's height from
/// its top, in rich text and in the rich editor.
pub(super) const STRIKETHROUGH_AT: f32 = 0.55;

/// Retained shaping of a rich text block and its keyboard-active link.
#[derive(Default)]
pub(super) struct RichState {
    width: f32,
    geometry: TextGeometry,
    active: usize,
    /// The link the pointer went down on.
    pressed: Option<usize>,
}

/// Renderer spans for runs; links take `link` as their colour.
pub(super) fn spans(runs: &[RichRun], link: Color) -> Vec<TextSpan> {
    runs.iter()
        .map(|run| TextSpan {
            text: run.text.clone(),
            color: run.color.or(run.link.is_some().then_some(link)),
            weight: run.bold.then_some(700),
            italic: run.italic.then_some(true),
            family: run.code.then_some(FontFamily::Monospace),
        })
        .collect()
}

fn ranges(runs: &[RichRun]) -> impl Iterator<Item = (&RichRun, Range<usize>)> {
    let mut at = 0;
    runs.iter().map(move |run| {
        let range = at..at + run.text.len();
        at = range.end;
        (run, range)
    })
}

/// The content box the text is drawn in. Wrapped blocks are aligned by the
/// shaper; a single line in a wider right-to-left box moves to the right edge.
fn aligned(node: &Node, state: &RichState) -> Rect {
    let mut content = node.content_box();
    if node.resolved.rtl() && node.style.wrap == TextWrap::None {
        let shift = (content.width - state.geometry.size.width).max(0.0);
        content.x += shift;
        content.width -= shift;
    }
    content
}

/// The rectangles that fill a selection of a byte range: one for each stretch
/// of clusters that touch. Painted one a cluster they show seams where their
/// edges fall between pixels. Unlike `line_boxes` this keeps apart what is
/// apart, as a selection across a change of direction is.
pub(super) fn selection_boxes(geometry: &TextGeometry, range: Range<usize>) -> Vec<Rect> {
    let mut rects = geometry.selection(range);
    rects.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    rects.dedup_by(|next, joined| {
        let touches = next.y == joined.y && next.x <= joined.x + joined.width + 0.5;
        if touches {
            *joined = joined.union(*next);
        }
        touches
    });
    rects
}

/// One rectangle per visual line for the clusters of a byte range.
pub(super) fn line_boxes(geometry: &TextGeometry, range: Range<usize>) -> Vec<Rect> {
    let mut lines: Vec<Rect> = Vec::new();
    for rect in geometry.selection(range) {
        match lines.iter_mut().find(|line| line.y == rect.y) {
            Some(line) => *line = line.union(rect),
            None => lines.push(rect),
        }
    }
    lines
}

impl Context {
    pub(super) fn prepare_rich_text(&mut self, ids: &[NodeId], measurer: &mut impl TextMeasurer) {
        let frame = self.frame;
        let accent = self.config.theme.accent;
        for id in ids.iter().copied() {
            let node = live_mut(&mut self.nodes, id);
            let Control::RichText { runs, links } = &node.control else {
                continue;
            };
            let width = node.content_box().width;
            let stale = node
                .rich
                .as_ref()
                .is_none_or(|state| state.width != width || node.changed_frame == frame);
            if !stale {
                continue;
            }
            let geometry =
                measurer.geometry_rich(&spans(runs, accent), &node.text_style(), Some(width));
            let links = *links;
            let state = node.rich.get_or_insert_with(Default::default);
            state.width = width;
            state.geometry = geometry;
            state.active = state.active.min(links.saturating_sub(1));
            self.invalidate_paint(id);
        }
    }

    pub(super) fn paint_rich_text(&self, id: NodeId, scene: &mut Scene, foreground: Color) {
        let node = &self.nodes[&id];
        let (Control::RichText { runs, .. }, Some(state)) = (&node.control, node.rich.as_ref())
        else {
            return;
        };
        let theme = &self.config.theme;
        let content = aligned(node, state);
        let origin = Point {
            x: content.x,
            y: content.y,
        };
        for (run, range) in ranges(runs) {
            let fill = run
                .background
                .or(run.code.then(|| theme.text_fill(theme.window)));
            if let Some(color) = fill {
                for rect in line_boxes(&state.geometry, range) {
                    scene.primitives.push(Primitive::Quad {
                        rect: rect.translated(origin),
                        color,
                        radius: node.px(3.0),
                    });
                }
            }
        }
        scene.primitives.push(Primitive::RichText {
            rect: content,
            spans: spans(runs, theme.accent),
            style: node.text_style(),
            color: foreground,
        });
        for ((run, range), link) in ranges(runs).zip(link_numbers(runs)) {
            let is_link = run.link.is_some();
            let active = link == Some(state.active) && self.focus.current == Some(id);
            if !(run.underline || run.strikethrough || is_link) {
                continue;
            }
            let color = run
                .color
                .unwrap_or(if is_link { theme.accent } else { foreground });
            for rect in line_boxes(&state.geometry, range) {
                let mut rule = |y: f32, height: f32| {
                    scene.primitives.push(Primitive::Quad {
                        rect: Rect { y, height, ..rect }.translated(origin),
                        color,
                        radius: 0.0,
                    });
                };
                if run.underline || is_link {
                    // The keyboard-active link gets a heavier underline.
                    rule(
                        rect.y + rect.height - node.px(3.0),
                        node.px(if active { 2.5 } else { 1.0 }),
                    );
                }
                if run.strikethrough {
                    rule(rect.y + rect.height * STRIKETHROUGH_AT, node.px(1.0));
                }
            }
        }
    }

    /// The link under a point, as an index among the block's links.
    fn link_at(&self, id: NodeId, point: Point) -> Option<usize> {
        let node = self.nodes.get(&id)?;
        let (Control::RichText { runs, .. }, Some(state)) = (&node.control, node.rich.as_ref())
        else {
            return None;
        };
        let content = aligned(node, state);
        let local = Point {
            x: point.x - content.x,
            y: point.y - content.y,
        };
        for ((_, range), link) in ranges(runs).zip(link_numbers(runs)) {
            if link.is_none() {
                continue;
            }
            if state
                .geometry
                .selection(range)
                .iter()
                .any(|rect| rect.contains(local))
            {
                return link;
            }
        }
        None
    }

    fn follow_link(&mut self, id: NodeId, link: usize) {
        if let Some(state) = self.nodes.get_mut(&id).and_then(|node| node.rich.as_mut()) {
            state.active = link;
        }
        self.queue_update(id, ControlUpdate::Choice(link));
        self.invalidate_paint(id);
    }

    pub(super) fn rich_text_event(&mut self, event: &Event) -> Option<bool> {
        match event {
            Event::PointerDown { .. } => {
                let point = self.pointer.position?;
                let id = self.hit_test(point)?;
                let pressed = self.link_at(id, point);
                self.nodes.get_mut(&id)?.rich.as_mut()?.pressed = pressed;
                None
            }
            Event::PointerUp { .. } => {
                let id = self.pointer.captured?;
                let point = self.pointer.position?;
                let link = self.link_at(id, point)?;
                if self.nodes.get(&id)?.rich.as_ref()?.pressed != Some(link) {
                    return None;
                }
                self.follow_link(id, link);
                // The generic release still runs and asks for the declaration.
                None
            }
            Event::KeyDown { key, repeat, .. } => {
                let id = self.focus.current?;
                let node = self.nodes.get(&id)?;
                let Control::RichText { links, .. } = node.control else {
                    return None;
                };
                if links == 0 || !node.enabled {
                    return None;
                }
                let active = node.rich.as_ref().map_or(0, |state| state.active);
                match key {
                    // A held key follows the link once.
                    Key::Enter | Key::Space if *repeat => {}
                    Key::Enter | Key::Space => self.follow_link(id, active),
                    Key::ArrowRight | Key::ArrowDown | Key::ArrowLeft | Key::ArrowUp => {
                        let forward = matches!(key, Key::ArrowRight | Key::ArrowDown);
                        let next = if forward {
                            (active + 1) % links
                        } else {
                            (active + links - 1) % links
                        };
                        if let Some(state) =
                            self.nodes.get_mut(&id).and_then(|node| node.rich.as_mut())
                        {
                            state.active = next;
                        }
                        self.invalidate_paint(id);
                    }
                    _ => return None,
                }
                Some(true)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use glassmere_scene::TextCluster;

    /// A selection across a change of direction covers stretches that do not
    /// touch, and they stay apart.
    #[test]
    fn selection_boxes_join_what_touches_and_nothing_else() {
        let cluster = |byte: usize, x: f32| TextCluster {
            bytes: byte..byte + 1,
            rect: Rect {
                x,
                y: 0.0,
                width: 8.0,
                height: 10.0,
            },
            rtl: byte > 1,
        };
        // Bytes 2 and 3 run right to left: the later one is to the left.
        let geometry = TextGeometry {
            clusters: vec![
                cluster(0, 0.0),
                cluster(1, 8.0),
                cluster(2, 24.0),
                cluster(3, 16.0),
            ],
            ..TextGeometry::default()
        };
        let stretches = |range| -> Vec<(f32, f32)> {
            selection_boxes(&geometry, range)
                .iter()
                .map(|rect| (rect.x, rect.width))
                .collect()
        };
        assert_eq!(stretches(0..3), [(0.0, 16.0), (24.0, 8.0)]);
        assert_eq!(stretches(0..4), [(0.0, 32.0)]);
    }
}
