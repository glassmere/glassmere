//! What `init` and `update` ask of the framework, and where it is kept.

#[cfg(feature = "std")]
use super::delivery::{Delivery, TASK_CAPACITY};
use super::*;

/// Turns what a worker or a channel delivered, behind `&mut Option<T>`, into
/// a message. Erasing `T` this way lets `Effects::map` compose it without
/// knowing it.
#[cfg(feature = "std")]
type Lift<M> = Box<dyn Fn(&mut dyn Any) -> Option<M>>;

/// What a toast's action button sends, built from the action taken.
type OnToastAction<M> = Box<dyn Fn(ToastAction) -> M>;

/// What a paste or a file dialog sends once answered, and for which window.
type OnPaste<M> = (WindowId, Box<dyn Fn(Clip) -> M>);
#[cfg(feature = "std")]
type OnFiles<M> = (WindowId, Box<dyn Fn(Vec<PathBuf>) -> M>);

/// What `update` asked for that does not depend on the message type.
pub(crate) struct Requests {
    /// The latest theme, messages and format `update` asked for, each with
    /// the number of times it was asked: every window's context applies it
    /// once, whichever window's batch ran the `update`.
    pub theme: (u64, Option<Theme>),
    pub zoom: (u64, f32),
    pub messages: (u64, Option<Rc<dyn Messages>>),
    pub format: (u64, Option<Rc<dyn LocaleFormat>>),
    /// Every command rebound, the latest for each, with the number of times
    /// one was asked: every window's context applies them, as it does the
    /// theme.
    pub bindings: (u64, Vec<(String, Option<Shortcut>)>),
    pub clip: Option<Clip>,
    /// What is aimed at one window waits here until that window's batch
    /// applies it: the window whose input sent the message `update` is
    /// running on, the main window for a message from anywhere else, or the
    /// one `Effects::in_window` names.
    #[cfg(feature = "std")]
    pub files: Vec<(WindowId, FileRequest)>,
    /// Windows with a file dialog asked for and not yet answered; the next
    /// request for one waits for the answer.
    #[cfg(feature = "std")]
    pub file_busy: Vec<WindowId>,
    pub paste: Vec<WindowId>,
    pub focus: Vec<(WindowId, String)>,
    pub notifications: Vec<Notification>,
    pub window_commands: Vec<(WindowId, WindowCommand)>,
    /// The windows `update` sent `WindowCommand::Close` to, which the host
    /// does not ask `App::close_requested` about.
    pub(super) app_closes: Vec<WindowId>,
    /// Each toast with a number that ties it to its action.
    pub toasts: Vec<(WindowId, u64, Toast)>,
    /// The id each toast got in its window when it was raised.
    pub toast_ids: Vec<(u64, WindowId, ToastId)>,
    pub(super) next_toast: u64,
    /// The window whose input sent the message `update` is running on.
    pub(super) origin: WindowId,
    /// Windows `update` asked to open and to close, taken by the host.
    pub open_windows: Vec<(WindowId, WindowRequest)>,
    pub close_windows: Vec<WindowId>,
    pub(super) next_window: u64,
    #[cfg(feature = "std")]
    pub(super) tasks: HashMap<TypeId, Box<dyn Delivery>>,
    #[cfg(feature = "std")]
    pub(super) wake: Arc<dyn Fn() -> bool + Send + Sync>,
}

/// Where `Effects` puts what it is asked, typed by the message it is asked
/// in: the driver's own, or a component's mapped onto it.
pub(super) trait Sink<M> {
    fn requests(&mut self) -> &mut Requests;
    fn requests_ref(&self) -> &Requests;
    fn paste(&mut self, window: WindowId, message: Box<dyn Fn(Clip) -> M>);
    #[cfg(feature = "std")]
    fn files(&mut self, window: WindowId, message: Box<dyn Fn(Vec<PathBuf>) -> M>);
    #[cfg(feature = "std")]
    fn task(&mut self, kind: TypeId, key: String, lift: Lift<M>);
    #[cfg(feature = "std")]
    fn channel(&mut self, mailbox: Box<dyn Delivery>, lift: Lift<M>);
    fn toast(&mut self, window: WindowId, toast: Toast, action: Option<OnToastAction<M>>);
}

