//! What the desktop asks of an application run with `run`: the `Hosting` it
//! drives, the state every window declares from, and the window views.

use super::{AppWindow, MAIN, View, run_single};
use crate::{AppOptions, Declare, Result};
use glassmere_core::{App, AppDriver, Context, FrameStats, Pacing, TextMeasurer};
use glassmere_render_wgpu::TextSystem;
use glassmere_scene::Size;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// What `update` asked for and the host has not carried out yet.
type AppRequests = (
    Vec<(AppWindow, glassmere_core::WindowRequest)>,
    Vec<AppWindow>,
);

/// What the desktop asks of an application run with `run`, whatever its
/// state is. The windows it opens and closes come from `update`.
pub(crate) trait Hosting {
    /// The view of a window `update` opened.
    fn open_view(&self, window: AppWindow) -> View;
    /// What `update` asked to open and to close since the last call.
    fn take_requests(&mut self) -> AppRequests;
    /// The windows whose view a batch made due, which need a frame.
    fn due(&self) -> Vec<AppWindow>;
    /// The application was started again; see `App::launched_again`.
    fn launched_again(&mut self, launch: glassmere_core::Launch);
    /// A window is gone; its pacing goes with it. `by_app` when `update`
    /// closed it, otherwise the app is told and its answer is a request.
    fn closed(&mut self, window: AppWindow, by_app: bool);
    /// The user or the OS asked to close a window: whether the application
    /// lets it go, see `App::close_requested`.
    fn close_requested(&mut self, window: AppWindow) -> bool;
    /// The event loop ended; see `App::exiting`.
    fn exiting(&mut self);
}

/// The state every window of an application with `run` declares from:
/// the `App`, its driver with the one message queue, and each window's pacing.
pub(super) struct Shared<A: App> {
    pub(super) app: A,
    pub(super) driver: AppDriver<A::Message>,
    pub(super) windows: HashMap<AppWindow, Pacing>,
    pub(super) opened: Vec<(AppWindow, glassmere_core::WindowRequest)>,
    pub(super) closed: Vec<AppWindow>,
}

impl<A: App> Shared<A> {
    /// One window's frame. Its batch runs on its own context; when the batch
    /// changed what views read, every window's view is due.
    pub(super) fn frame(
        &mut self,
        window: AppWindow,
        context: &mut Context,
        size: Size,
        text: &mut impl TextMeasurer,
    ) -> FrameStats {
        let (messages, dirty) = self.driver.batch_in(window, &mut self.app, context);
        let (opened, closed) = self.driver.take_windows();
        self.opened.extend(opened);
        self.closed.extend(closed);
        if dirty {
            for pacing in self.windows.values_mut() {
                pacing.invalidate();
            }
        }
        let mut pacing = self.windows.remove(&window).unwrap_or_default();
        let stats = self.driver.declare(
            &self.app,
            context,
            size,
            text,
            (window != MAIN).then_some(window),
            &mut pacing,
            messages,
        );
        self.windows.insert(window, pacing);
        stats
    }
}

/// The host of an application run with `run`, shared with its windows.
pub(super) struct AppHost<A: App> {
    pub(super) shared: Rc<RefCell<Shared<A>>>,
}

impl<A: App> Hosting for AppHost<A> {
    fn launched_again(&mut self, launch: glassmere_core::Launch) {
        let mut shared = self.shared.borrow_mut();
        let shared = &mut *shared;
        shared.driver.launched_again(&mut shared.app, launch);
        let (opened, closed) = shared.driver.take_windows();
        shared.opened.extend(opened);
        shared.closed.extend(closed);
        for pacing in shared.windows.values_mut() {
            pacing.invalidate();
        }
    }

    fn open_view(&self, window: AppWindow) -> View {
        self.shared.borrow_mut().windows.entry(window).or_default();
        Box::new(WindowView {
            shared: self.shared.clone(),
            window,
        })
    }

    fn take_requests(&mut self) -> AppRequests {
        let mut shared = self.shared.borrow_mut();
        let closed = std::mem::take(&mut shared.closed);
        let mut opened = std::mem::take(&mut shared.opened);
        // Closes are carried out first, so a window that is already closed
        // again must not reach the opens.
        opened.retain(|(window, _)| !closed.contains(window));
        (opened, closed)
    }

    fn due(&self) -> Vec<AppWindow> {
        let shared = self.shared.borrow();
        let mut due: Vec<_> = shared
            .windows
            .iter()
            .filter(|(_, pacing)| pacing.invalidated())
            .map(|(window, _)| *window)
            .collect();
        // Something aimed at a window other than the one that ran `update`
        // is applied by that window's own batch.
        for window in shared.driver.awaiting() {
            if !due.contains(&window) {
                due.push(window);
            }
        }
        due
    }

    fn closed(&mut self, window: AppWindow, by_app: bool) {
        let mut shared = self.shared.borrow_mut();
        let shared = &mut *shared;
        shared.windows.remove(&window);
        if by_app || window == MAIN {
            return;
        }
        shared.driver.window_closed(&mut shared.app, window);
        let (opened, closed) = shared.driver.take_windows();
        shared.opened.extend(opened);
        shared.closed.extend(closed);
        for pacing in shared.windows.values_mut() {
            pacing.invalidate();
        }
    }

    fn close_requested(&mut self, window: AppWindow) -> bool {
        let mut shared = self.shared.borrow_mut();
        let shared = &mut *shared;
        let closes = shared.driver.close_requested(&mut shared.app, window);
        let (opened, closed) = shared.driver.take_windows();
        shared.opened.extend(opened);
        shared.closed.extend(closed);
        for pacing in shared.windows.values_mut() {
            pacing.invalidate();
        }
        closes
    }

    fn exiting(&mut self) {
        let shared = &mut *self.shared.borrow_mut();
        shared.driver.exiting(&mut shared.app);
    }
}

/// One window of an application run with `run`. It declares through the
/// shared state, with `App::view` for the main window and `App::view_window`
/// for the others.
pub(super) struct WindowView<A: App> {
    pub(super) shared: Rc<RefCell<Shared<A>>>,
    pub(super) window: AppWindow,
}

impl<A: App> Declare for WindowView<A> {
    fn frame(&mut self, context: &mut Context, size: Size, text: &mut TextSystem) -> FrameStats {
        self.shared
            .borrow_mut()
            .frame(self.window, context, size, text)
    }

    fn hot_state(&mut self, _: &mut Context, _: Size, _: &mut TextSystem) -> String {
        self.shared.borrow().app.save_state().unwrap_or_default()
    }

    fn invalidate(&mut self) {
        self.shared
            .borrow_mut()
            .windows
            .entry(self.window)
            .or_default()
            .invalidate();
    }

    /// The application's state is one, so only the main window saves it.
    fn saves_state(&self) -> bool {
        self.window == MAIN
    }
}

/// Runs an application: its first window declares with `App::view`, and the
/// windows `Effects::open_window` opens declare with `App::view_window`.
pub(crate) fn run_app<A: App>(options: AppOptions, app: A) -> Result<()> {
    run_single(options, |wake| {
        let shared = Rc::new(RefCell::new(Shared {
            app,
            driver: AppDriver::new(move || wake.wake()),
            windows: HashMap::new(),
            opened: Vec::new(),
            closed: Vec::new(),
        }));
        let view: View = Box::new(WindowView {
            shared: shared.clone(),
            window: MAIN,
        });
        let host: Box<dyn Hosting> = Box::new(AppHost { shared });
        (view, Some(host))
    })
}
