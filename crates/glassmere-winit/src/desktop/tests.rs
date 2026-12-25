//! Unit tests for the parent module, kept in their own file so the module itself stays short.

use super::hosting::{AppHost, Shared, WindowView};
use super::*;
use crate::application::wake_deadline;
use glassmere_core::{
    App, AppDriver, Context, Effects, MonospaceMeasurer, Theme, Ui, WindowCommand,
};
use glassmere_scene::Size;

const SIZE: Size = Size::new(400.0, 300.0);

#[derive(Clone)]
enum Msg {
    Open,
    Bump,
    Close,
    /// `update` closes the main window with the window command.
    Quit,
    /// `update` closes the main window with `close_window`.
    CloseMain,
}

/// What each window's view saw: the window (`None` for the main one) and the count.
type Seen = Rc<RefCell<Vec<(Option<AppWindow>, i32)>>>;

#[derive(Default)]
struct Probe {
    count: i32,
    second: Option<AppWindow>,
    seen: Seen,
    /// The windows the app was told were closed from outside.
    gone: Vec<AppWindow>,
    /// Whether `close_requested` keeps the window, opening a window to ask about it,
    /// and the windows it was asked about.
    keep: bool,
    asked: Vec<Option<AppWindow>>,
    exited: u32,
}

impl App for Probe {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Open => {
                self.second = Some(effects.open_window(glassmere_core::WindowRequest {
                    title: "Second".into(),
                    ..Default::default()
                }));
            }
            Msg::Bump => self.count += 1,
            Msg::Close => {
                if let Some(window) = self.second {
                    effects.close_window(window);
                }
            }
            Msg::Quit => effects.window_command(WindowCommand::Close),
            Msg::CloseMain => effects.close_window(MAIN),
        }
    }

    fn close_requested(
        &mut self,
        window: Option<AppWindow>,
        effects: &mut Effects<'_, Msg>,
    ) -> bool {
        self.asked.push(window);
        if self.keep {
            self.second = Some(effects.open_window(glassmere_core::WindowRequest::default()));
        }
        !self.keep
    }

    fn exiting(&mut self) {
        self.exited += 1;
    }

    fn window_closed(&mut self, window: AppWindow, effects: &mut Effects<'_, Msg>) {
        self.gone.push(window);
        self.second = Some(effects.open_window(glassmere_core::WindowRequest::default()));
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        self.seen.borrow_mut().push((None, self.count));
        ui.label(format!("count {}", self.count));
    }

    fn view_window(&self, window: AppWindow, ui: &mut Ui<'_, Msg>) {
        self.seen.borrow_mut().push((Some(window), self.count));
        ui.label(format!("count {}", self.count));
    }

    fn save_state(&self) -> Option<String> {
        Some(format!("count {}", self.count))
    }
}

fn shared(app: Probe) -> Rc<RefCell<Shared<Probe>>> {
    Rc::new(RefCell::new(Shared {
        app,
        driver: AppDriver::new(|| true),
        windows: HashMap::new(),
        opened: Vec::new(),
        closed: Vec::new(),
    }))
}

#[test]
fn an_opened_window_inherits_the_main_windows_options_but_its_own_title_and_size() {
    // Not the default in a debug build nor in a release one, so that
    // inheriting it shows in both.
    let devtools = !AppOptions::default().devtools;
    let main = AppOptions {
        title: "Main".into(),
        size: Size::new(1200.0, 800.0),
        placement: Placement::Centered,
        theme: ThemeChoice::Fixed(Theme::dark()),
        stylesheet: Some("app.css".into()),
        decorations: false,
        devtools,
        reduced_motion: true,
        min_size: Some(Size::new(720.0, 480.0)),
        window_state: Some("main.state".into()),
        ..AppOptions::default()
    };
    let request = glassmere_core::WindowRequest {
        title: "Second".into(),
        size: None,
        modal_owner: None,
    };
    let options = window_options(&main, request);
    assert_eq!(options.title, "Second");
    assert_eq!(options.size, AppOptions::default().size);
    assert_eq!(options.placement, Placement::System);
    // One file holds one window: the main one.
    assert_eq!(options.window_state, None);
    let sized = window_options(
        &main,
        glassmere_core::WindowRequest {
            size: Some(Size::new(300.0, 200.0)),
            ..glassmere_core::WindowRequest::default()
        },
    );
    assert_eq!(sized.size, Size::new(300.0, 200.0));
    assert_eq!(sized.window_state, None);
    let owned = window_options(
        &main,
        glassmere_core::WindowRequest {
            modal_owner: Some(MAIN),
            ..glassmere_core::WindowRequest::default()
        },
    );
    assert_eq!(owned.placement, Placement::WithOwner);
    assert_eq!(options.theme, main.theme);
    assert_eq!(options.stylesheet, main.stylesheet);
    assert!(!options.decorations && options.reduced_motion);
    assert_eq!(options.devtools, devtools);
    assert_eq!(options.min_size, Some(Size::new(720.0, 480.0)));
    assert_eq!(AppOptions::default().min_size, None);
    assert_eq!(AppOptions::default().max_size, None);
}