/// Everything the driver keeps for `Effects`, typed by the app's message.
pub(super) struct EffectState<M> {
    pub(super) requests: Requests,
    /// What each window's pastes and file dialogs send, oldest first.
    pub(super) paste: Vec<OnPaste<M>>,
    #[cfg(feature = "std")]
    pub(super) files: Vec<OnFiles<M>>,
    #[cfg(feature = "std")]
    pub(super) task_messages: HashMap<TypeId, HashMap<String, Lift<M>>>,
    #[cfg(feature = "std")]
    pub(super) channels: Vec<(Box<dyn Delivery>, Lift<M>)>,
    /// What the action of a toast of `requests.toasts` sends, by its number.
    pub(super) toast_actions: HashMap<u64, OnToastAction<M>>,
    /// The actions of raised toasts, by window and id, until the toast leaves.
    pub(super) toast_messages: HashMap<(WindowId, ToastId), OnToastAction<M>>,
}

impl<M> Sink<M> for EffectState<M> {
    fn requests(&mut self) -> &mut Requests {
        &mut self.requests
    }

    fn requests_ref(&self) -> &Requests {
        &self.requests
    }

    fn paste(&mut self, window: WindowId, message: Box<dyn Fn(Clip) -> M>) {
        self.paste.push((window, message));
    }

    #[cfg(feature = "std")]
    fn files(&mut self, window: WindowId, message: Box<dyn Fn(Vec<PathBuf>) -> M>) {
        self.files.push((window, message));
    }

    #[cfg(feature = "std")]
    fn task(&mut self, kind: TypeId, key: String, lift: Lift<M>) {
        self.task_messages
            .entry(kind)
            .or_default()
            .insert(key, lift);
    }

    #[cfg(feature = "std")]
    fn channel(&mut self, mailbox: Box<dyn Delivery>, lift: Lift<M>) {
        self.channels.push((mailbox, lift));
    }

    fn toast(&mut self, window: WindowId, toast: Toast, action: Option<OnToastAction<M>>) {
        let number = self.requests.next_toast;
        self.requests.next_toast += 1;
        self.requests.toasts.push((window, number, toast));
        if let Some(action) = action {
            self.toast_actions.insert(number, action);
        }
    }
}

/// A component's sink: what it asks for in its own message, sent on in its
/// parent's.
struct Mapped<'a, N, M> {
    inner: &'a mut dyn Sink<M>,
    f: Rc<dyn Fn(N) -> M>,
}

impl<N: 'static, M: 'static> Sink<N> for Mapped<'_, N, M> {
    fn requests(&mut self) -> &mut Requests {
        self.inner.requests()
    }

    fn requests_ref(&self) -> &Requests {
        self.inner.requests_ref()
    }

    fn paste(&mut self, window: WindowId, message: Box<dyn Fn(Clip) -> N>) {
        let f = self.f.clone();
        self.inner
            .paste(window, Box::new(move |clip| f(message(clip))));
    }

    #[cfg(feature = "std")]
    fn files(&mut self, window: WindowId, message: Box<dyn Fn(Vec<PathBuf>) -> N>) {
        let f = self.f.clone();
        self.inner
            .files(window, Box::new(move |paths| f(message(paths))));
    }

    #[cfg(feature = "std")]
    fn task(&mut self, kind: TypeId, key: String, lift: Lift<N>) {
        let f = self.f.clone();
        self.inner
            .task(kind, key, Box::new(move |value| lift(value).map(|n| f(n))));
    }

    #[cfg(feature = "std")]
    fn channel(&mut self, mailbox: Box<dyn Delivery>, lift: Lift<N>) {
        let f = self.f.clone();
        self.inner
            .channel(mailbox, Box::new(move |value| lift(value).map(|n| f(n))));
    }

    fn toast(&mut self, window: WindowId, toast: Toast, action: Option<OnToastAction<N>>) {
        let f = self.f.clone();
        let action =
            action.map(|message| Box::new(move |found| f(message(found))) as OnToastAction<M>);
        self.inner.toast(window, toast, action);
    }
}

