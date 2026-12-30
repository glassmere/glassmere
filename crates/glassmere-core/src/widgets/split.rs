//! Split panes: two panes with a divider between them that the pointer
//! drags and the arrow keys, Home and End move. The application owns the
//! share of the first pane; the divider asks for a new one, held to the
//! panes' minimums.

use crate::Edges;
use crate::controls::{Control, ControlUpdate};
use crate::ui::{Element, Kind, Ui, WidgetKey};
use crate::widget_kind::{InputCx, WidgetFlags, WidgetKind};
use crate::{Axis, Cursor, Key, Length, NumericValue, Role, Style, Theme};
use alloc::boxed::Box;
use glassmere_scene::{Color, Point, Size};

/// Sizes and style of a `Ui::split`. [`Default`] gives 80 px minimum panes, a
/// 6 px divider and a container that fills its parent.
#[derive(Clone, Debug, PartialEq)]
pub struct SplitOptions {
    /// Minimum size of the first pane along the split, in logical pixels.
    pub min_first: f32,
    /// Minimum size of the second pane along the split, in logical pixels.
    pub min_second: f32,
    /// Divider thickness in logical pixels.
    pub divider: f32,
    /// Style of the split container; give it a size.
    pub style: Style,
}

impl Default for SplitOptions {
    fn default() -> Self {
        Self {
            min_first: 80.0,
            min_second: 80.0,
            divider: 6.0,
            style: Style::default()
                .width(Length::Percent(1.0))
                .height(Length::Percent(1.0)),
        }
    }
}

