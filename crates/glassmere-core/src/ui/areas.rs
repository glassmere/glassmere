//! Widgets the application supplies the behaviour of: custom widgets and
//! GPU views, drag sources and drop targets, gesture areas and event
//! areas, with the builders that carry the messages they send.

use super::*;
use alloc::boxed::Box;
use alloc::string::String;

impl<'a, M: 'static> Ui<'a, M> {
    /// A widget of the application's own, with the input, state, style and
    /// semantics a built-in one has. The `CustomWidget` that `widget`'s
    /// build function returns says how big it is, what it paints, what it is
    /// for and what it listens to. With [`crate::WidgetBuilder::on_event`],
    /// each event that reaches it is handed to that function when it is
    /// resolved, in the widget's own coordinates, and what it returns goes
    /// to `update`.
    ///
    /// The widget keeps its state where the application keeps the rest: in a
    /// struct of its own, passed in. Styling is `ui.theme()` and
    /// `ui.class(..)` like anywhere else, and the `style` here is the node's,
    /// so padding, size and background work as they do on a container.
    ///
    /// # Panics
    ///
    /// In a debug build, if the widget's size is not finite and nonnegative,
    /// its clips or layers are not balanced, or it has `on_click` and a role
    /// that is not pressed. A release build leaves out a widget of the first
    /// two kinds, drops the `on_click` of the third, and reports a
    /// [`DiagnosticKind::Misuse`](crate::DiagnosticKind::Misuse)
    /// diagnostic.
    #[track_caller]
    pub fn widget<F>(&mut self, style: Style, widget: crate::WidgetBuilder<F, M>) -> Response<'a>
    where
        F: FnOnce(&crate::WidgetInput) -> CustomWidget,
    {
        let crate::WidgetBuilder {
            build,
            on_event,
            on_click,
        } = widget;
        let key = self.next_key();
        let mut input = crate::WidgetInput {
            enabled: self.enabled,
            ..crate::WidgetInput::default()
        };
        if let Some(id) = self.context.child(self.parent, &key, Kind::Custom) {
            input.size = self.context.read_size(id).unwrap_or_default();
            input.known = true;
            input.hovered = self.context.hovered() == Some(id);
            input.focused = self.context.focused() == Some(id);
            input.pressed = self.context.pressed(id);
        }
        let widget = build(&input);
        if let Err(message) = widget.validate() {
            self.misuse(message);
            return Response::default();
        }
        let response = self.push(Element {
            style,
            enabled: !widget.semantics.disabled,
            custom: Some(widget),
            ..Element::new(key, Kind::Custom)
        });
        // What reaches a widget that listens is taken when it is resolved,
        // so a widget without `on_event` still has a handler that drops it.
        let listens = self
            .declared()
            .and_then(|element| element.custom.as_ref())
            .is_some_and(|widget| widget.input != crate::EventArea::default());
        let pressed = self
            .declared()
            .and_then(|element| element.custom.as_ref())
            .is_some_and(|widget| widget.semantics.role.is_pressed());
        match (on_click, on_event) {
            (Some(click), event) => {
                if !pressed {
                    self.misuse(
                        "a widget with `on_click` needs a role that is pressed: Button, Checkbox, \
                         Radio, Tab, MenuButton, MenuItem or Option"
                            .into(),
                    );
                }
                self.set_handler(crate::app::Handler::Widget { click, event });
            }
            (None, Some(on_event)) => self.set_handler(crate::app::Handler::Event(on_event)),
            (None, None) if listens => {
                self.set_handler(crate::app::Handler::Event(Box::new(|_| None)));
            }
            (None, None) => {}
        }
        // `build` was handed the hover, focus and press, so a change in them
        // declares again.
        response.observe();
        // The widget was built for no room at all, and no layout has a size
        // yet that could be seen to differ from it.
        if !input.known && self.declared().is_some() {
            self.await_layout();
        }
        response
    }

    /// A rectangle the application fills with its own GPU drawing. See
    /// [`GpuView`](crate::GpuView): `style` sizes it like any other leaf, and
    /// what the GPU renderer draws into it is what was registered for the
    /// view's id with `Renderer::set_custom_draw`. The hole follows the
    /// view's bounds as the layout has them when the scene is built. The
    /// underlay is made for the size of the last layout, which a view that
    /// has just appeared does not have yet, so the first declaration of a
    /// view asks the host for one more frame, as that of any custom widget
    /// does.
    #[track_caller]
    pub fn gpu_view(&mut self, style: Style, view: crate::GpuView<M>) -> Response<'a> {
        let (mut style, mut view) = (style, view);
        let on_event = view.on_event.take();
        let listens = on_event.is_some();
        // The backdrop is the node's own background, which a style of the
        // caller's takes precedence over.
        if style.background.is_none() {
            style.background = view.backdrop;
        }
        let widget =
            crate::WidgetBuilder::new(|input: &crate::WidgetInput| view.paint(input.size, listens));
        match on_event {
            Some(on_event) => self.widget(style, widget.on_event(on_event)),
            None => self.widget(style, widget),
        }
    }

    /// A leaf the application paints, which sends `on_click` when it is
    /// activated: a click, or Enter or Space on it, or an accessibility
    /// Activate. A leaf that only paints is a [`Ui::widget`].
    ///
    /// # Panics
    ///
    /// In a debug build, if the widget's size is not finite and nonnegative
    /// or its clips or layers are not balanced. A release build leaves the
    /// widget out and reports a [`DiagnosticKind::Misuse`](crate::DiagnosticKind::Misuse)
    /// diagnostic.
    #[track_caller]
    pub fn custom(&mut self, style: Style, widget: CustomWidget, on_click: M) -> Response<'a> {
        if let Err(message) = widget.validate() {
            self.misuse(message);
            return Response::default();
        }
        let key = self.next_key();
        let response = self.push(Element {
            style,
            enabled: !widget.semantics.disabled,
            custom: Some(widget),
            ..Element::new(key, Kind::Custom)
        });
        self.set_handler(crate::app::Handler::Message(on_click));
        response
    }
}