pub(super) enum SinkRef<'a, M> {
    Borrowed(&'a mut dyn Sink<M>),
    Owned(Box<dyn Sink<M> + 'a>),
}

/// The type of a value, which is all a closure or a function item has to tell
/// it apart by.
#[cfg(feature = "std")]
fn type_id_of<T: 'static>(_: &T) -> TypeId {
    TypeId::of::<T>()
}

impl<'a, M> Effects<'a, M> {
    pub(super) fn new(sink: &'a mut dyn Sink<M>) -> Self {
        Self {
            sink: SinkRef::Borrowed(sink),
            window: None,
            #[cfg(feature = "std")]
            scope: 0,
        }
    }
}

impl<M: 'static> Effects<'_, M> {
    fn sink_ref(&self) -> &dyn Sink<M> {
        match &self.sink {
            SinkRef::Borrowed(sink) => &**sink,
            SinkRef::Owned(sink) => &**sink,
        }
    }

    /// The window what is asked now is aimed at.
    fn target(&self) -> WindowId {
        self.window
            .unwrap_or_else(|| self.sink_ref().requests_ref().origin)
    }

    /// Aims what is asked next, on this `Effects`, at `window`: [`toast`],
    /// [`toast_with`], [`window_command`], [`request_focus`], [`paste`] and
    /// [`choose_files`] (whose dialog is parented to it). Without it each
    /// goes to the window whose input sent the message `update` is handling,
    /// or to the main window, `WindowId::MAIN`, for a message that came from a
    /// task, a channel or `AppDriver::send`. Theme, zoom, messages, format
    /// and key bindings reach every window and are not aimed.
    ///
    /// [`toast`]: Effects::toast
    /// [`toast_with`]: Effects::toast_with
    /// [`window_command`]: Effects::window_command
    /// [`request_focus`]: Effects::request_focus
    /// [`paste`]: Effects::paste
    /// [`choose_files`]: Effects::choose_files
    pub fn in_window(&mut self, window: WindowId) -> &mut Self {
        self.window = Some(window);
        self
    }

    fn sink(&mut self) -> &mut dyn Sink<M> {
        match &mut self.sink {
            SinkRef::Borrowed(sink) => &mut **sink,
            SinkRef::Owned(sink) => &mut **sink,
        }
    }

    fn requests(&mut self) -> &mut Requests {
        self.sink().requests()
    }

    /// Switches design tokens; the view declares once, with the new theme.
    /// It has no effect while the host shows the high-contrast theme because
    /// the system asks for it, and the theme the host kept comes back when
    /// that ends; an application that keeps its own theme calls
    /// `follow_system_high_contrast(false)` in the winit host.
    pub fn set_theme(&mut self, theme: Theme) {
        let requests = self.requests();
        requests.theme = (requests.theme.0 + 1, Some(theme));
    }

    /// Zooms every window of the application: 1.0 is the system's scale,
    /// 1.25 draws everything a quarter bigger, as a browser's zoom does. It is
    /// held between [`MIN_ZOOM`](crate::MIN_ZOOM) and
    /// [`MAX_ZOOM`](crate::MAX_ZOOM). The view reads it with `Ui::zoom`, to
    /// show it or to keep it with the application's settings.
    pub fn set_zoom(&mut self, zoom: f32) {
        let requests = self.requests();
        requests.zoom = (requests.zoom.0 + 1, zoom);
    }

    /// Installs the source of localized text, or removes it with `None`.
    pub fn set_messages(&mut self, messages: Option<Box<dyn Messages>>) {
        let requests = self.requests();
        requests.messages = (requests.messages.0 + 1, messages.map(Rc::from));
    }

