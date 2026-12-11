//! What the built-in controls need measured before they are painted, and
//! how they are painted: baseline alignment, text of editors, labels and
//! hints in `prepare_controls`, then carets, selections, sliders, switches,
//! check marks and progress bars in `paint_control`, and what a
//! [`WidgetKind`](crate::widget_kind::WidgetKind) paints itself. Also what a
//! host asks about the focused text input.

use super::rich_text::selection_boxes;
use super::*;
use crate::controls::slider_track;
use alloc::vec::Vec;

/// A small flag at the top of a caret in mixed-direction text, pointing the
/// way the text at the caret runs.
pub(super) fn caret_flag(scene: &mut Scene, caret: Rect, rtl: Option<bool>, color: Color) {
    let Some(rtl) = rtl else {
        return;
    };
    scene.primitives.push(Primitive::Quad {
        rect: Rect {
            x: if rtl {
                caret.x - 4.0
            } else {
                caret.x + caret.width
            },
            y: caret.y,
            width: 4.0,
            height: 2.0,
        },
        color,
        radius: 0.0,
    });
}

impl Node {
    /// Whether the children are lined up by the baseline of their text: a row
    /// that asks for `Align::Baseline` and has more than one child. Only a
    /// row, because the children are moved down to meet each other; in a
    /// column they would be moved over one another.
    fn lines_up_baselines(&self) -> bool {
        self.kind == Kind::Row
            && self.style.align_items == crate::Align::Baseline
            && self.children.len() > 1
    }
}

impl Context {
    /// How far a node's first baseline sits below its top edge, when it holds
    /// text at all. A container answers with its first child that does.
    fn baseline_of(&self, id: NodeId, measurer: &mut impl TextMeasurer) -> Option<f32> {
        let node = self.nodes.get(&id)?;
        if !node.text.is_empty() && node.kind.text_leaf(&node.control) {
            let padding = node.style.inset();
            return Some(padding + measurer.ascent(&node.text_style()));
        }
        node.children.iter().find_map(|child| {
            let inside = self.nodes.get(child)?.bounds.y - node.bounds.y;
            Some(inside + self.baseline_of(*child, measurer)?)
        })
    }

    /// `by` is never negative: hit tests rely on a clip not moving up.
    fn shift(&mut self, id: NodeId, by: f32) {
        let Some(node) = self.nodes.get_mut(&id) else {
            return;
        };
        node.bounds.y += by;
        node.clip.y += by;
        node.paint_cache = None;
        for child in self.nodes[&id].children.clone() {
            self.shift(child, by);
        }
    }

    /// Lines the children of a row up by the baseline of their text rather
    /// than by their boxes, which is what makes labels of different sizes sit
    /// on one line.
    fn align_baselines(&mut self, rows: &[NodeId], measurer: &mut impl TextMeasurer) {
        for &row in rows {
            let children = self.nodes[&row].children.clone();
            let baselines: Vec<Option<f32>> = children
                .iter()
                .map(|child| {
                    let inside = self.nodes[child].bounds.y - self.nodes[&row].bounds.y;
                    self.baseline_of(*child, measurer)
                        .map(|baseline| inside + baseline)
                })
                .collect();
            let Some(lowest) = baselines.iter().flatten().copied().reduce(f32::max) else {
                continue;
            };
            for (child, baseline) in children.iter().zip(&baselines) {
                let Some(baseline) = baseline else {
                    continue;
                };
                let by = lowest - baseline;
                if by.abs() > 0.01 {
                    self.shift(*child, by);
                    self.pending |= Dirty::PAINT;
                }
            }
        }
    }

    /// In debug builds, holds the lists kept from an earlier frame to what a
    /// walk over the nodes finds now. It allocates nothing.
    #[cfg(debug_assertions)]
    fn check_found(&self, found: &Preparing) {
        let frame = self.frame;
        let (mut rows, mut areas, mut texts, mut rich, mut editors, mut ellipsized) =
            (0, 0, 0, 0, 0, 0);
        for (id, node) in &self.nodes {
            assert!(
                node.changed_frame != frame,
                "a node changed without a declaration"
            );
            if node.lines_up_baselines() {
                assert_eq!(found.baseline_rows.get(rows), Some(id));
                rows += 1;
            }
            match node.kind {
                Kind::TextArea => {
                    assert_eq!(found.text_areas.get(areas), Some(id));
                    areas += 1;
                }
                Kind::RichText => {
                    assert_eq!(found.rich_texts.get(texts), Some(id));
                    texts += 1;
                }
                Kind::RichEditor => {
                    assert_eq!(found.rich_editors.get(rich), Some(id));
                    rich += 1;
                }
                _ => {}
            }
            if node.editor.is_some() {
                assert_eq!(found.editors.get(editors), Some(id));
                editors += 1;
            }
            if node.ellipsizes() {
                assert_eq!(found.ellipsized.get(ellipsized), Some(id));
                ellipsized += 1;
            }
        }
        assert_eq!(
            [rows, areas, texts, rich, editors, ellipsized],
            [
                found.baseline_rows.len(),
                found.text_areas.len(),
                found.rich_texts.len(),
                found.rich_editors.len(),
                found.editors.len(),
                found.ellipsized.len(),
            ],
            "the kept lists are out of date"
        );
    }