/// A drag source as [`Ui::drag_source`] declares it: what it drags, and
/// the message sent when a drag it started ends outside the window.
#[must_use]
pub struct DragSourceBuilder<M = ()> {
    label: String,
    payload: crate::DragPayload,
    on_drag_end: Option<Box<dyn Fn(crate::DragOutcome) -> M>>,
}

impl<M> core::fmt::Debug for DragSourceBuilder<M> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("DragSourceBuilder").finish_non_exhaustive()
    }
}

impl<M> DragSourceBuilder<M> {
    /// A drag source that carries `payload`. The label is its accessible name.
    /// It sends nothing until [`DragSourceBuilder::on_drag_end`] gives it a
    /// message.
    pub fn new(label: impl Into<String>, payload: crate::DragPayload) -> Self {
        Self {
            label: label.into(),
            payload,
            on_drag_end: None,
        }
    }

    /// The message a drag that left the window sends once it has ended:
    /// `Dropped` when another application took it, `Cancelled` otherwise.
    pub fn on_drag_end(mut self, message: impl Fn(crate::DragOutcome) -> M + 'static) -> Self {
        self.on_drag_end = Some(Box::new(message));
        self
    }
}

/// A drop target as [`Ui::drop_target`] declares it.
#[must_use]
pub struct DropTargetBuilder<M = ()> {
    label: String,
    accepts: crate::DropKind,
    on_drop: Option<Box<dyn Fn(crate::DragPayload) -> M>>,
}

impl<M> core::fmt::Debug for DropTargetBuilder<M> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("DropTargetBuilder").finish_non_exhaustive()
    }
}

impl<M> DropTargetBuilder<M> {
    /// A drop target that takes payloads of the `accepts` kind. The label is
    /// its accessible name. It sends nothing until
    /// [`DropTargetBuilder::on_drop`] gives it a message.
    pub fn new(label: impl Into<String>, accepts: crate::DropKind) -> Self {
        Self {
            label: label.into(),
            accepts,
            on_drop: None,
        }
    }

    /// The message a payload of the accepted kind, dropped on the target,
    /// sends.
    pub fn on_drop(mut self, message: impl Fn(crate::DragPayload) -> M + 'static) -> Self {
        self.on_drop = Some(Box::new(message));
        self
    }
}

