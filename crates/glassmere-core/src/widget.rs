use crate::{EventArea, Semantics, UiEvent};
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use glassmere_scene::{Point, Primitive, Rect, Size};

/// A leaf with explicit intrinsic size, local paint commands and semantics.
/// Focusable semantics put it in the tab order and give it the keyboard,
/// whatever its role; the roles a user presses (`Button`, `Checkbox`,
/// `Radio`, `Tab`, `MenuButton`, `MenuItem` and `Option`) also opt into the
/// pointer and accessibility activation path of built-in buttons, and
/// `Semantics::checked`, `selected` and `expanded` are what a screen reader
/// is told of its state. `input` is what it
/// hears of the events that reach it, which `Ui::widget` hands to its
/// `on_event` in the widget's own coordinates.
/// Commands are clipped to the leaf; nested clip commands must be balanced.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CustomWidget {
    /// The widget's intrinsic size, in logical pixels. Both sides must be
    /// finite and not negative.
    pub size: Size,
    /// What the widget is to assistive technology and the keyboard: its role,
    /// name and whether it can take the focus.
    pub semantics: Semantics,
    /// What the widget paints, in its own coordinates and clipped to its
    /// bounds. Every `PushClip` needs a matching `PopClip`, and every
    /// `PushLayer` a matching `PopLayer`.
    pub primitives: Vec<Primitive>,
    /// Which events it hears when they reach it: pointer, keyboard and scroll.
    /// By default none. `UiEvent::Activate` is heard whatever this says, when
    /// the widget has no `on_click`.
    pub input: EventArea,
}

/// What a widget of the application's own is told before it paints: the room
/// it was given, how it is being touched, and what has reached it since it
/// last painted. Everything here is of the last frame, because that is what
/// there is to know when this one is being declared.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct WidgetInput {
    /// What the node was laid out at, and zero on the frame it appears.
    pub size: Size,
    /// Whether the pointer is over the widget. Only a widget that takes the
    /// pointer can be: one with focusable semantics, with a role that is
    /// pressed, or whose style has `blocks_pointer`.
    pub hovered: bool,
    /// Whether the widget is being pressed, by the pointer, a touch or Enter
    /// or Space. Like `hovered`, only a widget that takes the pointer can be.
    pub pressed: bool,
    /// Whether the widget has the keyboard focus.
    pub focused: bool,
    /// False inside a disabled scope, so the widget can paint itself so.
    pub enabled: bool,
}

/// A custom widget declared with `Ui::widget`: how it is built, and the
/// messages it sends. With neither [`WidgetBuilder::on_click`] nor
/// [`WidgetBuilder::on_event`] it sends nothing.
pub struct WidgetBuilder<F, M = ()> {
    pub(crate) build: F,
    pub(crate) on_event: Option<Box<dyn Fn(crate::UiEvent) -> Option<M>>>,
    pub(crate) on_click: Option<M>,
}

impl<F, M> core::fmt::Debug for WidgetBuilder<F, M> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("WidgetBuilder").finish_non_exhaustive()
    }
}

impl<F, M> WidgetBuilder<F, M> {
    /// `build` is called with what the widget was laid out at and how it is
    /// being touched.
    pub fn new(build: F) -> Self
    where
        F: FnOnce(&WidgetInput) -> CustomWidget,
    {
        Self {
            build,
            on_event: None,
            on_click: None,
        }
    }

    /// The message sent when the widget is clicked, or activated with Enter
    /// or Space or an assistive technology's Activate. A click is a press
    /// that began on the widget and is released on it: drag away and let go
    /// and nothing is sent. The widget needs a role that is pressed:
    /// `Button`, `Checkbox`, `Radio`, `Tab`, `MenuButton`, `MenuItem` or
    /// `Option`; and `Semantics::focusable` to be reached by the keyboard. The
    /// click is not repeated to `on_event` as `Activate`; the pointer events
    /// still are.
    pub fn on_click(mut self, message: M) -> Self {
        self.on_click = Some(message);
        self
    }

