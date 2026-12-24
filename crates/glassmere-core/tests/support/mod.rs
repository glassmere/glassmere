//! Drives a state through the message model the way a host does, for the
//! kernel's own tests: widgets send [`Action`]s on the state, and each
//! [`Driven::frame`] applies what arrived, then declares at most once.
//!
//! A test records what it observes in the state instead of reading it inside
//! the view, and asserts on [`Driven::state`] after the frame.
//!
//! An action that must also ask the framework for something (the clipboard,
//! a theme, a window) is made with [`act_fx`], or sent with
//! [`Driven::effects`]. The windows the app opens are kept like a host keeps
//! them, each with a context of its own: see [`Driven::window`].
#![allow(dead_code, reason = "each test binary uses some of these helpers")]

use glassmere_core::app::Action;
use glassmere_core::{
    App, AppDriver, Context, DiagnosticKind, Effects, FrameStats, MonospaceMeasurer, Pacing, Ui,
    WindowId, WindowRequest,
};
use glassmere_core::{Event, Key, Modifiers, PointerButton, Role, TextEdit, UiEvent};
use glassmere_scene::{
    Point, Primitive, Rect, Size, TextGeometry, TextMeasurer, TextSpan, TextStyle,
};
use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// What a test's view is: a function of the state that declares widgets
/// sending actions on it.
pub type View<S> = Box<dyn Fn(&S, &mut Ui<'_, Action<S>>)>;

/// What a test's view of a second window is.
pub type WindowView<S> = Box<dyn Fn(&S, WindowId, &mut Ui<'_, Action<S>>)>;

/// What a test does when the user closes a second window.
pub type OnClosed<S> = Box<dyn Fn(&mut S, WindowId, &mut Effects<'_, Action<S>>)>;

/// A change to the state that may also ask the framework for something.
type WithEffects<S> = Box<dyn FnOnce(&mut S, &mut Effects<'_, Action<S>>)>;

thread_local! {
    /// What actions made by [`act_fx`] asked for while they ran, erased
    /// because the state type is the caller's. Taken by the same `update`.
    static EFFECTS: RefCell<Vec<Box<dyn Any>>> = const { RefCell::new(Vec::new()) };
}

struct Closures<S: 'static> {
    state: S,
    view: View<S>,
    window_view: Option<WindowView<S>>,
    on_closed: Option<OnClosed<S>>,
}

impl<S: 'static> App for Closures<S> {
    type Message = Action<S>;

    fn update(&mut self, action: Action<S>, effects: &mut Effects<'_, Action<S>>) {
        action(&mut self.state);
        let queued = EFFECTS.with(|queue| std::mem::take(&mut *queue.borrow_mut()));
        for f in queued {
            if let Ok(f) = f.downcast::<WithEffects<S>>() {
                f(&mut self.state, effects);
            }
        }
    }

    fn view(&self, ui: &mut Ui<'_, Action<S>>) {
        (self.view)(&self.state, ui);
    }

    fn view_window(&self, window: WindowId, ui: &mut Ui<'_, Action<S>>) {
        match &self.window_view {
            Some(view) => view(&self.state, window, ui),
            None => self.view(ui),
        }
    }

    fn window_closed(&mut self, window: WindowId, effects: &mut Effects<'_, Action<S>>) {
        if let Some(on_closed) = &self.on_closed {
            on_closed(&mut self.state, window, effects);
        }
    }
}

/// A window the app opened with `Effects::open_window`, which the driver
/// keeps the way a host does: its own context, size and pacing.
pub struct Opened {
    pub request: WindowRequest,
    pub context: Context,
    pub size: Size,
    pacing: Pacing,
}

/// The monospace measurer, counting the styled measurements it is asked for.
#[derive(Default)]
struct Counting {
    styled: usize,
}

impl TextMeasurer for Counting {
    fn measure_styled(&mut self, text: &str, style: &TextStyle, width: Option<f32>) -> Size {
        self.styled += 1;
        MonospaceMeasurer.measure_styled(text, style, width)
    }

    fn geometry(&mut self, text: &str, style: &TextStyle, width: Option<f32>) -> TextGeometry {
        MonospaceMeasurer.geometry(text, style, width)
    }

    fn geometry_rich(
        &mut self,
        spans: &[TextSpan],
        style: &TextStyle,
        width: Option<f32>,
    ) -> TextGeometry {
        MonospaceMeasurer.geometry_rich(spans, style, width)
    }
}

pub struct Driven<S: 'static> {
    app: Closures<S>,
    driver: AppDriver<Action<S>>,
    pub context: Context,
    pub size: Size,
    measurer: Counting,
    main: Pacing,
    /// The windows `Effects::open_window` opened, until they are closed.
    windows: HashMap<WindowId, Opened>,
}

impl<S: 'static> Driven<S> {
    /// Declares the first frame.
    pub fn new(size: Size, state: S, view: impl Fn(&S, &mut Ui<'_, Action<S>>) + 'static) -> Self {
        Self::in_context(Context::new(), size, state, view)
    }

    /// Declares the first frame into `context`, which a test may have set up.
    pub fn in_context(
        context: Context,
        size: Size,
        state: S,
        view: impl Fn(&S, &mut Ui<'_, Action<S>>) + 'static,
    ) -> Self {
        let mut driven = Self {
            app: Closures {
                state,
                view: Box::new(view),
                window_view: None,
                on_closed: None,
            },
            driver: AppDriver::new(|| true),
            context,
            size,
            measurer: Counting::default(),
            main: Pacing::default(),
            windows: HashMap::new(),
        };
        driven.frame();
        driven
    }

    /// One batch of every window: the events queued on each context since the
    /// last frame become actions, they are applied in order, and each view
    /// declares if it is due. Returns the main window's stats.
    pub fn frame(&mut self) -> FrameStats {
        let (main_messages, mut dirty) = self.driver.batch(&mut self.app, &mut self.context);
        let mut counts = Vec::new();
        for (id, window) in &mut self.windows {
            let (messages, changed) = self
                .driver
                .batch_in(*id, &mut self.app, &mut window.context);
            counts.push((*id, messages));
            dirty |= changed;
        }
        self.carry_out_windows();
        if dirty {
            self.invalidate_all();
        }
        let stats = self.driver.declare(
            &self.app,
            &mut self.context,
            self.size,
            &mut self.measurer,
            None,
            &mut self.main,
            main_messages,
        );
        for (id, messages) in counts {
            if let Some(window) = self.windows.get_mut(&id) {
                self.driver.declare(
                    &self.app,
                    &mut window.context,
                    window.size,
                    &mut MonospaceMeasurer,
                    Some(id),
                    &mut window.pacing,
                    messages,
                );
            }
        }
        stats
    }

    /// How many styled measurements the main window's frames have asked the
    /// measurer for.
    pub fn styled_measurements(&self) -> usize {
        self.measurer.styled
    }

    /// Closes the windows the last batches asked to close and opens the ones
    /// they asked for, each declaring its first frame as a host's does when
    /// the OS shows it.
    fn carry_out_windows(&mut self) {
        let (opened, closed) = self.driver.take_windows();
        for id in closed {
            self.windows.remove(&id);
        }
        for (id, request) in opened {
            let size = request.size.unwrap_or(Size::new(400.0, 300.0));
            let mut window = Opened {
                request,
                context: Context::new(),
                size,
                pacing: Pacing::default(),
            };
            self.driver.declare(
                &self.app,
                &mut window.context,
                size,
                &mut MonospaceMeasurer,
                Some(id),
                &mut window.pacing,
                0,
            );
            self.windows.insert(id, window);
        }
    }

    fn invalidate_all(&mut self) {
        self.main.invalidate();
        for window in self.windows.values_mut() {
            window.pacing.invalidate();
        }
    }

    /// Replaces the view; the next frame declares it.
    pub fn set_view(&mut self, view: impl Fn(&S, &mut Ui<'_, Action<S>>) + 'static) {
        self.app.view = Box::new(view);
        self.invalidate_all();
    }

    /// The view of the windows `Effects::open_window` opens; without one they
    /// declare the main view.
    pub fn set_window_view(
        &mut self,
        view: impl Fn(&S, WindowId, &mut Ui<'_, Action<S>>) + 'static,
    ) {
        self.app.window_view = Some(Box::new(view));
        self.invalidate_all();
    }

    /// What `App::window_closed` does, in terms of the state.
    pub fn on_window_closed(
        &mut self,
        f: impl Fn(&mut S, WindowId, &mut Effects<'_, Action<S>>) + 'static,
    ) {
        self.app.on_closed = Some(Box::new(f));
    }

    /// Sends an action as if a widget had, applied by the next frame.
    pub fn send(&mut self, action: impl Fn(&mut S) + 'static) {
        self.driver.send(Rc::new(action));
    }

    /// Sends a change that also asks the framework for something, applied by
    /// the next frame: what an `update` does with its `Effects`.
    pub fn effects(&mut self, f: impl Fn(&mut S, &mut Effects<'_, Action<S>>) + 'static) {
        self.driver.send(act_fx(f));
    }

    pub fn state(&self) -> &S {
        &self.app.state
    }

    /// The state, to change from outside; the next frame declares.
    pub fn state_mut(&mut self) -> &mut S {
        self.invalidate_all();
        &mut self.app.state
    }

    /// The windows `Effects::open_window` opened and nobody closed.
    pub fn window_ids(&self) -> Vec<WindowId> {
        let mut ids: Vec<_> = self.windows.keys().copied().collect();
        ids.sort_by_key(|id| id.0);
        ids
    }

    /// One of those windows, to drive its context.
    pub fn window(&mut self, id: WindowId) -> &mut Opened {
        self.windows.get_mut(&id).expect("the window is open")
    }

    /// The user (or the OS) closes a window: the app is told, and answers.
    pub fn close_window_from_outside(&mut self, id: WindowId) {
        assert!(self.windows.remove(&id).is_some(), "the window is open");
        self.driver.window_closed(&mut self.app, id);
        self.carry_out_windows();
        self.invalidate_all();
    }
}

/// An action that sets one field: `on(|s: &mut State, v| s.name = v)` for a
/// widget's `impl Fn(T) -> Action<S>` parameter.
pub fn on<S: 'static, T: Clone + 'static>(
    set: impl Fn(&mut S, T) + Clone + 'static,
) -> impl Fn(T) -> Action<S> + 'static {
    move |value: T| {
        let set = set.clone();
        Rc::new(move |state: &mut S| set(state, value.clone())) as Action<S>
    }
}

/// An action that does one thing, for `on_click`.
pub fn act<S: 'static>(f: impl Fn(&mut S) + 'static) -> Action<S> {
    Rc::new(f)
}

/// An action that also asks the framework for something, for `on_click`:
/// the clipboard, a theme, a window, the rest of [`Effects`].
pub fn act_fx<S: 'static>(f: impl Fn(&mut S, &mut Effects<'_, Action<S>>) + 'static) -> Action<S> {
    let f = Rc::new(f);
    Rc::new(move |_| {
        let f = f.clone();
        let queued: WithEffects<S> = Box::new(move |state, effects| f(state, effects));
        EFFECTS.with(|queue| queue.borrow_mut().push(Box::new(queued)));
    })
}

/// An application, its driver and the context, run together as a window would.
pub struct Host<A: App> {
    pub context: Context,
    pub driver: AppDriver<A::Message>,
    pub app: A,
    pub size: Size,
}

impl<A: App> Host<A> {
    pub fn new(app: A, size: Size) -> Self {
        Self {
            context: Context::new(),
            driver: AppDriver::new(|| true),
            app,
            size,
        }
    }

    pub fn send(&mut self, message: A::Message) {
        self.driver.send(message);
    }

    pub fn frame(&mut self) {
        self.driver.frame(
            &mut self.app,
            &mut self.context,
            self.size,
            &mut MonospaceMeasurer,
        );
    }
}

/// Moves the pointer to `point` and presses and releases.
pub fn click(context: &mut Context, point: Point) {
    context.event(Event::pointer_moved(point));
    context.event(Event::pointer_down());
    context.event(Event::pointer_up());
}

/// Bounds of the first node with this role and label.
pub fn labelled(context: &Context, role: Role, label: &str) -> Rect {
    let mut stack = vec![context.root()];
    while let Some(id) = stack.pop() {
        let node = context.node(id).unwrap();
        if node.semantics.role == role && node.semantics.label == label {
            return node.bounds;
        }
        stack.extend(node.children.iter().rev());
    }
    panic!("no {role:?} labelled {label}");
}

/// Whether the scene draws exactly this text.
pub fn shows(context: &Context, needle: &str) -> bool {
    context.scene().primitives.iter().any(|primitive| {
        matches!(primitive, Primitive::StyledText { text, .. } | Primitive::Text { text, .. } if text == needle)
    })
}

/// Whether the context reported a misuse that mentions `text`: what a release
/// build does where a debug build panics.
pub fn misuse_reported(context: &Context, text: &str) -> bool {
    context
        .diagnostics()
        .iter()
        .any(|entry| entry.kind == DiagnosticKind::Misuse && entry.message.contains(text))
}

/// The bounds of the node at `path`.
pub fn bounds(context: &Context, path: &[&str]) -> Rect {
    context.node(context.find(path).unwrap()).unwrap().bounds
}

/// A press and release of `key`, with no modifier held.
pub fn key(context: &mut Context, key: Key) {
    context.event(Event::KeyDown {
        key,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    context.event(Event::KeyUp(key));
}

/// Types `keys` as a host passes them on, the named ones by their symbol
/// (`✎` is F2). A space is text where the keyboard is with an editor, and a
/// key elsewhere.
pub fn types(context: &mut Context, keys: &str) {
    for typed in keys.chars() {
        let named = match typed {
            '⏎' => Key::Enter,
            '⇥' => Key::Tab,
            '⎋' => Key::Escape,
            '↑' => Key::ArrowUp,
            '↓' => Key::ArrowDown,
            '←' => Key::ArrowLeft,
            '→' => Key::ArrowRight,
            '⌫' => Key::Backspace,
            '✎' => Key::F2,
            ' ' if !context.accepts_text() => Key::Space,
            typed => {
                context.event(Event::Text(TextEdit::Insert(typed.into())));
                if typed == ' ' {
                    context.event(Event::KeyUp(Key::Space));
                }
                continue;
            }
        };
        key(context, named);
    }
}

/// Without `std` the flag that says a view is declaring is one for the whole
/// program, so tests that declare or write state take turns: hold this while
/// one does.
pub fn turn() -> std::sync::MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TURN.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The middle of the node at `path`.
pub fn center(context: &Context, path: &[&str]) -> Point {
    let bounds = context.node(context.find(path).unwrap()).unwrap().bounds;
    Point {
        x: bounds.x + bounds.width / 2.0,
        y: bounds.y + bounds.height / 2.0,
    }
}

/// What an area hears of a press of the primary button with no modifier held.
pub fn heard_down(position: Point) -> UiEvent {
    UiEvent::PointerDown {
        position,
        button: PointerButton::Primary,
        modifiers: Modifiers::default(),
    }
}

/// What an area hears of the release of the primary button.
pub fn heard_up(position: Point) -> UiEvent {
    UiEvent::PointerUp {
        position,
        button: PointerButton::Primary,
        modifiers: Modifiers::default(),
    }
}

/// What an area hears of the pointer moving, with no modifier held.
pub fn heard_moved(position: Point) -> UiEvent {
    UiEvent::PointerMoved {
        position,
        modifiers: Modifiers::default(),
    }
}