    /// Installs locale-aware formatting, or removes it with `None`.
    pub fn set_format(&mut self, format: Option<Box<dyn LocaleFormat>>) {
        let requests = self.requests();
        requests.format = (requests.format.0 + 1, format.map(Rc::from));
    }

    /// Binds a command to other keys in every window; `None` unbinds it.
    pub fn set_binding(&mut self, id: impl Into<String>, shortcut: Option<Shortcut>) {
        let id = id.into();
        let (asked, bindings) = &mut self.requests().bindings;
        *asked += 1;
        bindings.retain(|(bound, _)| *bound != id);
        bindings.push((id, shortcut));
    }

    /// Puts something on the clipboard.
    pub fn copy(&mut self, clip: Clip) {
        self.requests().clip = Some(clip);
    }

    /// Reads the clipboard; what is on it arrives as `message(clip)`.
    pub fn paste(&mut self, message: impl Fn(Clip) -> M + 'static) {
        let window = self.target();
        self.requests().paste.push(window);
        self.sink().paste(window, Box::new(message));
    }

    /// Puts up a file dialog; the paths chosen arrive as `message(paths)`,
    /// empty when it was cancelled.
    #[cfg(feature = "std")]
    pub fn choose_files(
        &mut self,
        request: FileRequest,
        message: impl Fn(Vec<PathBuf>) -> M + 'static,
    ) {
        let window = self.target();
        self.requests().files.push((window, request));
        self.sink().files(window, Box::new(message));
    }

    /// Moves keyboard focus to the widget declared with this key (see
    /// [`Ui::keyed`](crate::Ui::keyed)), once the view has declared.
    ///
    /// A key on something that does not take focus itself, such as a column,
    /// a form or a panel, focuses what it holds: the text of a code editor,
    /// rich editor or text area with the key, or else the first widget inside
    /// that Tab would reach, skipping hidden and disabled ones. A focusable
    /// widget with the key wins over a container with it, and of several alike
    /// the one declared first. A key that names nothing focusable leaves the
    /// focus where it is.
    pub fn request_focus(&mut self, key: impl Into<String>) {
        let window = self.target();
        self.requests().focus.push((window, key.into()));
    }

    /// Posts a message to the desktop's notification area.
    pub fn notify(&mut self, notification: Notification) {
        self.requests().notifications.push(notification);
    }

    /// Moves, resizes, minimizes, maximizes or closes the window.
    pub fn window_command(&mut self, command: WindowCommand) {
        let window = self.target();
        let requests = self.requests();
        if command == WindowCommand::Close && !requests.app_closes.contains(&window) {
            requests.app_closes.push(window);
        }
        requests.window_commands.push((window, command));
    }

    /// Shows a short message in the bottom corner at the end of the reading
    /// direction. It leaves after its duration, which pauses while the
    /// pointer or the keyboard is on any toast. Four show at once and later
    /// ones wait. A toast equal to one already there restarts it instead of
    /// stacking. Its action button, if it has one, only closes it.
    pub fn toast(&mut self, toast: Toast) {
        let window = self.target();
        self.sink().toast(window, toast, None);
    }

    /// [`Effects::toast`] whose action button sends `message(action)` when
    /// clicked.
    pub fn toast_with(&mut self, toast: Toast, message: impl Fn(ToastAction) -> M + 'static) {
        let window = self.target();
        self.sink().toast(window, toast, Some(Box::new(message)));
    }

    /// Opens another window, which `App::view_window` declares. The identity
    /// is handed out now; the host opens the window after the batch.
    pub fn open_window(&mut self, request: WindowRequest) -> WindowId {
        let requests = self.requests();
        requests.next_window += 1;
        let id = WindowId(requests.next_window);
        requests.open_windows.push((id, request));
        id
    }

    /// Closes a window `open_window` opened. The host closes it after the batch.
    pub fn close_window(&mut self, window: WindowId) {
        self.requests().close_windows.push(window);
    }