    /// The message an event that reaches the widget sends, or none for an
    /// event it does not take. What reaches it is what `CustomWidget::input`
    /// watches, and `UiEvent::Activate`. Pointer positions are in the
    /// widget's own coordinates, from its top left corner. A disabled widget
    /// hears nothing.
    pub fn on_event(mut self, on_event: impl Fn(crate::UiEvent) -> Option<M> + 'static) -> Self {
        self.on_event = Some(Box::new(on_event));
        self
    }
}

impl WidgetInput {
    /// Moves an event into the widget's own coordinates.
    pub(crate) fn local(event: UiEvent, bounds: Rect) -> UiEvent {
        let shift = |at: Point| Point {
            x: at.x - bounds.x,
            y: at.y - bounds.y,
        };
        match event {
            UiEvent::PointerDown(at) => UiEvent::PointerDown(shift(at)),
            UiEvent::PointerUp(at) => UiEvent::PointerUp(shift(at)),
            UiEvent::PointerMoved(at) => UiEvent::PointerMoved(shift(at)),
            other => other,
        }
    }
}

impl CustomWidget {
    /// Why the widget cannot be drawn, if it cannot.
    pub(crate) fn validate(&self) -> Result<(), String> {
        if !(self.size.width.is_finite()
            && self.size.height.is_finite()
            && self.size.width >= 0.0
            && self.size.height >= 0.0)
        {
            return Err("custom widget intrinsic size must be finite and nonnegative".to_owned());
        }
        let mut depth = 0usize;
        let mut layers = 0usize;
        for primitive in &self.primitives {
            match primitive {
                Primitive::PushClip(_) => depth += 1,
                Primitive::PopClip => {
                    depth = depth
                        .checked_sub(1)
                        .ok_or("custom widget pops a clip it never pushed")?;
                }
                Primitive::PushLayer { .. } => layers += 1,
                Primitive::PopLayer => {
                    layers = layers
                        .checked_sub(1)
                        .ok_or("custom widget pops a layer it never pushed")?;
                }
                _ => {}
            }
        }
        if depth != 0 {
            return Err("custom widget clips must be balanced".to_owned());
        }
        if layers != 0 {
            return Err("custom widget layers must be balanced".to_owned());
        }
        Ok(())
    }
}

/// A rectangle of the window that the application fills with its own GPU
/// drawing, declared with [`Ui::gpu_view`](crate::Ui::gpu_view).
///
/// The view is a leaf that lays out like any other (its `Style` gives it a
/// size, or `Style::flex(1.0)` lets it take the room that is left) and paints
/// a [`Primitive::Custom`] over the whole of it once it has a size, a hole that
/// the GPU renderer fills by calling what was registered for `id` with
/// `Renderer::set_custom_draw`. That callback is handed the device, the queue,
/// the render pass, scissored to the part of the view that shows, the view's
/// rectangle in the window's logical pixels (so not from `0, 0`: the origin
/// is where the view sits), the scale, the size of the target and its format.
/// The CPU renderer leaves the hole as it is, so there the view shows its
/// [`backdrop`](Self::backdrop) and [`underlay`](Self::underlay), if it has
/// them.
///
/// Pointer, wheel and (opt in) keyboard events that reach the view are
/// handed to [`on_event`](Self::on_event), with pointer positions in the
/// view's own coordinates, from its top left corner. A press on the view does
/// not hold the pointer: moves and the release outside the view are not
/// heard.
pub struct GpuView<M = ()> {
    pub(crate) id: u64,
    pub(crate) label: String,
    pub(crate) size: Size,
    pub(crate) backdrop: Option<glassmere_scene::Color>,
    pub(crate) underlay: Option<Box<dyn Fn(Size) -> Vec<Primitive>>>,
    pub(crate) keyboard: bool,
    pub(crate) on_event: Option<Box<dyn Fn(UiEvent) -> Option<M>>>,
}