impl<M: 'static> Ui<'_, M> {
    /// Two panes separated by a draggable divider. `ratio` is the first
    /// pane's share of the space along `axis`, between 0.0 and 1.0; pixel
    /// minimums clamp both sides. A split too small for both minimums and the
    /// divider lowers the two in proportion, so both panes stay inside it.
    /// Dragging the divider sends `on` of the new share. The divider is
    /// focusable and moves with the arrow keys, Home and End.
    #[track_caller]
    pub fn split(
        &mut self,
        ratio: f32,
        axis: Axis,
        options: SplitOptions,
        on: impl Fn(f32) -> M + 'static,
        first: impl FnOnce(&mut Ui<'_, M>),
        second: impl FnOnce(&mut Ui<'_, M>),
    ) {
        let key = self.next_key();
        let kind = match axis {
            Axis::Horizontal => Kind::SplitRow,
            Axis::Vertical => Kind::Split,
        };
        let share = if ratio.is_finite() {
            ratio.clamp(0.0, 1.0)
        } else {
            0.5
        };
        let (min_first, min_second) = self.split_minimums(&key, kind, axis, &options);
        let mut style = options.style.clone();
        style.gap = 0.0;
        let first_style = match axis {
            Axis::Horizontal => Style::default()
                .width(Length::Percent(share))
                .min_width(Length::Px(min_first))
                .height(Length::Percent(1.0)),
            Axis::Vertical => Style::default()
                .height(Length::Percent(share))
                .min_height(Length::Px(min_first))
                .width(Length::Percent(1.0)),
        }
        // A share that leaves the second pane less than its minimum yields.
        .shrink(1.0)
        .gap(0.0);
        let divider_style = match axis {
            Axis::Horizontal => Style::default()
                .width(Length::Px(options.divider))
                .height(Length::Percent(1.0)),
            Axis::Vertical => Style::default()
                .height(Length::Px(options.divider))
                .width(Length::Percent(1.0)),
        };
        let second_style = match axis {
            Axis::Horizontal => Style::default()
                .min_width(Length::Px(min_second))
                .height(Length::Percent(1.0)),
            Axis::Vertical => Style::default()
                .min_height(Length::Px(min_second))
                .width(Length::Percent(1.0)),
        }
        // It takes what the first pane leaves, whatever its content's size,
        // so only the first pane gives way when the two do not fit.
        .basis(Length::Px(0.0))
        .grow(1.0)
        .shrink(1.0)
        .gap(0.0);
        self.group(key, kind, style, |ui| {
            ui.group(
                WidgetKey::named("$first"),
                Kind::Container,
                first_style,
                first,
            );
            ui.push(Element {
                style: divider_style,
                enabled: ui.enabled,
                control: Control::Widget(Box::new(Divider {
                    axis,
                    fraction: share,
                    min_first,
                    min_second,
                })),
                ..Element::new(WidgetKey::Named("$divider".into()), Kind::Widget)
            });
            ui.group(
                WidgetKey::named("$second"),
                Kind::Container,
                second_style,
                second,
            );
        });
        self.set_control(Control::Widget(Box::new(SplitWidget { axis })));
        self.set_handler(crate::app::Handler::Map(Box::new(
            move |update| match update {
                ControlUpdate::Number(number) if number.is_finite() => {
                    Some(on((number as f32).clamp(0.0, 1.0)))
                }
                _ => None,
            },
        )));
    }
}

impl<M: 'static> Ui<'_, M> {
    /// The panes' minimums, lowered in proportion when the split was last
    /// laid out too small for both and the divider. Before it has been laid
    /// out the window is the most room it can have: minimums too big for it
    /// are lowered to fit it, and a declaration that follows has the split's
    /// own size.
    fn split_minimums(
        &mut self,
        key: &WidgetKey,
        kind: Kind,
        axis: Axis,
        options: &SplitOptions,
    ) -> (f32, f32) {
        let (first, second) = (options.min_first.max(0.0), options.min_second.max(0.0));
        let laid_out = self
            .context
            .child(self.parent, key, kind)
            .and_then(|split| self.context.read_viewport(split, axis));
        let along = |size: Size| match axis {
            Axis::Horizontal => size.width,
            Axis::Vertical => size.height,
        };
        let window = along(self.window_room()).max(0.0);
        let before = along(self.context.scene().size) / self.zoom;
        // One as large as the window was follows it: where nothing but the
        // minimums gives a split its size, lowered ones would keep it small.
        // One that did not fit the window does so once the window is larger.
        let room = match laid_out {
            Some(own) if own < before - 0.5 => own,
            Some(own) if own > before + 0.5 => own.max(window),
            _ => window,
        };
        // The panes share what the split's padding and border leave.
        // ponytail: padding a stylesheet gives the split is not seen here.
        let style = &options.style;
        let padding = style.padding_sides.unwrap_or(Edges::all(style.padding));
        let border = style.border_sides.unwrap_or(Edges::all(style.border));
        let inset = |sides: Edges| match axis {
            Axis::Horizontal => sides.left.max(0.0) + sides.right.max(0.0),
            Axis::Vertical => sides.top.max(0.0) + sides.bottom.max(0.0),
        };
        let extent = room - inset(padding) - inset(border) - options.divider.max(0.0);
        let total = first + second;
        // A split that has just appeared may be smaller than the window, and so
        // may one that was as large as the window had been: only the next
        // declaration knows its size.
        if laid_out.is_none_or(|own| window != before && own != room) && total > 0.0 {
            self.await_layout();
        }
        if extent >= total || total <= 0.0 {
            return (first, second);
        }
        let fit = extent.max(0.0) / total;
        (first * fit, second * fit)
    }
}

/// The split container.
#[derive(Clone, Debug, PartialEq)]
struct SplitWidget {
    axis: Axis,
}

impl WidgetKind for SplitWidget {}

/// The divider between the panes.
#[derive(Clone, Debug, PartialEq)]
struct Divider {
    axis: Axis,
    /// The first pane's share.
    fraction: f32,
    min_first: f32,
    min_second: f32,
}

/// How far into the divider, along the split, the press that drags it was.
struct Taken(f32);

impl Divider {
    /// Asks the split for a share of `fraction`, held to the panes' minimums.
    fn move_to(&self, cx: &mut InputCx<'_>, fraction: f32) -> bool {
        let this = cx.this();
        if !this.enabled() {
            return false;
        }
        let Some(owner) = this.parent() else {
            return false;
        };
        let own = this.bounds();
        let split = owner.bounds();
        let owner = owner.id();
        let id = this.id();
        // The share is of the whole split, as the first pane is laid out.
        let extent = match self.axis {
            Axis::Horizontal => split.width,
            Axis::Vertical => split.height,
        };
        let usable = extent - own.width.min(own.height);
        let (low, high) = if usable > 0.0 {
            (
                (self.min_first / extent).min(1.0),
                ((usable - self.min_second) / extent).max(0.0),
            )
        } else {
            (0.0, 1.0)
        };
        let fraction = if fraction.is_finite() {
            fraction
        } else {
            self.fraction
        };
        // Minimums lowered to just fit leave one share, which rounding can put a
        // hair past itself: the middle of the two is that share.
        let next = if low <= high {
            fraction.clamp(low, high)
        } else {
            f32::midpoint(low, high)
        };
        if (next - self.fraction).abs() < f32::EPSILON {
            return false;
        }
        // Until the next declaration says otherwise, the divider is where it
        // was moved, so a drag or a key that follows starts from there.
        if let Some(divider) = cx.widget_mut::<Divider>(id) {
            divider.fraction = next;
        }
        cx.update(owner, ControlUpdate::Number(f64::from(next)));
        true
    }
}

impl WidgetKind for Divider {
    fn label(&self) -> Option<&str> {
        Some("Splitter")
    }

    fn name(&self) -> &'static str {
        "Divider"
    }

    fn role(&self) -> Option<Role> {
        Some(Role::Splitter)
    }

    fn role_description(&self) -> Option<&'static str> {
        Some("glassmere-splitter")
    }

