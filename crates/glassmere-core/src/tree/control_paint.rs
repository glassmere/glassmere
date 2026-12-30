//! What the built-in controls need measured before they are painted, and
//! how they are painted: baseline alignment, text of editors, labels and
//! hints in `prepare_controls`, then carets, selections, sliders, switches,
//! check marks and progress bars in `paint_control`, and what a
//! [`WidgetKind`](crate::widget_kind::WidgetKind) paints itself. Also what a
//! host asks about the focused text input.

use super::rich_text::selection_boxes;
use super::*;
use alloc::vec::Vec;

/// A small flag at the top of a caret in mixed-direction text, pointing the
/// way the text at the caret runs.
pub(super) fn caret_flag(
    scene: &mut Scene,
    caret: Rect,
    rtl: Option<bool>,
    color: Color,
    zoom: f32,
) {
    let Some(rtl) = rtl else {
        return;
    };
    scene.primitives.push(Primitive::Quad {
        rect: Rect {
            x: if rtl {
                caret.x - 4.0 * zoom
            } else {
                caret.x + caret.width
            },
            y: caret.y,
            width: 4.0 * zoom,
            height: 2.0 * zoom,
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
            let top = self.text_place(node).0.y - node.bounds.y;
            return Some(top + measurer.ascent(&node.text_style()));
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
        // Its ancestors may have kept the chunk it was drawn into while the
        // bounds walk only moved it.
        self.invalidate_paint(id);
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
                Kind::TextArea if self.attached(*id) => {
                    assert_eq!(found.text_areas.get(areas), Some(id));
                    areas += 1;
                }
                Kind::RichText => {
                    assert_eq!(found.rich_texts.get(texts), Some(id));
                    texts += 1;
                }
                Kind::RichEditor if self.attached(*id) => {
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
        // A text and its style change only with a declaration, so what is cut
        // or shaped to a width stands until one, or until something says that
        // a width, a text or an editor is no longer what it was.
        let resized = core::mem::take(&mut self.census.resized) || !found.valid;
        let ellipses_changed = core::mem::take(&mut self.census.ellipses_due);
        let ellipses_due = ellipses_changed || resized;
        let editors_due = core::mem::take(&mut self.census.editors_due) || resized;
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
                    // An editor in a dock tab that is not selected waits until it is.
                    Kind::TextArea if self.attached(*id) => found.text_areas.push(*id),
                    Kind::RichText => found.rich_texts.push(*id),
                    Kind::RichEditor if self.attached(*id) => found.rich_editors.push(*id),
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
        self.prepare_ellipsis(&found.ellipsized, measurer, ellipses_due, ellipses_changed);
        self.prepare_rich_text(&found.rich_texts, measurer);
        self.prepare_rich_editors(&found.rich_editors, measurer);
        // A label cut at the start shapes what is shown, so a new cut is due too.
        self.prepare_editors(&found.editors, epoch, measurer, editors_due || ellipses_due);
        // The lists keep their room for the next frame, and stand for the
        // nodes until the next declaration.
        found.valid = true;
        self.census.preparing = found;
        if let Some(popup) = self.overlays.popup
            && popup.reveal_highlight
            && let Some(row) = self.highlighted_row(popup)
        {
            self.scroll_into_view(row);
            self.overlays.popup.as_mut().unwrap().reveal_highlight = false;
        }
    }

    /// Shapes the text of the editors of `ids` and keeps their carets in view.
    /// With `due` false the caller knows that no editor of theirs and no
    /// width has changed since they were last prepared, and that each was
    /// left with nothing to do, and none is looked at; a debug build prepares
    /// them all the same and holds the caller to it.
    fn prepare_editors(
        &mut self,
        ids: &[NodeId],
        epoch: u64,
        measurer: &mut impl TextMeasurer,
        due: bool,
    ) {
        if !due && !cfg!(debug_assertions) {
            return;
        }
        let mut unsettled = false;
        for id in ids {
            let Some(node) = self.nodes.get_mut(id) else {
                continue;
            };
            let width = (node.bounds.width - node.style.inset() * 2.0).max(1.0);
            // A forced paragraph direction aligns the text as it reads.
            let rtl = node.resolved.paragraph_rtl();
            let cut = node.cut_start();
            if let Some(editor) = node.editor.as_mut() {
                editor.cut = cut;
            }
            let (resolved, wrap) = (&node.resolved, node.style.wrap);
            let caret_room = node.px(2.0);
            let reflowed = node.editor.as_mut().is_some_and(|editor| {
                editor.caret_room = caret_room;
                let reflowed = editor.prepare_in(
                    measurer,
                    || resolved.text_style(wrap),
                    Some(epoch),
                    width,
                    rtl,
                );
                unsettled |= !editor.at_rest();
                reflowed
            });
            debug_assert!(
                due || !(reflowed || unsettled),
                "an editor or its width changed without `editors_due`"
            );
            if reflowed {
                self.invalidate_paint(*id);
            }
        }
        // One that moved has yet to find that it moves no further.
        self.census.editors_due |= unsettled;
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
        self.paint_drop_outline(id, node.bounds, shown.radius, scene);
        if let Some(editor) = node.editor.as_ref().filter(|_| !node.read_only()) {
            let content = node.content_box();
            let origin = node.field_origin(editor);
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
                    width: editor.geometry.size.width.max(content.width) + editor.caret_room,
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
                            y: rect.y + rect.height - node.px(2.0),
                            height: node.px(1.0),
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
                let caret = Rect {
                    width: node.px(caret.width),
                    ..caret.translated(origin)
                };
                scene.primitives.push(Primitive::Quad {
                    rect: caret,
                    color,
                    radius: 0.0,
                });
                caret_flag(scene, caret, editor.caret_direction(), color, node.zoom);
            }
            scene.primitives.push(Primitive::PopClip);
        }
        match node.control {
            Control::Widget(ref widget) => {
                let from = scene.primitives.len();
                widget.paint(&PaintCx::new(self, id, shown), scene);
                zoom::scale_painted(scene, from, node.zoom);
            }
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
        let track = node.slider_track();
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
            radius: node.px(2.0),
        });
        scene.primitives.push(Primitive::Quad {
            rect: Rect {
                x: track.x + track.width * from,
                width: track.width * (to - from),
                ..track
            },
            color: if node.enabled {
                self.accent_of(node)
            } else {
                self.config.theme.text_disabled
            },
            radius: node.px(2.0),
        });
    }

    /// The part of a progress bar that is done, or the segment that sweeps
    /// along an indeterminate one. The bar's background is its track.
    /// What a busy indicator is drawn in: its style's `foreground`, else its
    /// accent.
    pub(super) fn busy_color(&self, node: &Node) -> Color {
        if node.enabled {
            node.style
                .foreground
                .unwrap_or_else(|| self.accent_of(node))
        } else {
            self.config.theme.text_disabled
        }
    }

    /// What `node` draws the part of itself that shows its state in: its
    /// style's `accent_color`, else the theme's `accent`.
    pub(super) fn accent_of(&self, node: &Node) -> Color {
        node.style.accent_color.unwrap_or(self.config.theme.accent)
    }

    /// Logical candidate-window anchor, clamped to the active input's content box.
    pub fn ime_cursor_rect(&self) -> Option<Rect> {
        if let Some(caret) = self.area_caret().or_else(|| self.rich_caret()) {
            return Some(caret);
        }
        let node = self.nodes.get(&self.focus.current?)?;
        let editor = node.editor.as_ref().filter(|_| !node.read_only())?;
        let caret = editor.caret()?;
        Some(
            caret
                .translated(node.field_origin(editor))
                .intersect(node.clip),
        )
    }

    /// Whether the focused widget takes typed text: an editable field, text
    /// area or rich editor, or a data grid that is about to open an editor
    /// that does. A read-only one does not. Hosts use
    /// it to turn the input method on and to decide whether a key press is
    /// text or a shortcut.
    pub fn accepts_text(&self) -> bool {
        self.area_accepts_text()
            || self.rich_accepts_text()
            || self.grid_opens_editor()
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
/// uses them, and the check of them is what shows that they are used. The
/// same goes for the lines and the editors such a frame leaves as they were;
/// the rest is what has it cut or prepare them again all the same.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::widget_kind::WidgetFlags;
    use crate::{
        DockLayout, DockNode, DockOptions, DockPanel, Label, Length, MonospaceMeasurer,
        RichDocument, RichEditorOptions, TextInput, TextMove,
    };
    use alloc::boxed::Box;
    use alloc::string::String;
    use core::cell::RefCell;

    const WINDOW: Size = Size::new(320.0, 200.0);
    const NARROW: Size = Size::new(120.0, 200.0);
    const WIDE: Size = Size::new(900.0, 200.0);
    const LONG: &str = "The quick brown fox jumps over the lazy dog";

    /// A label and a field as wide as the window, each holding `LONG`.
    fn declare(context: &mut Context, size: Size) {
        context.run(size, &mut MonospaceMeasurer, |ui| {
            let wide = Style::default().width(Length::Percent(1.0));
            ui.keyed("label", |ui| {
                ui.label(Label::new(LONG).style(wide.clone()));
            });
            ui.keyed("field", |ui| {
                ui.text_input(TextInput::new("Name").style(wide), LONG, |_| ());
            });
        });
        // A field settles in the frame after the one that shaped it.
        context.refresh(size, &mut MonospaceMeasurer);
    }

    fn shown(context: &Context, key: &str) -> String {
        let id = context.find(&[key]).unwrap();
        context.nodes[&id].shown_text().into()
    }

    fn field(context: &Context) -> &Editor {
        let id = context.find(&["field"]).unwrap();
        context.nodes[&id].editor.as_deref().unwrap()
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "without `ellipses_due`")]
    fn a_frame_without_a_declaration_leaves_the_lines_as_they_were_cut() {
        let mut context = Context::new();
        declare(&mut context, WINDOW);
        let label = context.find(&["label"]).unwrap();
        live_mut(&mut context.nodes, label).ellipsis = None;
        context.refresh(WINDOW, &mut MonospaceMeasurer);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "without `editors_due`")]
    fn a_frame_without_a_declaration_leaves_the_editors_as_they_were_prepared() {
        let mut context = Context::new();
        declare(&mut context, WINDOW);
        let id = context.find(&["field"]).unwrap();
        let editor = live_mut(&mut context.nodes, id).editor.as_mut().unwrap();
        editor.apply(TextEdit::Insert("!".into()));
        context.refresh(WINDOW, &mut MonospaceMeasurer);
    }

    #[test]
    fn a_frame_without_a_declaration_cuts_a_line_again_in_a_window_of_another_width() {
        let mut context = Context::new();
        declare(&mut context, WINDOW);
        let cut = shown(&context, "label");
        assert!(cut.ends_with('\u{2026}'), "{cut}");
        context.refresh(NARROW, &mut MonospaceMeasurer);
        let narrow = shown(&context, "label");
        assert!(narrow.ends_with('\u{2026}'), "{narrow}");
        assert!(narrow.len() < cut.len(), "{cut} then {narrow}");
        context.refresh(WIDE, &mut MonospaceMeasurer);
        assert_eq!(shown(&context, "label"), LONG);
    }

    #[test]
    fn a_line_that_fitted_when_it_was_made_is_cut_in_a_narrower_window() {
        let mut context = Context::new();
        declare(&mut context, WIDE);
        assert_eq!(shown(&context, "label"), LONG);
        context.refresh(NARROW, &mut MonospaceMeasurer);
        let narrow = shown(&context, "label");
        assert!(narrow.ends_with('\u{2026}'), "{narrow}");
        context.refresh(WIDE, &mut MonospaceMeasurer);
        assert_eq!(shown(&context, "label"), LONG);
    }

    #[test]
    fn a_frame_without_a_declaration_keeps_the_caret_in_view_in_a_window_of_another_width() {
        let mut context = Context::new();
        declare(&mut context, WINDOW);
        // The caret is at the end of a text longer than the field.
        let scrolled = field(&context).scroll_x;
        assert!(scrolled > 0.0);
        context.refresh(NARROW, &mut MonospaceMeasurer);
        assert_eq!(
            field(&context).scroll_x,
            scrolled + WINDOW.width - NARROW.width
        );
        context.refresh(WIDE, &mut MonospaceMeasurer);
        assert_eq!(field(&context).scroll_x, 0.0);
    }

    #[test]
    fn a_frame_without_a_declaration_shapes_what_was_typed() {
        let mut context = Context::new();
        declare(&mut context, WINDOW);
        let id = context.find(&["field"]).unwrap();
        context.focus_control(id);
        context.refresh(WINDOW, &mut MonospaceMeasurer);
        let (width, scrolled) = (
            field(&context).geometry.size.width,
            field(&context).scroll_x,
        );
        assert!(context.event(Event::Text(TextEdit::Insert("!!!".into()))));
        context.refresh(WINDOW, &mut MonospaceMeasurer);
        let grown = field(&context).geometry.size.width - width;
        assert!(grown > 0.0);
        assert_eq!(field(&context).scroll_x, scrolled + grown);
    }

    #[test]
    fn a_frame_after_an_editor_was_changed_prepares_it_again() {
        let mut context = Context::new();
        declare(&mut context, WINDOW);
        assert!(field(&context).scroll_x > 0.0);
        let id = context.find(&["field"]).unwrap();
        context.editor_mut(id).unwrap().apply(TextEdit::Move {
            direction: TextMove::DocumentStart,
            select: false,
            word: false,
        });
        context.refresh(WINDOW, &mut MonospaceMeasurer);
        assert_eq!(field(&context).scroll_x, 0.0);
    }

    /// Such an editor would go through all its paragraphs in every frame.
    #[test]
    fn an_editor_in_a_dock_tab_that_is_not_selected_is_not_prepared() {
        let document = RichDocument::new();
        #[cfg(feature = "std")]
        let code = crate::TextDocument::new();
        let panels = [DockPanel::new("a", "A"), DockPanel::new("b", "B")];
        let mut layout = DockLayout::new(DockNode::tabs(["a", "b"]));
        let mut context = Context::new();
        for tab in ["a", "b"] {
            layout.activate(tab);
            context.run(WINDOW, &mut MonospaceMeasurer, |ui| {
                ui.dock(
                    &layout,
                    &panels,
                    DockOptions::default(),
                    |_| (),
                    |ui, _| {
                        ui.rich_editor(&document, RichEditorOptions::default(), |_| ());
                        #[cfg(feature = "std")]
                        ui.text_area(&code, crate::CodeEditorOptions::default(), |_| ());
                    },
                );
            });
        }
        let count = |kind| context.nodes.values().filter(|n| n.kind == kind).count();
        let found = &context.census.preparing;
        assert_eq!(count(Kind::RichEditor), 2);
        assert_eq!(found.rich_editors.len(), 1);
        assert_eq!(found.text_areas.len(), count(Kind::TextArea) / 2);
    }

    /// Three one-line labels, each as wide as the window, with the second one
    /// as `variant` says; a window of `size`.
    fn labels(context: &mut Context, size: Size, variant: &(&str, f32)) {
        context.run(size, &mut MonospaceMeasurer, |ui| {
            let wide = Style::default().width(Length::Percent(1.0));
            ui.keyed("first", |ui| ui.label(Label::new(LONG).style(wide.clone())));
            ui.keyed("second", |ui| {
                ui.label(Label::new(variant.0).style(wide.clone().padding(variant.1)));
            });
            ui.keyed("third", |ui| ui.label(Label::new(LONG).style(wide.clone())));
            // A text leaf with room before its text, as much as the padding.
            ui.keyed("led", |ui| {
                ui.control(
                    WidgetKey::named("led"),
                    Kind::Widget,
                    variant.0.into(),
                    wide,
                    Control::Widget(Box::new(Led(variant.1))),
                );
            });
        });
    }

    #[test]
    fn a_declaration_cuts_what_changed_and_leaves_what_did_not_as_a_fresh_one_would() {
        const SHORT: &str = "Fits";
        let steps = [
            (WINDOW, (LONG, 0.0)),
            // The window, then one text, then one padding, then both back.
            (NARROW, (LONG, 0.0)),
            (NARROW, (SHORT, 0.0)),
            (NARROW, (SHORT, 30.0)),
            (NARROW, (LONG, 30.0)),
            (WIDE, (LONG, 30.0)),
            (WIDE, (LONG, 0.0)),
            (WINDOW, (LONG, 0.0)),
            // Nothing changed.
            (WINDOW, (LONG, 0.0)),
        ];
        let mut context = Context::new();
        for (size, variant) in &steps {
            labels(&mut context, *size, variant);
            let mut fresh = Context::new();
            labels(&mut fresh, *size, variant);
            for key in ["first", "second", "third", "led"] {
                assert_eq!(
                    shown(&context, key),
                    shown(&fresh, key),
                    "{key} at {size:?} with {variant:?}"
                );
            }
        }
    }

    #[test]
    fn a_line_is_cut_when_it_is_wider_than_its_room_by_more_than_a_hundredth() {
        let bare = Style::default().padding(0.0);
        let mut context = Context::new();
        context.run(WIDE, &mut MonospaceMeasurer, |ui| {
            ui.keyed("label", |ui| ui.label(Label::new(LONG).style(bare.clone())));
        });
        let width = context.nodes[&context.find(&["label"]).unwrap()]
            .bounds
            .width;
        assert!(width > 100.0 && width < WIDE.width, "{width}");
        // The room a line has, less than it needs by this much.
        for (short_by, cut) in [
            (-1.0, false),
            (0.0, false),
            (0.005, false),
            (0.5, true),
            (1.0, true),
            (20.0, true),
        ] {
            let mut context = Context::new();
            // Declared twice, so that the second finds the first's cut.
            for _ in 0..2 {
                context.run(WIDE, &mut MonospaceMeasurer, |ui| {
                    let room = Style::default()
                        .padding(0.0)
                        .width(Length::Px(width - short_by));
                    ui.keyed("label", |ui| ui.label(Label::new(LONG).style(room)));
                });
            }
            let shown = shown(&context, "label");
            assert_eq!(shown != LONG, cut, "short by {short_by}: {shown}");
        }
    }

    /// A text that changes with no declaration.
    #[derive(Clone)]
    struct Caption(Rc<RefCell<(u64, String)>>);

    impl crate::TextSource for Caption {
        fn version(&self) -> u64 {
            self.0.borrow().0
        }

        fn text(&self) -> String {
            self.0.borrow().1.clone()
        }
    }

    #[test]
    fn a_frame_without_a_declaration_cuts_the_new_text_of_a_bound_label() {
        let caption = Caption(Rc::new(RefCell::new((0, LONG.into()))));
        let mut context = Context::new();
        context.run(WINDOW, &mut MonospaceMeasurer, |ui| {
            ui.keyed("label", |ui| ui.bound_label(&caption));
        });
        let width = context.nodes[&context.find(&["label"]).unwrap()]
            .bounds
            .width;
        assert!(shown(&context, "label").starts_with("The quick"));
        *caption.0.borrow_mut() = (1, "Pack my box with five dozen liquor jugs, quickly".into());
        context.refresh(WINDOW, &mut MonospaceMeasurer);
        // The box is as wide as it was: only the text is another.
        let label = &context.nodes[&context.find(&["label"]).unwrap()];
        assert_eq!(label.bounds.width, width);
        let cut = label.shown_text();
        assert!(
            cut.starts_with("Pack my") && cut.ends_with('\u{2026}'),
            "{cut}"
        );
    }

    /// A text leaf that keeps the room it holds before its text.
    #[derive(Clone, Debug, PartialEq)]
    struct Led(f32);

    impl WidgetKind for Led {
        fn flags(&self) -> WidgetFlags {
            WidgetFlags::TEXT_LEAF
        }

        fn lead(&self) -> f32 {
            self.0
        }
    }

    #[test]
    fn a_frame_after_a_widget_was_changed_cuts_its_line_again() {
        let mut context = Context::new();
        context.run(WINDOW, &mut MonospaceMeasurer, |ui| {
            ui.control(
                WidgetKey::named("led"),
                Kind::Widget,
                LONG.into(),
                Style::default().width(Length::Percent(1.0)),
                Control::Widget(Box::new(Led(0.0))),
            );
        });
        let id = context.find(&["led"]).unwrap();
        let cut = shown(&context, "led");
        assert!(cut.ends_with('\u{2026}'), "{cut}");
        context.with_widget(id, |_, cx| cx.widget_mut::<Led>(id).unwrap().0 = 80.0);
        context.refresh(WINDOW, &mut MonospaceMeasurer);
        let narrow = shown(&context, "led");
        assert!(narrow.len() < cut.len(), "{cut} then {narrow}");
    }

    #[test]
    #[cfg(debug_assertions)]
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
