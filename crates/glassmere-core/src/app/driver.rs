//! Runs an app on a context, a batch at a time.

#[cfg(feature = "std")]
use super::delivery::DELIVERED_PER_BATCH;
use super::*;

impl Pacing {
    /// The window declares on its next frame whatever else happened.
    pub fn invalidate(&mut self) {
        self.force = true;
    }

    /// Whether the window's next frame declares for that reason alone.
    #[must_use]
    pub fn invalidated(&self) -> bool {
        self.force
    }
}

impl<M: Clone + 'static> AppDriver<M> {
    /// `wake` asks the host for a frame; workers and channels call it from
    /// other threads when they deliver.
    pub fn new(wake: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        // Only threads and channels wake the host.
        #[cfg(not(feature = "std"))]
        let _ = wake;
        Self {
            effects: EffectState {
                requests: Requests {
                    theme: (0, None),
                    zoom: (0, 1.0),
                    messages: (0, None),
                    format: (0, None),
                    bindings: (0, Vec::new()),
                    clip: None,
                    #[cfg(feature = "std")]
                    files: Vec::new(),
                    #[cfg(feature = "std")]
                    file_busy: Vec::new(),
                    paste: Vec::new(),
                    focus: Vec::new(),
                    notifications: Vec::new(),
                    window_commands: Vec::new(),
                    app_closes: Vec::new(),
                    toasts: Vec::new(),
                    toast_ids: Vec::new(),
                    next_toast: 0,
                    origin: WindowId::MAIN,
                    open_windows: Vec::new(),
                    close_windows: Vec::new(),
                    next_window: 0,
                    #[cfg(feature = "std")]
                    tasks: HashMap::new(),
                    #[cfg(feature = "std")]
                    wake: Arc::new(wake),
                },
                paste: Vec::new(),
                #[cfg(feature = "std")]
                files: Vec::new(),
                #[cfg(feature = "std")]
                task_messages: HashMap::new(),
                #[cfg(feature = "std")]
                channels: Vec::new(),
                toast_actions: HashMap::new(),
                toast_messages: HashMap::new(),
            },
            sent: Vec::new(),
            batch: Vec::new(),
            #[cfg(feature = "std")]
            task_tags: Vec::new(),
            started: false,
            open: Vec::new(),
            view_state: None,
            own: Pacing::default(),
        }
    }

    /// A message for the next frame, before the ones its input produces.
    pub fn send(&mut self, message: M) {
        self.sent.push(message);
    }

    /// Whether a message is waiting for the next frame.
    #[must_use]
    pub fn has_messages(&self) -> bool {
        !self.sent.is_empty()
    }

    /// How many jobs started with [`Effects::spawn`] are running or have
    /// results the next batch has yet to deliver, plus how many values sent on a
    /// channel wait for it. A job that was cancelled or superseded is not
    /// counted. The test harness runs batches until this is zero.
    #[cfg(feature = "std")]
    #[must_use]
    pub fn pending_tasks(&self) -> usize {
        let requests = &self.effects.requests;
        let jobs: usize = requests.tasks.values().map(|tasks| tasks.pending()).sum();
        let sent: usize = self
            .effects
            .channels
            .iter()
            .map(|(mailbox, _)| mailbox.pending())
            .sum();
        jobs + sent
    }

    /// Makes the next frame declare: after a scale factor change, a hot
    /// reload, or a change to the app made outside `update`.
    pub fn invalidate(&mut self) {
        self.own.invalidate();
    }

    /// The windows `update` asked to open and to close since the last call,
    /// for the host to carry out.
    pub fn take_windows(&mut self) -> (Vec<(WindowId, WindowRequest)>, Vec<WindowId>) {
        let requests = &mut self.effects.requests;
        let mut opened = core::mem::take(&mut requests.open_windows);
        let closed = core::mem::take(&mut requests.close_windows);
        // A host closes before it opens, so one closed already is not passed on.
        opened.retain(|(window, _)| !closed.contains(window));
        let mut open = core::mem::take(&mut self.open);
        open.retain(|window| !closed.contains(window));
        open.extend(opened.iter().map(|(window, _)| *window));
        let given = self.effects.requests.next_window;
        // A job may still aim at a window long after it closed: one whose id
        // was given out and is not open.
        self.forget_windows(|window| {
            closed.contains(&window)
                || (window != WindowId::MAIN && window.0 <= given && !open.contains(&window))
        });
        self.open = open;
        (opened, closed)
    }

    /// Tells the app a window of its own was closed from outside. Every view
    /// is due, and the windows `update` asked for are in
    /// [`take_windows`](Self::take_windows).
    pub fn window_closed<A: App<Message = M>>(&mut self, app: &mut A, window: WindowId) {
        self.open.retain(|open| *open != window);
        self.forget_windows(|target| target == window);
        self.effects.requests.origin = WindowId::MAIN;
        app.window_closed(window, &mut Effects::new(&mut self.effects));
    }

    /// Asks the app whether a window the user or the OS asked to close may
    /// go, see [`App::close_requested`]. The windows `update` asked for
    /// meanwhile are in [`take_windows`](Self::take_windows), and every view
    /// is due. A close `update` sent itself with
    /// `Effects::window_command(WindowCommand::Close)` is not asked about, and
    /// the answer is `true`.
    pub fn close_requested<A: App<Message = M>>(&mut self, app: &mut A, window: WindowId) -> bool {
        let requests = &mut self.effects.requests;
        if let Some(at) = requests.app_closes.iter().position(|w| *w == window) {
            requests.app_closes.swap_remove(at);
            return true;
        }
        requests.origin = window;
        app.close_requested(
            (window != WindowId::MAIN).then_some(window),
            &mut Effects::new(&mut self.effects),
        )
    }

    /// Tells the app the event loop ended, see [`App::exiting`]. An app that
    /// never started, because the first window failed, is not told.
    pub fn exiting<A: App<Message = M>>(&mut self, app: &mut A) {
        if self.started {
            app.exiting();
        }
    }

    /// Tells the app it was started again, see [`App::launched_again`].
    /// Every view is due, and the windows `update` asked for are in
    /// [`take_windows`](Self::take_windows).
    #[cfg(feature = "std")]
    pub fn launched_again<A: App<Message = M>>(&mut self, app: &mut A, launch: crate::Launch) {
        // A second start can arrive before the first frame.
        self.start(app);
        self.effects.requests.origin = WindowId::MAIN;
        app.launched_again(launch, &mut Effects::new(&mut self.effects));
    }

    /// Runs `App::init`, once.
    fn start<A: App<Message = M>>(&mut self, app: &mut A) {
        if !self.started {
            self.started = true;
            self.effects.requests.origin = WindowId::MAIN;
            app.init(&mut Effects::new(&mut self.effects));
        }
    }

    /// Drops what was aimed at windows that are gone, and the messages that
    /// were to answer it.
    fn forget_windows(&mut self, gone: impl Fn(WindowId) -> bool) {
        let effects = &mut self.effects;
        let requests = &mut effects.requests;
        #[cfg(feature = "std")]
        {
            requests.files.retain(|(target, _)| !gone(*target));
            requests.file_busy.retain(|target| !gone(*target));
        }
        requests.paste.retain(|target| !gone(*target));
        requests.focus.retain(|(target, _)| !gone(*target));
        requests
            .window_commands
            .retain(|(target, _)| !gone(*target));
        requests.app_closes.retain(|target| !gone(*target));
        let actions = &mut effects.toast_actions;
        requests.toasts.retain(|(target, number, _)| {
            let keep = !gone(*target);
            if !keep {
                actions.remove(number);
            }
            keep
        });
        effects.paste.retain(|(target, _)| !gone(*target));
        #[cfg(feature = "std")]
        effects.files.retain(|(target, _)| !gone(*target));
        effects
            .toast_messages
            .retain(|(target, _), _| !gone(*target));
    }

    /// The windows with something aimed at them that their next batch
    /// applies. A host gives each one a frame, which is how an effect aimed
    /// at a window other than the one that ran `update` gets there.
    #[must_use]
    pub fn awaiting(&self) -> Vec<WindowId> {
        let requests = &self.effects.requests;
        let mut windows = Vec::new();
        let mut note = |window: WindowId| {
            if !windows.contains(&window) {
                windows.push(window);
            }
        };
        requests
            .toasts
            .iter()
            .for_each(|(window, ..)| note(*window));
        requests
            .window_commands
            .iter()
            .for_each(|(window, _)| note(*window));
        requests.focus.iter().for_each(|(window, _)| note(*window));
        requests.paste.iter().for_each(|window| note(*window));
        #[cfg(feature = "std")]
        for (window, _) in &requests.files {
            if !requests.file_busy.contains(window) {
                note(*window);
            }
        }
        windows
    }

    /// The first half of a batch, on the context of one window: the input
    /// the context has collected since its last frame becomes messages, and
    /// `update` runs on each in order. Returns how many messages there were,
    /// and whether they or a request `update` made may change what a view
    /// reads. When that is so, every window's view is due, so a host with
    /// several windows invalidates each one's [`Pacing`].
    pub fn batch<A: App<Message = M>>(
        &mut self,
        app: &mut A,
        context: &mut Context,
    ) -> (usize, bool) {
        self.batch_in(WindowId::MAIN, app, context)
    }

    /// [`batch`](Self::batch) on the context of `window`, `WindowId::MAIN`
    /// for the first one. What the updates ask of one window goes to the
    /// window whose input sent the message, and to the main window for a
    /// message from [`send`](Self::send), a task or a channel; `window`'s
    /// context gets what was aimed at it, from this batch or an earlier one.
    pub fn batch_in<A: App<Message = M>>(
        &mut self,
        window: WindowId,
        app: &mut A,
        context: &mut Context,
    ) -> (usize, bool) {
        self.start(app);
        let mut batch = core::mem::take(&mut self.batch);
        batch.append(&mut self.sent);
        let sent = batch.len();
        // Before the queue is emptied: the declaration drops what comes later.
        context.deliver_early();
        context.update_edge_scroll();
        context.update_touches();
        context.resolve(&mut batch);
        let own = self.deliver(window, context, &mut batch);
        let messages = batch.len();
        for (index, message) in batch.drain(..).enumerate() {
            // An `update` earlier in the batch may have cancelled or
            // superseded the job this came from after it was delivered.
            #[cfg(feature = "std")]
            if let Some((kind, generation)) = index
                .checked_sub(own)
                .and_then(|task| self.task_tags.get(task))
                && self
                    .effects
                    .requests
                    .tasks
                    .get(kind)
                    .is_some_and(|tasks| tasks.dropped(*generation))
            {
                continue;
            }
            self.effects.requests.origin = if index < sent || index >= own {
                WindowId::MAIN
            } else {
                window
            };
            app.update(message, &mut Effects::new(&mut self.effects));
        }
        self.effects.requests.origin = WindowId::MAIN;
        self.batch = batch;
        let changed = context.apply_requests(window, &mut self.effects.requests);
        self.adopt_toast_actions();
        context.prepare_batch();
        // Messages leave the view as it was when the application says what
        // it reads and that is unchanged; a request that `update` made to
        // the host does not.
        let covered = messages > 0
            && app
                .view_state()
                .is_some_and(|now| self.view_state == Some(now));
        (messages, changed || (messages > 0 && !covered))
    }

    /// The second half of a batch, on the same context: declares the view
    /// if it is due, and lays out and paints either way. `window` is `None`
    /// for the main window, which declares with `App::view`; any other
    /// declares with `App::view_window`. `messages` is what `batch` returned.
    #[expect(
        clippy::too_many_arguments,
        reason = "each argument belongs to a different part of the host, which keeps them apart"
    )]
    pub fn declare<A: App<Message = M>>(
        &mut self,
        app: &A,
        context: &mut Context,
        size: Size,
        measurer: &mut impl TextMeasurer,
        window: Option<WindowId>,
        pacing: &mut Pacing,
        messages: usize,
    ) -> FrameStats {
        context.answer_hot_save(|| app.save_state());
        let forced = core::mem::take(&mut pacing.force);
        let covered = app
            .view_state()
            .is_some_and(|now| self.view_state == Some(now));
        let asked = forced || context.interaction_moved(&pacing.interaction);
        let declare = !pacing.declared || asked || context.view_wanted(size, covered);
        if declare {
            pacing.declared = true;
            self.view_state = app.view_state();
            match window {
                None => context.run_app(size, measurer, asked, |ui| app.view(ui)),
                Some(id) => context.run_app(size, measurer, asked, |ui| app.view_window(id, ui)),
            };
        } else {
            context.refresh(size, measurer);
        }
        let target = window.unwrap_or(WindowId::MAIN);
        let mut focus = None;
        self.effects.requests.focus.retain(|(window, key)| {
            if *window == target {
                focus = Some(key.clone());
            }
            *window != target
        });
        if let Some(key) = focus {
            context.focus_named(&key);
        }
        pacing.interaction = context.interaction();
        context.note_batch(declare, messages)
    }

    /// Keeps the actions of the toasts just raised, under the ids they got.
    fn adopt_toast_actions(&mut self) {
        let effects = &mut self.effects;
        for (number, window, id) in effects.requests.toast_ids.drain(..) {
            if let Some(action) = effects.toast_actions.remove(&number) {
                effects.toast_messages.insert((window, id), action);
            }
        }
    }

    /// One batch of a single-window host: [`batch`](Self::batch), then
    /// [`declare`](Self::declare) with this driver's own pacing.
    pub fn frame<A: App<Message = M>>(
        &mut self,
        app: &mut A,
        context: &mut Context,
        size: Size,
        measurer: &mut impl TextMeasurer,
    ) -> FrameStats {
        let (messages, dirty) = self.batch(app, context);
        if dirty {
            self.own.invalidate();
        }
        let mut pacing = core::mem::take(&mut self.own);
        let stats = self.declare(&*app, context, size, measurer, None, &mut pacing, messages);
        self.own = pacing;
        stats
    }

    /// What arrived for the messages `Effects` registered: the toast
    /// actions, the clipboard and a file dialog's answer for this window,
    /// then workers and channels. Returns where the messages from workers and
    /// channels begin in `out`: the main window's.
    fn deliver(&mut self, window: WindowId, context: &mut Context, out: &mut Vec<M>) -> usize {
        let effects = &mut self.effects;
        let messages = &mut effects.toast_messages;
        for action in context.take_toast_actions(|id| messages.contains_key(&(window, id))) {
            if let Some(message) = messages.remove(&(window, action.id)) {
                out.push(message(action));
            }
        }
        messages.retain(|(target, id), _| *target != window || context.has_toast(*id));
        if effects.paste.iter().any(|(target, _)| *target == window)
            && let Some(clip) = context.take_pasted()
        {
            // One answer serves every paste asked before it came.
            for (_, message) in effects
                .paste
                .extract_if(.., |(target, _)| *target == window)
            {
                out.push(message(clip.clone()));
            }
        }
        #[cfg(feature = "std")]
        if let Some(first) = effects
            .files
            .iter()
            .position(|(target, _)| *target == window)
            && let Some(paths) = context.take_chosen_files()
        {
            effects
                .requests
                .file_busy
                .retain(|target| *target != window);
            let (_, message) = effects.files.remove(first);
            out.push(message(paths));
        }
        let own_end = out.len();
        #[cfg(feature = "std")]
        self.task_tags.clear();
        #[cfg(feature = "std")]
        for (kind, tasks) in &mut effects.requests.tasks {
            let messages = effects.task_messages.get(kind);
            let tags = &mut self.task_tags;
            tasks.deliver(DELIVERED_PER_BATCH, &mut |from, value| {
                if let Some((key, generation)) = from
                    && let Some(message) = messages
                        .and_then(|m| m.get(key))
                        .and_then(|lift| lift(value))
                {
                    out.push(message);
                    tags.push((*kind, generation));
                }
            });
            // A job the table has forgotten ended and had everything
            // delivered, or was cancelled; its way back to a message goes too.
            if let Some(messages) = effects.task_messages.get_mut(kind) {
                messages.retain(|key, _| tasks.tracks(key));
            }
        }
        #[cfg(feature = "std")]
        effects.channels.retain_mut(|(mailbox, lift)| {
            mailbox.deliver(DELIVERED_PER_BATCH, &mut |_, value| out.extend(lift(value)));
            !mailbox.closed()
        });
        own_end
    }
}

#[cfg(test)]
mod tests;
