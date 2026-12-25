//! Where an effect goes when an app has several windows, and what queues.
use glassmere_core::{
    App, AppDriver, Button, Clip, Command, Context, Effects, Event, FileRequest, MonospaceMeasurer,
    Pacing, Shortcut, Style, Toast, Ui, WindowCommand, WindowId, WindowRequest,
};
use glassmere_scene::{Point, Size};
use std::path::PathBuf;

const ROOT: Size = Size::new(400.0, 300.0);
const MAIN: WindowId = WindowId::MAIN;
const SECOND: WindowId = WindowId(1);
/// A window that is never opened, or that closed.
const GONE: WindowId = WindowId(9);

#[derive(Clone)]
enum Win {
    /// The button of a window: a toast, a window command and a focus request.
    Go,
    /// A focus request from a button that cannot take focus itself.
    Ask,
    /// A toast raised by a message that came from nowhere in particular.
    Plain,
    /// A toast aimed at a window.
    Aim(WindowId),
    /// A command aimed at a window.
    Command(WindowId),
    /// A paste, a file dialog, a focus request and a close, all aimed at a window.
    AimEverything(WindowId),
    TwoPastes,
    TwoDialogs,
    Pasted(&'static str),
    Chosen(&'static str),
    /// Moves the "save" command to Ctrl+K.
    Rebind,
    Saved,
    /// Opens a window, whose id is then `SECOND`.
    Open,
    /// Opens a window and closes it again before the host has seen it.
    OpenAndClose,
}

#[derive(Default)]
struct Wins {
    log: Vec<&'static str>,
    /// Whether `close_requested` keeps the window, and the windows it was asked about.
    keep: bool,
    asked: Vec<Option<WindowId>>,
}

impl App for Wins {
    type Message = Win;

    fn update(&mut self, message: Win, effects: &mut Effects<'_, Win>) {
        match message {
            Win::Go => {
                effects.toast(Toast::new("from input"));
                effects.window_command(WindowCommand::Minimize);
                effects.request_focus("go");
            }
            Win::Ask => effects.request_focus("go"),
            Win::Plain => effects.toast(Toast::new("plain")),
            Win::Aim(window) => {
                effects.in_window(window).toast(Toast::new("aimed"));
            }
            Win::Command(window) => {
                effects
                    .in_window(window)
                    .window_command(WindowCommand::Close);
            }
            Win::AimEverything(window) => {
                let aimed = effects.in_window(window);
                aimed.paste(|_| Win::Pasted("pasted"));
                aimed.choose_files(FileRequest::default(), |_| Win::Chosen("chosen"));
                aimed.request_focus("go");
                aimed.window_command(WindowCommand::Close);
            }
            Win::TwoPastes => {
                effects.paste(|_| Win::Pasted("first"));
                effects.paste(|_| Win::Pasted("second"));
            }
            Win::TwoDialogs => {
                let one = FileRequest {
                    title: "one".into(),
                    ..FileRequest::default()
                };
                let two = FileRequest {
                    title: "two".into(),
                    ..FileRequest::default()
                };
                effects.choose_files(one, |_| Win::Chosen("first"));
                effects.choose_files(two, |_| Win::Chosen("second"));
            }
            Win::Pasted(name) | Win::Chosen(name) => self.log.push(name),
            Win::Rebind => effects.set_binding("save", Some(Shortcut::primary('k'))),
            Win::Saved => self.log.push("saved"),
            Win::Open => {
                effects.open_window(WindowRequest::default());
            }
            Win::OpenAndClose => {
                let window = effects.open_window(WindowRequest::default());
                effects.close_window(window);
            }
        }
    }

    fn close_requested(&mut self, window: Option<WindowId>, _: &mut Effects<'_, Win>) -> bool {
        self.asked.push(window);
        !self.keep
    }

    fn view(&self, ui: &mut Ui<'_, Win>) {
        ui.keyed("go", |ui| ui.button(Button::new("go").on_click(Win::Go)));
        let save = Command::with_id("save", "Save", Some(Shortcut::primary('s')));
        ui.command_button(&save, Win::Saved);
        // Taking focus away from what it clicked, it cannot be what focuses "go".
        ui.keyed("ask", |ui| {
            ui.button(
                Button::new("ask")
                    .style(Style {
                        focusable: false,
                        ..Style::button()
                    })
                    .on_click(Win::Ask),
            )
        });
    }
}

struct Rig {
    app: Wins,
    driver: AppDriver<Win>,
    windows: Vec<(WindowId, Context, Pacing)>,
}

impl Rig {
    fn new() -> Self {
        let mut rig = Self {
            app: Wins::default(),
            driver: AppDriver::new(|| true),
            windows: vec![
                (MAIN, Context::new(), Pacing::default()),
                (SECOND, Context::new(), Pacing::default()),
            ],
        };
        rig.frame(MAIN);
        rig.frame(SECOND);
        rig
    }

    fn context(&mut self, window: WindowId) -> &mut Context {
        &mut self.windows.iter_mut().find(|w| w.0 == window).unwrap().1
    }

    /// One window's batch and declaration, as a host runs them.
    fn frame(&mut self, window: WindowId) {
        let index = self.windows.iter().position(|w| w.0 == window).unwrap();
        let context = &mut self.windows[index].1;
        let (messages, dirty) = self.driver.batch_in(window, &mut self.app, context);
        if dirty {
            for (_, _, pacing) in &mut self.windows {
                pacing.invalidate();
            }
        }
        let (_, context, pacing) = &mut self.windows[index];
        let view = (window != MAIN).then_some(window);
        self.driver.declare(
            &self.app,
            context,
            ROOT,
            &mut MonospaceMeasurer,
            view,
            pacing,
            messages,
        );
    }

    fn click(&mut self, window: WindowId, key: &str) {
        let context = self.context(window);
        let bounds = context.node(context.find(&[key]).unwrap()).unwrap().bounds;
        context.event(Event::pointer_moved(Point {
            x: bounds.x + bounds.width / 2.0,
            y: bounds.y + bounds.height / 2.0,
        }));
        context.event(Event::pointer_down());
        context.event(Event::pointer_up());
    }

    fn toasts(&mut self, window: WindowId) -> Vec<String> {
        self.context(window)
            .toasts()
            .map(|(_, toast)| toast.text.clone())
            .collect()
    }
}

#[test]
fn an_effect_goes_to_the_window_whose_input_sent_the_message() {
    let mut rig = Rig::new();
    rig.click(SECOND, "go");
    rig.frame(SECOND);
    assert_eq!(rig.toasts(SECOND), ["from input"]);
    assert!(rig.toasts(MAIN).is_empty());
    assert_eq!(
        rig.context(SECOND).take_window_commands(),
        [WindowCommand::Minimize]
    );
    rig.frame(MAIN);
    assert!(rig.toasts(MAIN).is_empty());
    assert!(rig.context(MAIN).take_window_commands().is_empty());
}

#[test]
fn an_effect_of_a_sent_message_goes_to_the_main_window_whoever_redraws_first() {
    let mut rig = Rig::new();
    rig.driver.send(Win::Plain);
    rig.frame(SECOND);
    assert!(rig.toasts(SECOND).is_empty());
    assert_eq!(rig.driver.awaiting(), [MAIN]);
    rig.frame(MAIN);
    assert_eq!(rig.toasts(MAIN), ["plain"]);
    assert!(rig.toasts(SECOND).is_empty());
}

#[test]
fn a_focus_request_reaches_only_the_window_that_asked() {
    let mut rig = Rig::new();
    rig.click(SECOND, "ask");
    assert_eq!(rig.context(SECOND).focused(), None);
    rig.frame(SECOND);
    let go = rig.context(SECOND).find(&["go"]);
    assert!(go.is_some());
    assert_eq!(rig.context(SECOND).focused(), go);
    // The main window has a "go" of its own, which it did not ask to focus.
    rig.frame(MAIN);
    assert_eq!(rig.context(MAIN).focused(), None);
}

#[test]
fn in_window_aims_an_effect_at_one_window() {
    let mut rig = Rig::new();
    rig.driver.send(Win::Aim(SECOND));
    rig.driver.send(Win::Command(SECOND));
    rig.frame(MAIN);
    assert!(rig.toasts(MAIN).is_empty());
    assert!(rig.context(MAIN).take_window_commands().is_empty());
    assert_eq!(rig.driver.awaiting(), [SECOND]);
    rig.frame(SECOND);
    assert_eq!(rig.toasts(SECOND), ["aimed"]);
    assert_eq!(
        rig.context(SECOND).take_window_commands(),
        [WindowCommand::Close]
    );
    assert!(rig.driver.awaiting().is_empty());
}

#[test]
fn a_close_the_app_vetoes_keeps_the_window() {
    let mut rig = Rig::new();
    rig.app.keep = true;
    assert!(!rig.driver.close_requested(&mut rig.app, MAIN));
    assert!(!rig.driver.close_requested(&mut rig.app, SECOND));
    assert_eq!(rig.app.asked, [None, Some(SECOND)]);
    rig.app.keep = false;
    assert!(rig.driver.close_requested(&mut rig.app, SECOND));
}

#[test]
fn a_close_the_app_asked_for_is_not_asked_about() {
    let mut rig = Rig::new();
    rig.app.keep = true;
    for window in [MAIN, SECOND] {
        rig.driver.send(Win::Command(window));
        rig.frame(MAIN);
        rig.frame(SECOND);
        assert!(rig.driver.close_requested(&mut rig.app, window));
    }
    assert!(rig.app.asked.is_empty());
    // It was the app's own close, once: the next one from outside is asked.
    assert!(!rig.driver.close_requested(&mut rig.app, SECOND));
    assert_eq!(rig.app.asked, [Some(SECOND)]);
}

#[test]
fn nothing_aimed_at_a_window_that_closed_is_kept_to_ask_for_it_or_to_answer_it() {
    let mut rig = Rig::new();
    rig.driver.send(Win::AimEverything(GONE));
    rig.driver.send(Win::Aim(GONE));
    rig.frame(MAIN);
    assert_eq!(rig.driver.awaiting(), [GONE]);
    rig.driver.window_closed(&mut rig.app, GONE);
    assert!(rig.driver.awaiting().is_empty());
    // Its close was the app's own, once, and it went with the window: the
    // next one from outside is asked.
    rig.app.keep = true;
    assert!(!rig.driver.close_requested(&mut rig.app, GONE));
    assert_eq!(rig.app.asked, [Some(GONE)]);
    // A window that comes by the same name hears none of the answers the
    // closed one was waiting for.
    rig.windows.push((GONE, Context::new(), Pacing::default()));
    rig.context(GONE).set_clip(Clip::default());
    rig.context(GONE).set_chosen_files(vec![PathBuf::from("a")]);
    rig.frame(GONE);
    assert!(rig.app.log.is_empty(), "{:?}", rig.app.log);
    assert_eq!(rig.context(GONE).focused(), None);
    assert!(rig.context(GONE).take_window_commands().is_empty());
    assert!(rig.context(GONE).take_file_request().is_none());
    assert!(!rig.context(GONE).take_paste_request());
}

#[test]
fn two_pastes_in_one_batch_both_arrive_in_order() {
    let mut rig = Rig::new();
    rig.driver.send(Win::TwoPastes);
    rig.frame(MAIN);
    assert!(rig.context(MAIN).take_paste_request());
    rig.context(MAIN).set_clip(Clip::default());
    rig.frame(MAIN);
    assert_eq!(rig.app.log, ["first", "second"]);
}

#[test]
fn two_file_dialogs_in_one_batch_are_put_up_one_after_the_other() {
    let mut rig = Rig::new();
    rig.driver.send(Win::TwoDialogs);
    rig.frame(MAIN);
    let first = rig.context(MAIN).take_file_request().unwrap();
    assert_eq!(first.title, "one");
    assert!(rig.context(MAIN).take_file_request().is_none());
    rig.context(MAIN).set_chosen_files(vec![PathBuf::from("a")]);
    rig.frame(MAIN);
    assert_eq!(rig.app.log, ["first"]);
    let second = rig.context(MAIN).take_file_request().unwrap();
    assert_eq!(second.title, "two");
    rig.context(MAIN).set_chosen_files(Vec::new());
    rig.frame(MAIN);
    assert_eq!(rig.app.log, ["first", "second"]);
}

#[test]
fn a_binding_reaches_every_window_as_the_theme_does() {
    let mut rig = Rig::new();
    rig.driver.send(Win::Rebind);
    rig.frame(MAIN);
    rig.frame(SECOND);
    // And a window opened afterwards.
    rig.windows.push((GONE, Context::new(), Pacing::default()));
    rig.frame(GONE);
    for window in [SECOND, GONE] {
        rig.context(window)
            .event(Event::Shortcut(Shortcut::primary('k')));
        rig.frame(window);
    }
    assert_eq!(rig.app.log, ["saved", "saved"]);
}

#[test]
fn what_is_aimed_at_a_window_after_it_closed_is_dropped_too() {
    let mut rig = Rig::new();
    rig.driver.send(Win::Open);
    rig.frame(MAIN);
    let _ = rig.driver.take_windows();
    // While it is open, what is aimed at it waits for its frame.
    rig.driver.send(Win::Aim(SECOND));
    rig.frame(MAIN);
    let _ = rig.driver.take_windows();
    assert_eq!(rig.driver.awaiting(), [SECOND]);
    rig.driver.window_closed(&mut rig.app, SECOND);
    rig.driver.send(Win::AimEverything(SECOND));
    rig.driver.send(Win::Aim(SECOND));
    rig.frame(MAIN);
    let _ = rig.driver.take_windows();
    assert!(rig.driver.awaiting().is_empty());
}

#[test]
fn a_window_closed_before_the_host_opened_it_is_not_opened() {
    let mut rig = Rig::new();
    rig.driver.send(Win::OpenAndClose);
    rig.frame(MAIN);
    let (opened, _) = rig.driver.take_windows();
    assert!(opened.is_empty(), "{opened:?}");
}
