//! Messages, an update, and one view per frame.
//!
//! An [`App`] holds the state, `update` changes it in answer to a message,
//! and `view` declares what it looks like. Widgets send messages instead of
//! reporting what happened through their `Response`, so the view reads state
//! that is already up to date and runs at most once per batch of input.

use crate::collections::HashMap;
use crate::controls::ControlUpdate;
#[cfg(feature = "std")]
use crate::{Cancel, FileRequest, MessageSender, TaskSender, Tasks};
use crate::{
    Clip, Context, FrameStats, LocaleFormat, Messages, Notification, NumberOptions, Shortcut,
    TextMeasurer, Theme, Toast, ToastAction, ToastId, Ui, UiEvent, WindowCommand, WindowId,
    WindowRequest,
};
#[cfg(feature = "std")]
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::String;
#[cfg(feature = "std")]
use alloc::sync::Arc;
use alloc::vec::Vec;
#[cfg(feature = "std")]
use core::any::{Any, TypeId};
use glassmere_scene::Size;
#[cfg(feature = "std")]
use std::path::PathBuf;

/// An application: its state, how a message changes it, and what it looks
/// like. `view` reads `&self` and declares; only `update` changes the state.
pub trait App: 'static {
    /// What the application's widgets send and its `update` receives. It is
    /// `Clone` because a widget is declared together with the message it sends,
    /// every frame.
    type Message: Clone + 'static;
    /// Once, before the first view: open channels, spawn startup work.
    fn init(&mut self, _effects: &mut Effects<'_, Self::Message>) {}
    /// Changes the state in answer to one message, and asks the framework for
    /// anything that is not a change to the state (a clipboard copy, a toast, a job
    /// on another thread, another window) through `effects`. Runs once for each
    /// message of a batch, before the view runs.
    fn update(&mut self, message: Self::Message, effects: &mut Effects<'_, Self::Message>);
    /// Declares what the window looks like now, by calling `ui`. It takes
    /// `&self`, and it runs at most once for a batch of input in a window, after
    /// every `update` of the batch.
    fn view(&self, ui: &mut Ui<'_, Self::Message>);
    /// What `glassmere-dev` keeps across a rebuild.
    fn save_state(&self) -> Option<String> {
        None
    }
    /// Lets the view be skipped after a message. By default every message
    /// declares the view again. An application that returns `Some` promises
    /// that the view reads nothing but this value and the sources of its
    /// [`bound_label`](Ui::bound_label)s: when a message leaves it equal to
    /// what it was when the view last ran, the view does not run, and the
    /// bound labels are brought up to date in the tree directly.
    ///
    /// Hash whatever the view reads from `self` that is not bound; a count
    /// of the items the view lists, or `Some(0)` for a view that reads
    /// nothing else at all. A change in what a window shows of its own
    /// accord (size, hover and focus the view observed, a slider that input
    /// moved, a theme or locale change, a `Ui::request_redraw`) still
    /// declares it, and so does input waiting for a `Response`. One value
    /// covers every window.
    fn view_state(&self) -> Option<u64> {
        None
    }
    /// A window opened with `Effects::open_window` was closed by the user or
    /// the OS (or went with its owner). Not called for a window `update`
    /// closed with `Effects::close_window`, which the app already knows of.
    fn window_closed(&mut self, _window: WindowId, _effects: &mut Effects<'_, Self::Message>) {}
    /// The user or the OS asked to close a window: its close button, Alt+F4,
    /// or the close button of an [`AppBar`](crate::AppBar). `window` is `None`
    /// for the main window, whose closing ends the application. Return `false`
    /// to keep the window open, after asking about unsaved work through
    /// `effects`, say. `true` by default.
    ///
    /// A close `update` asks for itself, with `Effects::close_window` or
    /// `Effects::window_command(WindowCommand::Close)`, is not asked about, so
    /// that a window kept open can still be closed. Nor are the other windows
    /// when the main one closes.
    fn close_requested(
        &mut self,
        _window: Option<WindowId>,
        _effects: &mut Effects<'_, Self::Message>,
    ) -> bool {
        true
    }
    /// Once, when the event loop ends and every window is gone, before the
    /// process does: save what has to outlive it. It runs on every end of the
    /// loop, one caused by an error included, unless `init` never ran. Not called when the process
    /// is killed, or ends through `std::process::exit`. On Unix the desktop
    /// host ends the loop this way on SIGINT, SIGTERM and SIGHUP, without
    /// asking `close_requested`; a second signal kills the process.
    fn exiting(&mut self) {}
    /// The application was started again while this one ran, with
    /// `AppOptions::single_instance`: the second start handed over its
    /// arguments and ended. The main window has been brought to the front;
    /// open the files of `launch`, or a window, here. Nothing by default.
    #[cfg(feature = "std")]
    fn launched_again(
        &mut self,
        _launch: crate::Launch,
        _effects: &mut Effects<'_, Self::Message>,
    ) {
    }
    /// A window opened with `Effects::open_window`; the main window uses `view`.
    fn view_window(&self, _window: WindowId, ui: &mut Ui<'_, Self::Message>) {
        self.view(ui);
    }
}

/// A part of an application with a message of its own. The parent declares
/// it with [`Ui::component`], which turns its messages into the parent's,
/// and forwards them back in its own `update`, giving it
/// [`Effects::map`] for what it asks of the framework.
pub trait Component {
    /// What the component's widgets send, as for [`App::Message`].
    type Message: Clone + 'static;
    /// Changes the component's own state. The parent calls it from its
    /// `update` with the messages [`Ui::component`] wrapped, and with
    /// [`Effects::map`] for `effects`.
    fn update(&mut self, message: Self::Message, effects: &mut Effects<'_, Self::Message>);
    /// Declares the component, as [`App::view`] does a window.
    fn view(&self, ui: &mut Ui<'_, Self::Message>);
}

/// The message of [`run_with`](https://docs.rs/glassmere-winit/latest/glassmere_winit/fn.run_with.html): a change to
/// apply to the state. It costs one `Rc` per handler per declaration, so
/// applications of any size use an enum.
pub type Action<S> = Rc<dyn Fn(&mut S)>;

/// What a widget sends to write the value it reports into the state, for an
/// application whose message has a place for a change: an [`Action`] is one
/// already, and an enum is one with a variant that holds an `Action` and a
/// `From` for it.
///
/// ```
/// # use glassmere_core::app::{Action, bind};
/// # use glassmere_core::{App, Effects, Ui};
/// # use glassmere_widgets::UiWidgets;
/// #[derive(Clone)]
/// enum Msg {
///     Set(Action<Form>),
///     Submit,
/// }
///
/// impl From<Action<Form>> for Msg {
///     fn from(change: Action<Form>) -> Self {
///         Self::Set(change)
///     }
/// }
///
/// struct Form {
///     name: String,
///     subscribed: bool,
/// }
///
/// impl App for Form {
///     type Message = Msg;
///
///     fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
///         match message {
///             Msg::Set(change) => change(self),
///             Msg::Submit => {}
///         }
///     }
///
///     fn view(&self, ui: &mut Ui<'_, Msg>) {
///         ui.text_input("Name", &self.name, bind(|form: &mut Self, name| form.name = name));
///         ui.checkbox(
///             "Subscribe",
///             self.subscribed,
///             bind(|form: &mut Self, on| form.subscribed = on),
///         );
///     }
/// }
/// ```
///
/// A field then needs no variant of its own and no arm in `update`. What
/// has consequences beyond the field (a request, a job, another window)
/// stays a message with a name.
///
/// The setter is cloned into the change when the widget reports. One that
/// captures nothing, such as a closure over the state alone, is zero-sized,
/// and then declaring the field allocates nothing: the change is allocated
/// when the widget reports. One that captures something is stored with the
/// widget's handler, which is one allocation per declaration. A check box
/// builds the change for its next state while it is declared, as [`change`]
/// does, so a bound check box costs one allocation per declaration.
pub fn bind<S, V, M>(set: impl Fn(&mut S, V) + Clone + 'static) -> impl Fn(V) -> M + 'static
where
    S: 'static,
    V: Clone + 'static,
    M: From<Action<S>>,
{
    move |value: V| {
        let set = set.clone();
        M::from(Rc::new(move |state: &mut S| set(state, value.clone())))
    }
}

/// A message that changes the state and needs no name, for a button or a
/// menu item of an application whose message has a place for a change; see
/// [`bind`]. Unlike a field bound with a setter that captures nothing, it is
/// made when the widget is declared, which is one allocation per declaration.
pub fn change<S: 'static, M: From<Action<S>>>(change: impl Fn(&mut S) + 'static) -> M {
    M::from(Rc::new(change))
}

pub(crate) mod handler;
pub(crate) use handler::Handler;
#[cfg(feature = "std")]
mod delivery;
mod driver;
mod effects;
pub(crate) use effects::Requests;
use effects::{EffectState, SinkRef};

/// The handlers of one `App`, in slots that nodes name by index. The context
/// keeps it as one `Box<dyn Any>`, so that the kernel stays free of the
/// message type.
pub(crate) struct HandlerSlab<M> {
    pub slots: Vec<Option<Handler<M>>>,
    pub free: Vec<u32>,
    /// What the declaration in progress declared, in order; moved into the
    /// slots once reconciled. Its capacity is kept from frame to frame.
    pub frame: Vec<Handler<M>>,
    /// The node each of `frame` went to.
    pub targets: Vec<Option<crate::NodeId>>,
}

impl<M> Default for HandlerSlab<M> {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            frame: Vec::new(),
            targets: Vec::new(),
        }
    }
}

/// What `init` and `update` ask of the framework. Applied after the batch's
/// updates and before the view.
pub struct Effects<'a, M> {
    sink: SinkRef<'a, M>,
    /// The window [`Effects::in_window`] named, for what is asked after it.
    window: Option<WindowId>,
    /// The component these effects were mapped for, which task keys are
    /// scoped by; 0 for the application's own.
    #[cfg(feature = "std")]
    scope: u64,
}

/// What a host keeps for one window of an app: whether it has declared, and
/// whether its next declaration is due whatever else happened, plus what the
/// pointer, focus and keyboard were on when it last declared.
#[derive(Default)]
pub struct Pacing {
    declared: bool,
    force: bool,
    interaction: crate::tree::Interaction,
}

/// Runs an [`App`] on a context: turns each batch of input into messages,
/// updates, applies what the updates asked for, and declares the view only
/// when something it reads may have changed. Hosts and the test harness
/// keep one of these beside the app; applications use `run`.
pub struct AppDriver<M: 'static> {
    effects: EffectState<M>,
    /// Messages sent from outside, and the batch's messages; the capacity
    /// of both is kept.
    sent: Vec<M>,
    batch: Vec<M>,
    /// The result type and job generation of each message of `batch` a task
    /// delivered, in order from where they begin.
    #[cfg(feature = "std")]
    task_tags: Vec<(TypeId, u64)>,
    started: bool,
    /// The windows `take_windows` told the host to open that have not closed.
    open: Vec<WindowId>,
    /// What `App::view_state` answered when a view last ran.
    view_state: Option<u64>,
    /// The pacing of the window `frame` drives.
    own: Pacing,
}

/// One messages source or format shared by every window's context.
pub(crate) struct Shared<T: ?Sized>(pub Rc<T>);

impl Messages for Shared<dyn Messages> {
    fn locale(&self) -> &str {
        self.0.locale()
    }

    fn text(&self, key: &str, args: &[(&str, crate::MessageArg)]) -> Option<String> {
        self.0.text(key, args)
    }
}

impl LocaleFormat for Shared<dyn LocaleFormat> {
    fn number(&self, value: f64, decimals: usize) -> String {
        self.0.number(value, decimals)
    }

    fn parse_number(&self, text: &str) -> Option<f64> {
        self.0.parse_number(text)
    }

    fn date(&self, date: crate::Date, style: crate::DateStyle) -> String {
        self.0.date(date, style)
    }

    fn time(&self, time: crate::Time, seconds: bool) -> String {
        self.0.time(time, seconds)
    }
}