/// A gesture area as [`Ui::gesture_area`] declares it.
#[must_use]
pub struct GestureBuilder<M = ()> {
    on_gesture: Option<Box<dyn Fn(crate::GestureResponse) -> M>>,
    mouse_pans: bool,
}

impl<M> core::fmt::Debug for GestureBuilder<M> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("GestureBuilder").finish_non_exhaustive()
    }
}

impl<M> Default for GestureBuilder<M> {
    fn default() -> Self {
        Self {
            on_gesture: None,
            mouse_pans: false,
        }
    }
}

impl<M> GestureBuilder<M> {
    /// A gesture area with no message: it sends nothing until
    /// [`GestureBuilder::on_gesture`] gives it one.
    pub fn new() -> Self {
        Self::default()
    }

    /// The message sent for what the fingers, the pointer or the trackpad did
    /// since the last one. Several changes in one batch arrive as one message.
    pub fn on_gesture(mut self, message: impl Fn(crate::GestureResponse) -> M + 'static) -> Self {
        self.on_gesture = Some(Box::new(message));
        self
    }

    /// Whether the mouse pans the area as one finger does. By default it
    /// does not, and only Ctrl with the wheel (or a pinch on a trackpad) acts
    /// on the area. With `true`, dragging with the primary button pans, with
    /// no slop, and the wheel pans instead of scrolling what lies around the
    /// area: up and down, and sideways with Shift, the content following the
    /// wheel as a page does. A press on a control inside the area is pressed
    /// as anywhere else, and the mouse reports no tap or swipe.
    pub fn mouse_pans(mut self, pans: bool) -> Self {
        self.mouse_pans = pans;
        self
    }
}

/// An event area as [`Ui::event_area`] declares it: what it watches, and
/// the message its events send.
#[must_use]
pub struct AreaBuilder<M = ()> {
    area: crate::EventArea,
    on_event: Option<Box<dyn Fn(crate::UiEvent) -> Option<M>>>,
    on_hover: Option<Box<dyn Fn(bool) -> M>>,
}

impl<M> core::fmt::Debug for AreaBuilder<M> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("AreaBuilder").finish_non_exhaustive()
    }
}

impl<M> AreaBuilder<M> {
    /// An event area that watches what `area` says it does. It sends nothing
    /// until [`AreaBuilder::on_event`] gives it a message.
    pub fn new(area: crate::EventArea) -> Self {
        Self {
            area,
            on_event: None,
            on_hover: None,
        }
    }

    /// The message an event that reached the area sends, or none for one it
    /// does not take. Pointer positions are in the area's own coordinates.
    pub fn on_event(mut self, on_event: impl Fn(crate::UiEvent) -> Option<M> + 'static) -> Self {
        self.on_event = Some(Box::new(on_event));
        self
    }