    /// Runs `job` on a thread of its own. What it sends arrives as
    /// `message(value)` in the next batch after it was sent, beside whatever
    /// else is waiting for that batch; a batch takes at most 256 values per
    /// result type, and the rest wait for the next one.
    ///
    /// Starting a job cancels the job that ran under the same `key`, whatever
    /// type that one sends: its [`Cancel`] is set, so `cancelled()` is true
    /// for it, and nothing it sends arrives, including what it had already
    /// sent. The same holds after [`Effects::cancel`]. The returned
    /// [`Cancel`] stops this job alone.
    ///
    /// A key belongs to the `Effects` it is used on: the ones [`Effects::map`]
    /// gives a component have keys of their own, so two components, or a
    /// component and its parent, can each have a job under `"load"` without
    /// superseding each other.
    ///
    /// The job's thread is named `glassmere-task:` and the key. A job that
    /// panics ends like one that returned, and the panic is logged as an
    /// error on the `glassmere::diagnostics` target; a job the application
    /// must hear a failure from catches it and sends it.
    ///
    /// ```
    /// use glassmere_core::{App, AppDriver, Context, Effects, MonospaceMeasurer, Ui};
    /// use glassmere_scene::Size;
    /// use std::time::Duration;
    ///
    /// #[derive(Clone)]
    /// enum Message {
    ///     Load,
    ///     Loaded(u32),
    /// }
    ///
    /// #[derive(Default)]
    /// struct Loader {
    ///     value: Option<u32>,
    /// }
    ///
    /// impl App for Loader {
    ///     type Message = Message;
    ///
    ///     fn update(&mut self, message: Message, effects: &mut Effects<'_, Message>) {
    ///         match message {
    ///             // The job's answer arrives as `Loaded(42)`, in a later batch.
    ///             Message::Load => {
    ///                 let _ = effects.spawn(
    ///                     "load",
    ///                     |out| {
    ///                         let _ = out.send_blocking(42);
    ///                     },
    ///                     Message::Loaded,
    ///                 );
    ///             }
    ///             Message::Loaded(value) => self.value = Some(value),
    ///         }
    ///     }
    ///
    ///     fn view(&self, ui: &mut Ui<'_, Message>) {
    ///         ui.label(format!("{:?}", self.value));
    ///     }
    /// }
    ///
    /// // A host runs a batch when the driver's wake-up asks it to; this one
    /// // waits on a channel for the job to do so.
    /// let (wake, woken) = std::sync::mpsc::channel();
    /// let mut driver = AppDriver::new(move || wake.send(()).is_ok());
    /// let (mut app, mut context) = (Loader::default(), Context::new());
    /// let size = Size::new(200.0, 100.0);
    /// driver.send(Message::Load);
    /// driver.frame(&mut app, &mut context, size, &mut MonospaceMeasurer);
    /// while app.value.is_none() {
    ///     woken.recv_timeout(Duration::from_secs(10)).expect("the job woke the host");
    ///     driver.frame(&mut app, &mut context, size, &mut MonospaceMeasurer);
    /// }
    /// assert_eq!(app.value, Some(42));
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if the task table kept for the result type `T` holds another
    /// type, which would be a bug in this crate.
    #[cfg(feature = "std")]
    pub fn spawn<T: Send + 'static>(
        &mut self,
        key: impl Into<String>,
        job: impl FnOnce(TaskSender<String, T>) + Send + 'static,
        message: impl Fn(T) -> M + 'static,
    ) -> Cancel {
        let key = key.into();
        // The thread builder panics on a NUL in a name.
        let name = alloc::format!("glassmere-task:{}", key.replace('\0', " "));
        let key = self.scoped(key);
        let kind = TypeId::of::<T>();
        let requests = self.requests();
        // Jobs live in one table per result type, and a table only supersedes
        // within itself, so the older job under this key in any other table
        // is stopped here.
        for (other, tasks) in &mut requests.tasks {
            if *other != kind {
                tasks.cancel(&key);
            }
        }
        let wake = requests.wake.clone();
        let tasks = requests
            .tasks
            .entry(kind)
            .or_insert_with(|| Box::new(Tasks::<String, T>::new(TASK_CAPACITY, move || wake())))
            .as_any()
            .downcast_mut::<Tasks<String, T>>()
            .expect("one task table per value type");
        let cancel = tasks.spawn_named(name, key.clone(), job);
        self.sink().task(
            kind,
            key,
            Box::new(move |value| value.downcast_mut::<Option<T>>()?.take().map(&message)),
        );
        cancel
    }

    /// Stops the job under this key, whatever type it sends: its [`Cancel`]
    /// is set, and nothing it sends arrives, including what it had sent
    /// before. [`Effects::running`] is false for the key from then on.
    #[cfg(feature = "std")]
    pub fn cancel(&mut self, key: &str) {
        let key = self.scoped(key.to_owned());
        for tasks in self.requests().tasks.values_mut() {
            tasks.cancel(&key);
        }
    }

    /// Whether a job under this key is still running: it was started with
    /// [`Effects::spawn`], has not been cancelled or superseded, and has not
    /// yet dropped its [`TaskSender`], whatever type it sends.
    #[cfg(feature = "std")]
    #[must_use]
    pub fn running(&self, key: &str) -> bool {
        let key = self.scoped(key.to_owned());
        self.sink_ref()
            .requests_ref()
            .tasks
            .values()
            .any(|tasks| tasks.running(&key))
    }

    /// A channel for values from anywhere: each arrives as `message(value)`
    /// in the next batch after it was sent, beside whatever else is waiting
    /// for that batch; a batch takes at most 256 values from one channel, and
    /// the rest wait for the next one. A channel has no key: nothing
    /// supersedes or cancels it. Typically opened in `init`.
    #[cfg(feature = "std")]
    pub fn channel<T: Send + 'static>(
        &mut self,
        capacity: usize,
        message: impl Fn(T) -> M + 'static,
    ) -> MessageSender<T> {
        let wake = self.requests().wake.clone();
        let (sender, mailbox) = crate::message_channel::<T>(capacity, move || wake());
        self.sink().channel(
            Box::new(mailbox),
            Box::new(move |value| value.downcast_mut::<Option<T>>()?.take().map(&message)),
        );
        sender
    }

    /// The effects of a component, whose messages `f` turns into this one's.
    ///
    /// The component has task keys of its own: what it passes to
    /// [`Effects::spawn`], [`Effects::cancel`] and [`Effects::running`] means
    /// something else to its parent and to a sibling, and a level that maps
    /// again has its own again. The component is told apart by the type of `f`,
    /// which is the same on every call, so a variant of the parent's message
    /// (`effects.map(Msg::Search)`) or a closure is one component wherever the
    /// parent calls `map` with it. Components that share one closure, such as
    /// the rows of a list wrapped as `move |m| Msg::Row(id, m)`, share their
    /// keys too; put the row in the key.
    pub fn map<N: 'static>(&mut self, f: impl Fn(N) -> M + 'static) -> Effects<'_, N> {
        let window = self.window;
        #[cfg(feature = "std")]
        let scope = {
            use core::hash::{Hash, Hasher};
            let mut hasher = std::hash::DefaultHasher::new();
            (self.scope, type_id_of(&f)).hash(&mut hasher);
            hasher.finish()
        };
        Effects {
            sink: SinkRef::Owned(Box::new(Mapped {
                inner: self.sink(),
                f: Rc::new(f),
            })),
            window,
            #[cfg(feature = "std")]
            scope,
        }
    }

    /// `key` as the tables hold it: as it is for the application's own
    /// effects, and tagged with the component for the ones `map` made.
    #[cfg(feature = "std")]
    fn scoped(&self, key: String) -> String {
        match self.scope {
            0 => key,
            scope => alloc::format!("{scope:016x}/{key}"),
        }
    }
}