#[test]
fn open_and_close_requests_reach_the_host() {
    let shared = shared(Probe::default());
    let mut host = AppHost {
        shared: shared.clone(),
    };
    let mut main = Context::new();
    shared.borrow_mut().driver.send(Msg::Open);
    shared
        .borrow_mut()
        .frame(MAIN, &mut main, SIZE, &mut MonospaceMeasurer);
    let (opened, closed) = host.take_requests();
    assert!(closed.is_empty());
    assert_eq!(opened.len(), 1);
    assert_eq!(
        (opened[0].0, opened[0].1.title.as_str()),
        (AppWindow(1), "Second")
    );

    shared.borrow_mut().driver.send(Msg::Close);
    shared
        .borrow_mut()
        .frame(MAIN, &mut main, SIZE, &mut MonospaceMeasurer);
    assert_eq!(host.take_requests().1, vec![AppWindow(1)]);
    assert!(host.take_requests().0.is_empty());
}

#[test]
fn a_window_closed_from_outside_is_reported_and_its_answer_reaches_the_host() {
    let shared = shared(Probe::default());
    let mut host = AppHost {
        shared: shared.clone(),
    };
    let mut main = Context::new();
    shared
        .borrow_mut()
        .frame(MAIN, &mut main, SIZE, &mut MonospaceMeasurer);
    let second = AppWindow(1);
    host.open_view(second);

    // The app closed it itself: nothing to report.
    host.closed(second, true);
    assert!(shared.borrow().app.gone.is_empty());
    assert!(host.take_requests().0.is_empty());

    // The user closed it: the app answers, and every view is due.
    host.open_view(second);
    host.closed(second, false);
    assert_eq!(shared.borrow().app.gone, [second]);
    assert_eq!(host.take_requests().0.len(), 1);
    assert_eq!(host.due(), vec![MAIN]);
}

#[test]
fn a_message_from_a_second_window_is_seen_by_the_first_windows_next_view() {
    let shared = shared(Probe::default());
    let seen = shared.borrow().app.seen.clone();
    let second = AppWindow(1);
    let (mut main, mut other) = (Context::new(), Context::new());
    shared
        .borrow_mut()
        .frame(MAIN, &mut main, SIZE, &mut MonospaceMeasurer);
    shared
        .borrow_mut()
        .frame(second, &mut other, SIZE, &mut MonospaceMeasurer);
    assert_eq!(*seen.borrow(), vec![(None, 0), (Some(second), 0)]);

    // The message arrives in the second window's batch and changes the state.
    shared.borrow_mut().driver.send(Msg::Bump);
    let stats = shared
        .borrow_mut()
        .frame(second, &mut other, SIZE, &mut MonospaceMeasurer);
    assert_eq!((stats.declared, stats.messages), (true, 1));
    assert!(shared.borrow().windows[&MAIN].invalidated());

    // The first window's frame declares, and its view sees the count.
    let stats = shared
        .borrow_mut()
        .frame(MAIN, &mut main, SIZE, &mut MonospaceMeasurer);
    assert_eq!((stats.declared, stats.messages), (true, 0));
    assert_eq!(seen.borrow().last(), Some(&(None, 1)));
    assert!(!shared.borrow().windows[&MAIN].invalidated());
}

#[test]
fn a_window_without_a_batch_declares_only_when_due() {
    let shared = shared(Probe::default());
    let mut main = Context::new();
    shared
        .borrow_mut()
        .frame(MAIN, &mut main, SIZE, &mut MonospaceMeasurer);
    let stats = shared
        .borrow_mut()
        .frame(MAIN, &mut main, SIZE, &mut MonospaceMeasurer);
    assert!(!stats.declared, "nothing changed, so no declaration");
}

#[test]
fn only_the_main_window_saves_the_application_state() {
    let shared = shared(Probe {
        count: 4,
        ..Probe::default()
    });
    assert!(
        WindowView {
            shared: shared.clone(),
            window: MAIN,
        }
        .saves_state()
    );
    assert!(
        !WindowView {
            shared: shared.clone(),
            window: AppWindow(1),
        }
        .saves_state()
    );
    assert_eq!(shared.borrow().app.save_state().as_deref(), Some("count 4"));
}