    #[cfg(not(debug_assertions))]
    fn check_found(&self, _found: &Preparing) {}

    /// Measures and shapes what the controls paint from, once layout has
    /// given them their boxes. The lists of nodes to prepare are kept from
    /// one frame to the next until a declaration drops them.
    pub(super) fn prepare_controls(&mut self, measurer: &mut impl TextMeasurer) {
        // One walk over the nodes finds everything that needs preparing.
        // Each kind used to walk them all itself, which was seven walks a
        // frame whether anything had changed or not.
        let frame = self.frame;
        let mut found = core::mem::take(&mut self.census.preparing);
        let epoch = found.epoch;
        if found.valid {
            // Nodes come, go and change kind, style, children or editor only
            // while a declaration reconciles, and a declaration starts by
            // dropping the lists. What the last walk found is therefore still
            // what a walk finds, in the same order. Nothing is marked changed
            // in a frame that did not declare, so no label or hint is due.
            found.labelled.clear();
            found.hinted.clear();
            self.check_found(&found);
        } else {
            found.clear();
            for (id, node) in &self.nodes {
                if node.lines_up_baselines() {
                    found.baseline_rows.push(*id);
                }
                match node.kind {
                    Kind::TextArea => found.text_areas.push(*id),
                    Kind::RichText => found.rich_texts.push(*id),
                    Kind::RichEditor => found.rich_editors.push(*id),
                    Kind::Slider | Kind::RangeSlider
                        if node.changed_frame == frame && node.resolved.rtl() =>
                    {
                        found.labelled.push(*id);
                    }
                    _ => {}
                }
                if node.changed_frame == frame
                    && matches!(&node.control,
                        Control::Choice { hint, .. }
                        | Control::Submenu { hint, .. }
                        | Control::Hint(hint) if !hint.is_empty())
                {
                    found.hinted.push(*id);
                }
                if node.editor.is_some() {
                    found.editors.push(*id);
                }
                if node.ellipsizes() {
                    found.ellipsized.push(*id);
                }
            }
        }
        self.align_baselines(&found.baseline_rows, measurer);
        self.prepare_text_areas(&found.text_areas, measurer);
        for id in &found.labelled {
            let node = self.nodes.get_mut(id).unwrap();
            node.label_width = measurer
                .measure_styled(&node.text, &node.text_style(), None)
                .width;
        }
        for id in &found.hinted {
            let node = &self.nodes[id];
            let (Control::Choice { hint, .. }
            | Control::Submenu { hint, .. }
            | Control::Hint(hint)) = &node.control
            else {
                continue;
            };
            let width = measurer
                .measure_styled(hint, &node.text_style(), None)
                .width;
            self.nodes.get_mut(id).unwrap().hint_width = width;
        }
        self.prepare_ellipsis(&found.ellipsized, measurer);
        self.prepare_rich_text(&found.rich_texts, measurer);
        self.prepare_rich_editors(&found.rich_editors, measurer);
        for id in &found.editors {
            let Some(node) = self.nodes.get_mut(id) else {
                continue;
            };
            let width = (node.bounds.width - node.style.inset() * 2.0).max(1.0);
            // A forced paragraph direction aligns the text as it reads.
            let rtl = node.resolved.paragraph_rtl();
            let (resolved, wrap) = (&node.resolved, node.style.wrap);
            let reflowed = node.editor.as_mut().is_some_and(|editor| {
                editor.prepare_in(
                    measurer,
                    || resolved.text_style(wrap),
                    Some(epoch),
                    width,
                    rtl,
                )
            });
            if reflowed {
                self.invalidate_paint(*id);
            }
        }
        // The lists keep their room for the next frame, and stand for the
        // nodes until the next declaration.
        found.valid = true;
        self.census.preparing = found;
        if let Some(popup) = self.overlays.popup
            && popup.reveal_highlight
            && let Some(panel) = self
                .nodes
                .get(&popup.owner)
                .and_then(|node| node.children.first())
            && let Some(choice) = self.nodes[panel].children.get(popup.highlighted).copied()
        {
            self.scroll_into_view(choice);
            self.overlays.popup.as_mut().unwrap().reveal_highlight = false;
        }
    }