impl<M> core::fmt::Debug for GpuView<M> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("GpuView")
            .field("id", &self.id)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl<M> GpuView<M> {
    /// A view the GPU renderer draws by calling what was registered for
    /// `id`. Ids are the application's to choose; each view in a window
    /// wants its own, and the same id used twice draws the same callback
    /// twice.
    pub fn new(id: u64) -> Self {
        Self {
            id,
            label: String::new(),
            size: Size::new(320.0, 240.0),
            backdrop: None,
            underlay: None,
            keyboard: false,
            on_event: None,
        }
    }

    /// What assistive technology calls the view, which it knows as an image
    /// (`Role::Image`). Empty unless set.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// The size, in logical pixels, that the view asks for when its style
    /// gives none: 320 by 240 unless set.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// A colour painted under the hole. The GPU renderer paints over it, so
    /// it shows only where the application's drawing leaves a pixel
    /// untouched, and on the CPU renderer, which draws no hole, it shows with
    /// the underlay.
    pub fn backdrop(mut self, color: glassmere_scene::Color) -> Self {
        self.backdrop = Some(color);
        self
    }

    /// Scene commands painted after the backdrop and before the hole, in the
    /// view's own coordinates (its top left corner is `0, 0`), made for the
    /// size the view was laid out at. They show where there is no GPU, such
    /// as a note that says so. A change in them is a change in the scene where
    /// the view is, which damages it: a scene that did not change has no
    /// damage regions, and a renderer that is given damage calls a custom
    /// draw only for the regions it overlaps. It is called each time the view
    /// is declared, once it has a size.
    pub fn underlay(mut self, underlay: impl Fn(Size) -> Vec<Primitive> + 'static) -> Self {
        self.underlay = Some(Box::new(underlay));
        self
    }

    /// Whether the view takes keyboard focus, which puts it in the tab order,
    /// and, with an [`on_event`](Self::on_event), hears keys and inserted
    /// text while it has the focus. Off by default.
    pub fn keyboard(mut self, keyboard: bool) -> Self {
        self.keyboard = keyboard;
        self
    }

    /// The message an event that reaches the view sends, or none for an
    /// event it does not take. Pointer positions are in the view's own
    /// coordinates. Without it the view hears nothing. With it the view hears
    /// the wheel, but does not keep it from a scroll area the view is in,
    /// which scrolls as well.
    pub fn on_event(mut self, on_event: impl Fn(UiEvent) -> Option<M> + 'static) -> Self {
        self.on_event = Some(Box::new(on_event));
        self
    }
}

impl<M> GpuView<M> {
    /// What the view paints at the size it was laid out at, which is zero
    /// the frame it appears, and until then there is nothing to draw into.
    pub(crate) fn paint(&self, laid_out: Size, listens: bool) -> CustomWidget {
        let whole = Rect {
            x: 0.0,
            y: 0.0,
            width: laid_out.width,
            height: laid_out.height,
        };
        let mut primitives = Vec::new();
        if laid_out.width > 0.0 && laid_out.height > 0.0 {
            if let Some(color) = self.backdrop {
                primitives.push(Primitive::Quad {
                    rect: whole,
                    color,
                    radius: 0.0,
                });
            }
            if let Some(underlay) = &self.underlay {
                primitives.extend(underlay(laid_out));
            }
            primitives.push(Primitive::Custom {
                rect: whole,
                id: self.id,
            });
        }
        CustomWidget {
            size: self.size,
            semantics: Semantics {
                role: crate::Role::Image,
                label: self.label.clone(),
                focusable: self.keyboard,
                ..Semantics::default()
            },
            primitives,
            input: EventArea {
                pointer: listens,
                scroll: listens,
                keyboard: listens && self.keyboard,
                consume: listens,
                ..EventArea::default()
            },
        }
    }
}