#[test]
fn a_close_the_app_vetoes_keeps_the_window_and_its_answer_reaches_the_host() {
    let shared = shared(Probe {
        keep: true,
        ..Probe::default()
    });
    let mut host = AppHost {
        shared: shared.clone(),
    };
    let mut main = Context::new();
    shared
        .borrow_mut()
        .frame(MAIN, &mut main, SIZE, &mut MonospaceMeasurer);
    let second = AppWindow(1);
    host.open_view(second);

    assert!(!host.close_requested(MAIN));
    assert!(!host.close_requested(second));
    assert_eq!(shared.borrow().app.asked, [None, Some(second)]);
    // What the app did in answer is carried out, and every view is due.
    assert_eq!(host.take_requests().0.len(), 2);
    let due = host.due();
    assert!(due.contains(&MAIN) && due.contains(&second));

    shared.borrow_mut().app.keep = false;
    assert!(host.close_requested(MAIN));
}

#[test]
fn a_close_update_asked_for_is_not_asked_about_but_closes_the_window() {
    let shared = shared(Probe {
        keep: true,
        ..Probe::default()
    });
    let mut host = AppHost {
        shared: shared.clone(),
    };
    let mut main = Context::new();
    shared.borrow_mut().driver.send(Msg::Quit);
    shared
        .borrow_mut()
        .frame(MAIN, &mut main, SIZE, &mut MonospaceMeasurer);
    // The window command reaches the window's context, and the host's ask is
    // answered without the app.
    assert_eq!(main.take_window_commands(), [WindowCommand::Close]);
    assert!(host.close_requested(MAIN));
    assert!(shared.borrow().app.asked.is_empty());

    // `close_window` never asks: the host closes the main window on the request.
    shared.borrow_mut().driver.send(Msg::CloseMain);
    shared
        .borrow_mut()
        .frame(MAIN, &mut main, SIZE, &mut MonospaceMeasurer);
    assert_eq!(host.take_requests().1, vec![MAIN]);
    assert!(shared.borrow().app.asked.is_empty());
}

#[test]
fn the_host_forwards_the_end_of_the_event_loop_to_the_app() {
    let shared = shared(Probe::default());
    let mut host = AppHost {
        shared: shared.clone(),
    };
    // An app whose first frame never ran was not started, and is not told.
    host.exiting();
    assert_eq!(shared.borrow().app.exited, 0);
    shared
        .borrow_mut()
        .frame(MAIN, &mut Context::new(), SIZE, &mut MonospaceMeasurer);
    host.exiting();
    assert_eq!(shared.borrow().app.exited, 1);
}

#[test]
fn only_the_main_windows_failure_ends_the_application() {
    let mut run_error = None;
    let failed = RunError::Graphics("a second window".into());
    assert!(!ends_application(&mut run_error, WindowKey(2), failed));
    assert!(
        run_error.is_none(),
        "another window's error is not the run's"
    );

    let failed = RunError::Graphics("the main window".into());
    assert!(ends_application(&mut run_error, MAIN_KEY, failed));
    assert!(matches!(run_error, Some(RunError::Graphics(text)) if text == "the main window"));
}

#[test]
fn a_window_opened_and_closed_before_the_host_saw_it_is_not_opened() {
    let shared = shared(Probe::default());
    let mut host = AppHost {
        shared: shared.clone(),
    };
    let mut main = Context::new();
    shared.borrow_mut().driver.send(Msg::Open);
    shared.borrow_mut().driver.send(Msg::Close);
    shared
        .borrow_mut()
        .frame(MAIN, &mut main, SIZE, &mut MonospaceMeasurer);
    // The host applies closes before opens, so an open left here would stay.
    assert!(host.take_requests().0.is_empty());
}

#[test]
fn a_redraw_that_is_withheld_leaves_no_wake_up_in_the_past() {
    let now = std::time::Instant::now();
    let due = now - std::time::Duration::from_secs(1);
    // A timer is due and the frame that would clear it has not been given.
    assert!(wake_deadline(Some(due), Some(now)).is_some_and(|at| at > now));
    // Without a timer the redraw is still waited for, so `update` runs.
    assert!(wake_deadline(None, Some(now)).is_some_and(|at| at > now));
    assert_eq!(wake_deadline(Some(due), None), Some(due));
}

#[test]
fn a_closed_owner_takes_the_dialogs_of_its_dialogs_with_it() {
    let (owner, dialog, nested) = (WindowKey(2), WindowKey(3), WindowKey(4));
    let mut windows = HashMap::from([(MAIN_KEY, ()), (dialog, ()), (nested, ())]);
    let mut modals = HashMap::from([(dialog, owner), (nested, dialog)]);
    close_orphans(&mut windows, &mut modals);
    assert_eq!(windows.keys().collect::<Vec<_>>(), [&MAIN_KEY]);
    assert!(modals.is_empty());
}

#[test]
fn an_empty_app_id_names_nothing_for_notifications() {
    let options = |app_id: Option<&str>| AppOptions {
        title: "Notes".into(),
        app_id: app_id.map(str::to_owned),
        ..AppOptions::default()
    };
    assert_eq!(options(Some("notes")).notification_name(), Some("Notes"));
    assert_eq!(options(None).notification_name(), None);
    assert_eq!(options(Some("")).notification_name(), None);
}