    /// A busy indicator draws what the clock says, so it asks for the next
    /// frame itself; only its own box is damaged by it. It stands still
    /// while motion is off, and while nobody can see it.
    pub(super) fn keep_busy(&mut self, id: NodeId) {
        let node = &self.nodes[&id];
        if node.busy()
            && !self.config.reduced_motion
            && node.clip.width > 0.0
            && node.clip.height > 0.0
        {
            self.animation.animating_nodes.push(id);
        }
    }

    /// Where a busy indicator is in its cycle, from 0 up to but not
    /// including 1; fixed at the start while motion is off, and for a period
    /// of zero.
    pub(super) fn busy_phase(&self, period: Duration) -> f32 {
        if self.config.reduced_motion || period.is_zero() {
            return 0.0;
        }
        let elapsed = self.now.as_nanos() % period.as_nanos();
        (elapsed as f64 / period.as_nanos() as f64) as f32
    }

    /// Paints what a control adds over its node's box: the text, selection
    /// and caret of an editor, a slider's track, and the marks the other
    /// built-in controls are drawn with.
    pub(super) fn paint_control(
        &self,
        id: NodeId,
        shown: crate::animation::Shown,
        scene: &mut Scene,
    ) {
        let node = &self.nodes[&id];
        let ink = node.ink(shown);
        if node.kind == Kind::TextArea {
            self.paint_text_area(id, ink, shown.background, scene);
        }
        if node.kind == Kind::RichEditor {
            self.paint_rich_editor(id, ink, scene);
        }
        if self.pointer.drag.as_ref().is_some_and(|drag| drag.active && (drag.over == Some(id) || (self.focus.current == Some(id) && matches!(node.control, Control::DropTarget { accepts, .. } if accepts == drag.payload.kind())))) {
            for rect in [Rect { height: 2.0, ..node.bounds }, Rect { y: node.bounds.y + node.bounds.height - 2.0, height: 2.0, ..node.bounds }] {
                scene.primitives.push(Primitive::Quad { rect, color: self.config.theme.accent, radius: 0.0 });
            }
        }
        if let Some(editor) = node.editor.as_ref().filter(|_| !node.read_only()) {
            let content = node.content_box();
            let origin = Point {
                x: content.x - editor.scroll_x + editor.align_x,
                y: content.y,
            };
            scene.primitives.push(Primitive::PushClip(content));
            if node.enabled && !editor.composing() {
                let range = editor.shown_range(editor.selection.range());
                for rect in selection_boxes(&editor.geometry, range) {
                    scene.primitives.push(Primitive::Quad {
                        rect: rect.translated(origin),
                        color: if self.focus.current == Some(id) {
                            self.config.theme.highlight
                        } else {
                            self.config.theme.selection_inactive
                        },
                        radius: 0.0,
                    });
                }
            }
            let display = editor.shown();
            let placeholder = if let Control::TextInput { placeholder, .. } = &node.control {
                placeholder.as_str()
            } else {
                ""
            };
            scene.primitives.push(Primitive::StyledText {
                rect: Rect {
                    x: origin.x,
                    y: origin.y,
                    width: editor.geometry.size.width.max(content.width) + 2.0,
                    height: content.height,
                },
                text: if display.is_empty() {
                    placeholder.into()
                } else {
                    display.clone()
                },
                style: TextStyle {
                    wrap: TextWrap::None,
                    ..node.text_style()
                },
                color: if node.enabled && display.is_empty() {
                    self.config.theme.text_muted
                } else {
                    ink
                },
            });
            if let Some(range) = editor.composition_range() {
                for rect in editor.geometry.selection(editor.shown_range(range)) {
                    scene.primitives.push(Primitive::Quad {
                        rect: Rect {
                            y: rect.y + rect.height - 2.0,
                            height: 1.0,
                            ..rect
                        }
                        .translated(origin),
                        color: self.config.theme.accent,
                        radius: 0.0,
                    });
                }
            }
            if self.focus.current == Some(id)
                && node.enabled
                && let Some(caret) = editor.caret()
            {
                // The caret is in the colour of the text, as `caret-color: auto`
                // is: a style may put the text on a fill `text` is not read on.
                let color = node.resolved.foreground;
                scene.primitives.push(Primitive::Quad {
                    rect: caret.translated(origin),
                    color,
                    radius: 0.0,
                });
                caret_flag(
                    scene,
                    caret.translated(origin),
                    editor.caret_direction(),
                    color,
                );
            }
            scene.primitives.push(Primitive::PopClip);
        }
        match node.control {
            Control::Widget(ref widget) => widget.paint(&PaintCx::new(self, id, shown), scene),
            Control::RangeSlider { .. } => self.paint_range_track(node, scene),
            _ => {}
        }
    }