    fn orientation(&self) -> Option<Axis> {
        Some(self.axis)
    }

    fn cursor(&self) -> Option<Cursor> {
        Some(match self.axis {
            Axis::Horizontal => Cursor::ColResize,
            Axis::Vertical => Cursor::RowResize,
        })
    }

    fn numeric(&self) -> Option<NumericValue> {
        Some(NumericValue {
            value: f64::from(self.fraction) * 100.0,
            min: 0.0,
            max: 100.0,
            step: 1.0,
        })
    }

    fn take_number(&self, cx: &mut InputCx<'_>, number: f64) -> Option<bool> {
        Some(self.move_to(cx, (number / 100.0) as f32))
    }

    fn press(&self, cx: &mut InputCx<'_>, position: Point) -> Option<bool> {
        let this = cx.this();
        let (own, id) = (this.bounds(), this.id());
        let taken = match self.axis {
            Axis::Horizontal if this.rtl() => own.x + own.width - position.x,
            Axis::Horizontal => position.x - own.x,
            Axis::Vertical => position.y - own.y,
        };
        cx.set_state(id, Taken(taken));
        Some(true)
    }

    fn focus_stop(&self) -> bool {
        true
    }

    fn flags(&self) -> WidgetFlags {
        WidgetFlags::HANDLE
    }

    fn background(
        &self,
        theme: &Theme,
        _enabled: bool,
        hovered: bool,
        pressed: bool,
    ) -> Option<Color> {
        Some(crate::widgets::splitter_fill(theme, hovered, pressed))
    }

    fn drag(&self, cx: &mut InputCx<'_>, position: Point) -> Option<bool> {
        let this = cx.this();
        let split = this.parent()?.bounds();
        let own = this.bounds();
        // Where on the divider the press was stays under the pointer.
        let taken = this
            .state::<Taken>()
            .map_or(own.width.min(own.height) / 2.0, |taken| taken.0);
        let (offset, extent) = match self.axis {
            // The first pane of a right-to-left split is on the right.
            Axis::Horizontal if this.rtl() => (split.x + split.width - position.x, split.width),
            Axis::Horizontal => (position.x - split.x, split.width),
            Axis::Vertical => (position.y - split.y, split.height),
        };
        self.move_to(cx, (offset - taken) / extent.max(1.0));
        Some(true)
    }

    fn key(&self, cx: &mut InputCx<'_>, key: Key) -> Option<bool> {
        let this = cx.this();
        let split = this.parent()?.bounds();
        let extent = match self.axis {
            Axis::Horizontal => split.width,
            Axis::Vertical => split.height,
        }
        .max(1.0);
        let step = 10.0 / extent;
        // Arrows move the divider the way they point.
        let step = if self.axis == Axis::Horizontal && this.rtl() {
            -step
        } else {
            step
        };
        let next = match (self.axis, key) {
            (Axis::Horizontal, Key::ArrowLeft) | (Axis::Vertical, Key::ArrowUp) => {
                self.fraction - step
            }
            (Axis::Horizontal, Key::ArrowRight) | (Axis::Vertical, Key::ArrowDown) => {
                self.fraction + step
            }
            (_, Key::Home) => 0.0,
            (_, Key::End) => 1.0,
            _ => return None,
        };
        Some(self.move_to(cx, next))
    }
}