    /// The message sent with `true` when the pointer enters the area and with
    /// `false` when it leaves, counting everything inside: nothing is sent for
    /// a move from one child to another. The pointer leaves too when it leaves
    /// the window and when content scrolls or is laid out from under it. An
    /// area that is removed sends nothing, and a finger does not hover.
    ///
    /// It needs no [`AreaBuilder::on_event`] and no events in the area's
    /// [`EventArea`](crate::EventArea). Without an `on_event` the area takes
    /// nothing from what is inside, whatever its `EventArea` says.
    ///
    /// ```
    /// use glassmere_core::{AreaBuilder, EventArea, Style};
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # #[derive(Clone)]
    /// # enum Msg { Over(bool) }
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| ui.map(|_: Msg| (), |ui| {
    /// let area = AreaBuilder::new(EventArea::default()).on_hover(Msg::Over);
    /// ui.event_area(Style::default(), area, |ui| ui.label("Point here"));
    /// # }));
    /// ```
    pub fn on_hover(mut self, on_hover: impl Fn(bool) -> M + 'static) -> Self {
        self.on_hover = Some(Box::new(on_hover));
        self
    }
}

impl<M: 'static> Ui<'_, M> {
    /// Content that drags `source`'s payload. Drags inside the window are
    /// delivered to a `drop_target`. A host that can hands a drag that leaves
    /// the window to the operating system (files only); how that ended
    /// is sent through [`DragSourceBuilder::on_drag_end`]. While it is picked
    /// up, by the pointer or by Space, it is drawn at 60% opacity.
    #[track_caller]
    pub fn drag_source(
        &mut self,
        style: Style,
        source: DragSourceBuilder<M>,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) {
        let DragSourceBuilder {
            label,
            payload,
            on_drag_end,
        } = source;
        let key = self.next_key();
        self.group(key, Kind::DragSource, style, content);
        self.set_control(Control::DragSource { label, payload });
        if let Some(on_drag_end) = on_drag_end {
            self.set_handler(crate::app::Handler::Map(Box::new(
                move |update| match update {
                    ControlUpdate::DragEnded(outcome) => Some(on_drag_end(outcome)),
                    _ => None,
                },
            )));
        }
    }

    /// A surface that fingers move, scale and turn: a canvas, a map, a photo.
    /// What happened is sent through [`GestureBuilder::on_gesture`]; the app
    /// applies it to its own view state. Controls inside are pressed as
    /// anywhere else. A pinch on a trackpad and Ctrl with the wheel arrive as
    /// `scale`; the mouse pans too when [`GestureBuilder::mouse_pans`] says so.
    #[track_caller]
    pub fn gesture_area(
        &mut self,
        style: Style,
        gesture: GestureBuilder<M>,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) {
        let key = self.next_key();
        self.group(key, Kind::GestureArea, style, content);
        if gesture.mouse_pans {
            self.set_control(Control::GestureArea { mouse_pans: true });
        }
        if let Some(on_gesture) = gesture.on_gesture {
            self.set_handler(crate::app::Handler::Map(Box::new(
                move |update| match update {
                    ControlUpdate::Gesture(gesture) => Some(on_gesture(gesture)),
                    _ => None,
                },
            )));
        }
    }

    /// Content that takes drops of `target`'s kind; a drop sends what
    /// [`DropTargetBuilder::on_drop`] makes of the payload. While a drag that it
    /// takes is over it, or it has the keyboard during such a drag, it is
    /// outlined in the accent colour along its own corner radius, and the focus
    /// ring is drawn inside the outline.
    #[track_caller]
    pub fn drop_target(
        &mut self,
        style: Style,
        target: DropTargetBuilder<M>,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) {
        let DropTargetBuilder {
            label,
            accepts,
            on_drop,
        } = target;
        let key = self.next_key();
        self.group(key, Kind::DropTarget, style, content);
        self.set_control(Control::DropTarget { label, accepts });
        if let Some(on_drop) = on_drop {
            self.set_handler(crate::app::Handler::Map(Box::new(
                move |update| match update {
                    ControlUpdate::Drop(payload) => Some(on_drop(payload)),
                    _ => None,
                },
            )));
        }
    }

    /// A column that watches the events of the widgets inside it, and may
    /// stop them; each one that reaches it sends what
    /// [`AreaBuilder::on_event`] makes of it, when it is resolved.
    ///
    /// A capturing area sees an event before the widgets inside, so consuming
    /// it keeps it from them; an ordinary one sees what they did not take, on
    /// the way up. Areas nest: outermost first going down, innermost first
    /// coming up, and a consumed event stops there.
    #[track_caller]
    pub fn event_area(
        &mut self,
        style: Style,
        area: AreaBuilder<M>,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) {
        let key = self.next_key();
        self.group(key, Kind::EventArea, style, content);
        // Without `on_event`, an area that only watches the hover takes no
        // events: each pointer move would otherwise run the view.
        let watched = match (&area.on_event, &area.on_hover) {
            (None, Some(_)) => crate::EventArea::default(),
            _ => area.area,
        };
        // Always a handler, so that what reaches the area is taken at resolve
        // time even when nothing is sent.
        let on_event = area.on_event.unwrap_or_else(|| Box::new(|_| None));
        if let Some(hover) = area.on_hover {
            self.set_control(Control::HoverArea(watched));
            self.set_handler(crate::app::Handler::Area {
                event: on_event,
                hover,
            });
        } else {
            self.set_control(Control::EventArea(watched));
            self.set_handler(crate::app::Handler::Event(on_event));
        }
    }
}