    /// A range slider's track, with the part between its thumbs filled. The
    /// thumbs are its children, so they are drawn over it.
    fn paint_range_track(&self, node: &Node, scene: &mut Scene) {
        let thumbs: Vec<(f64, (f64, f64))> = node
            .children
            .iter()
            .filter_map(|child| self.nodes[child].range_thumb())
            .collect();
        let [(low, span), (high, _)] = thumbs[..] else {
            return;
        };
        let track = slider_track(node.bounds);
        let at = |value: f64| ((value - span.0) / (span.1 - span.0)) as f32;
        let (from, to) = if node.resolved.rtl() {
            (1.0 - at(high), 1.0 - at(low))
        } else {
            (at(low), at(high))
        };
        scene.primitives.push(Primitive::Quad {
            rect: track,
            color: if node.enabled {
                self.config.theme.track
            } else {
                self.config.theme.control
            },
            radius: 2.0,
        });
        scene.primitives.push(Primitive::Quad {
            rect: Rect {
                x: track.x + track.width * from,
                width: track.width * (to - from),
                ..track
            },
            color: if node.enabled {
                self.config.theme.accent
            } else {
                self.config.theme.text_disabled
            },
            radius: 2.0,
        });
    }

    /// The part of a progress bar that is done, or the segment that sweeps
    /// along an indeterminate one. The bar's background is its track.
    /// What a busy indicator is drawn in: the accent, unless its style says.
    pub(super) fn busy_color(&self, node: &Node) -> Color {
        if node.enabled {
            node.style.foreground.unwrap_or(self.config.theme.accent)
        } else {
            self.config.theme.text_disabled
        }
    }

    /// Logical candidate-window anchor, clamped to the active input's content box.
    pub fn ime_cursor_rect(&self) -> Option<Rect> {
        if let Some(caret) = self.area_caret().or_else(|| self.rich_caret()) {
            return Some(caret);
        }
        let node = self.nodes.get(&self.focus.current?)?;
        let editor = node.editor.as_ref().filter(|_| !node.read_only())?;
        let caret = editor.caret()?;
        let padding = node.style.inset();
        Some(
            caret
                .translated(Point {
                    x: node.bounds.x + padding - editor.scroll_x + editor.align_x,
                    y: node.bounds.y + padding,
                })
                .intersect(node.clip),
        )
    }

    /// Whether the focused widget takes typed text: an editable field, text
    /// area or rich editor. A read-only one does not. Hosts use
    /// it to turn the input method on and to decide whether a key press is
    /// text or a shortcut.
    pub fn accepts_text(&self) -> bool {
        self.area_accepts_text()
            || self.rich_accepts_text()
            || self
                .focus
                .current
                .and_then(|id| self.nodes.get(&id))
                .is_some_and(|node| node.enabled && node.editor.is_some() && !node.read_only())
    }

    /// Whether the focused editor has input-method composition in progress.
    /// A host leaves most key presses to the input method then; the winit
    /// host still passes on Escape and Tab.
    pub fn composing_text(&self) -> bool {
        self.area_composing()
            || self.rich_composing()
            || self
                .focus
                .current
                .and_then(|id| self.nodes.get(&id))
                .and_then(|node| node.editor.as_ref())
                .is_some_and(|editor| editor.composing())
    }

    /// The text selected in the focused single-line field or selectable text,
    /// for a copy: empty when nothing is selected. `None` when the focus is on
    /// no such node, and for a password field. Text areas and rich editors keep
    /// their text in the application's own document and are not read here.
    pub fn selected_text(&self) -> Option<&str> {
        self.nodes
            .get(&self.focus.current?)?
            .editor
            .as_ref()
            .and_then(|editor| editor.selected_text())
    }
}

/// The kept lists are only worth anything if a frame without a declaration
/// uses them, and the check of them is what shows that they are used.
#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;
    use crate::{MonospaceMeasurer, TextInput};

    const WINDOW: Size = Size::new(320.0, 200.0);

    #[test]
    #[should_panic(expected = "the kept lists are out of date")]
    fn a_frame_without_a_declaration_holds_the_kept_lists_to_the_nodes() {
        let mut context = Context::new();
        context.run(WINDOW, &mut MonospaceMeasurer, |ui| {
            ui.keyed("name", |ui| {
                ui.text_input(TextInput::new("Name"), "Ada", |_| ());
            });
        });
        assert!(context.census.preparing.valid);
        let root = context.root();
        context.census.preparing.editors.push(root);
        context.refresh(WINDOW, &mut MonospaceMeasurer);
    }
}
