#![expect(
    clippy::let_underscore_must_use,
    reason = "a test ignores a send that fails only when the receiver is gone"
)]
use glassmere_core::{
    Action, App, Button, Component, Date, Easing, Effects, Event, Key, Label, MessageSender,
    NumberOptions, Style, TextEdit, TextInput, Transition, Ui,
};
use glassmere_scene::{Color, Size};
use glassmere_testing::Harness;
use glassmere_widgets::UiWidgets;
use std::cell::Cell;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Increase,
    Named(&'static str),
    Inner(Inner),
    Text(String),
    Submit,
    Toggle(bool),
    Value(f64),
}

#[derive(Clone, Debug, PartialEq)]
enum Inner {
    Hit,
}

/// Records every message and counts its declarations.
#[derive(Default)]
struct Log {
    count: i32,
    messages: Vec<Msg>,
    views: Cell<usize>,
    text: String,
    checked: bool,
    value: f64,
}

impl App for Log {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match &message {
            Msg::Increase => self.count += 1,
            Msg::Text(text) => self.text.clone_from(text),
            Msg::Toggle(checked) => self.checked = *checked,
            Msg::Value(value) => self.value = *value,
            _ => {}
        }
        self.messages.push(message);
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        self.views.set(self.views.get() + 1);
        ui.label(format!("Count {}", self.count));
        ui.button(Button::new("Increase").on_click(Msg::Increase));
        ui.button(Button::new("First").on_click(Msg::Named("first")));
        ui.button(Button::new("Second").on_click(Msg::Named("second")));
        ui.memo(&(), Style::default(), |ui| {
            ui.button(Button::new("Remembered").on_click(Msg::Named("remembered")));
        });
        ui.map(Msg::Inner, |ui| {
            ui.button(Button::new("Inner").on_click(Inner::Hit));
        });
        ui.text_input(
            TextInput::new("Name").on_submit(Msg::Submit),
            &self.text,
            Msg::Text,
        );
        ui.checkbox("Agree", self.checked, Msg::Toggle);
        ui.slider("Level", self.value, 0.0..=10.0, 0.5, Msg::Value);
    }
}

fn harness() -> Harness<Log> {
    Harness::app(Size::new(400.0, 900.0), Log::default())
}

#[test]
fn a_label_above_a_button_shows_the_click_after_one_declaration() {
    let mut harness = harness();
    let views = harness.state().views.get();
    let stats = harness.click(harness.by_label("Increase"));
    assert_eq!((stats.messages, stats.declared), (1, true));
    assert_eq!(harness.state().views.get(), views + 1);
    harness.by_label("Count 1");
}

#[test]
fn messages_keep_the_order_of_their_input_and_the_batch_declares_once() {
    let mut harness = harness();
    let (first, second) = (harness.by_label("First"), harness.by_label("Second"));
    let views = harness.state().views.get();
    harness.send(Msg::Named("sent"));
    let views = views + 1;
    assert_eq!(harness.state().views.get(), views);
    harness.action(second, Action::Activate);
    harness.action(first, Action::Activate);
    let stats = harness.run();
    assert_eq!((stats.messages, stats.declared), (2, true));
    assert_eq!(harness.state().views.get(), views + 1);
    assert_eq!(
        harness.state().messages,
        [
            Msg::Named("sent"),
            Msg::Named("second"),
            Msg::Named("first")
        ]
    );
}

#[test]
fn a_batch_without_input_or_messages_does_not_declare() {
    let mut harness = harness();
    let views = harness.state().views.get();
    let stats = harness.run();
    assert_eq!((stats.messages, stats.declared), (0, false));
    // A hover over a button nobody asked about only repaints.
    let stats = harness.hover(harness.by_label("First"));
    assert!(!stats.declared);
    assert_eq!(harness.state().views.get(), views);
}

#[test]
fn a_skipped_memo_still_sends_from_its_widgets() {
    let mut harness = harness();
    let stats = harness.click(harness.by_label("Remembered"));
    assert_eq!(stats.messages, 1);
    assert_eq!(stats.skipped, 1);
    assert_eq!(harness.state().messages, [Msg::Named("remembered")]);
    harness.click(harness.by_label("Remembered"));
    assert_eq!(harness.state().messages.len(), 2);
}

#[test]
fn a_mapped_view_sends_through_its_function() {
    let mut harness = harness();
    harness.click(harness.by_label("Inner"));
    assert_eq!(harness.state().messages, [Msg::Inner(Inner::Hit)]);
}

#[test]
fn a_text_input_sends_its_edits_and_enter() {
    let mut harness = harness();
    harness.focus(harness.by_label("Name"));
    harness.type_text("Ada");
    assert_eq!(harness.state().text, "Ada");
    harness.press(Key::Enter);
    assert_eq!(harness.state().messages.last(), Some(&Msg::Submit));
    harness.event(Event::Text(TextEdit::Insert("!".into())));
    harness.run();
    assert_eq!(harness.state().text, "Ada!");
}

#[test]
fn a_checkbox_sends_the_state_it_toggles_to() {
    let mut harness = harness();
    harness.click(harness.by_label("Agree"));
    harness.click(harness.by_label("Agree"));
    assert_eq!(
        harness.state().messages,
        [Msg::Toggle(true), Msg::Toggle(false)]
    );
}

#[test]
fn a_slider_sends_a_snapped_value() {
    let mut harness = harness();
    let slider = harness.by_label("Level");
    harness.action(slider, Action::SetNumber(3.3));
    harness.run();
    assert_eq!(harness.state().value, 3.5);
    harness.action(slider, Action::Increment);
    harness.run();
    assert_eq!(harness.state().value, 4.0);
}

#[derive(Clone, Debug, PartialEq)]
enum Pipe {
    Start,
    Target,
    Spawned(String),
    Sent(String),
}

/// Starts a job in `update` and opens a channel in `init`, then records what
/// arrives.
#[derive(Default)]
struct Pipes {
    sender: Option<MessageSender<String>>,
    /// Told by the job once it has sent, so a test can wait for that without
    /// running the batch that drains it.
    sent: Option<Sender<()>>,
    messages: Vec<Pipe>,
}

impl App for Pipes {
    type Message = Pipe;

    fn init(&mut self, effects: &mut Effects<'_, Pipe>) {
        self.sender = Some(effects.channel(4, Pipe::Sent));
    }

    fn update(&mut self, message: Pipe, effects: &mut Effects<'_, Pipe>) {
        if message == Pipe::Start {
            let sent = self.sent.clone();
            let _ = effects.spawn(
                "job",
                move |sender| {
                    let _ = sender.send("spawned".to_owned());
                    if let Some(sent) = sent {
                        let _ = sent.send(());
                    }
                },
                Pipe::Spawned,
            );
        }
        self.messages.push(message);
    }

    fn view(&self, ui: &mut Ui<'_, Pipe>) {
        ui.button(Button::new("Start").on_click(Pipe::Start));
        ui.button(Button::new("Target").on_click(Pipe::Target));
    }
}

#[test]
fn spawned_and_channel_messages_arrive_after_the_input_of_their_batch() {
    let (sent, job_sent) = channel();
    let pipes = Pipes {
        sent: Some(sent),
        ..Pipes::default()
    };
    let mut harness = Harness::app(Size::new(400.0, 300.0), pipes);
    harness.click(harness.by_label("Start"));
    // The job's result is only drained by the next batch, never the one that
    // started it, so this is the same whether or not the job has finished.
    assert_eq!(harness.state().messages, [Pipe::Start]);
    job_sent
        .recv_timeout(Duration::from_secs(10))
        .expect("the job ran");
    let sender = harness.state().sender.as_ref().expect("opened in init");
    sender.try_send("channel".to_owned()).expect("room");
    harness.click(harness.by_label("Target"));
    // One batch: the input first, then the spawned job's result, then the
    // channel's value. `AppDriver::batch` drains workers before channels.
    assert_eq!(
        harness.state().messages,
        [
            Pipe::Start,
            Pipe::Target,
            Pipe::Spawned("spawned".to_owned()),
            Pipe::Sent("channel".to_owned()),
        ]
    );
}

#[derive(Clone, Debug, PartialEq)]
enum Loader {
    Load,
    Loaded(String),
}

/// A component whose `update` asks for a channel, and whose result comes
/// back through `Effects::map` as the parent's message.
#[derive(Default)]
struct Fetch {
    loaded: Option<String>,
}

impl Component for Fetch {
    type Message = Loader;

    fn update(&mut self, message: Loader, effects: &mut Effects<'_, Loader>) {
        match message {
            Loader::Load => {
                let sender = effects.channel(1, Loader::Loaded);
                sender.try_send("data".to_owned()).expect("room");
            }
            Loader::Loaded(text) => self.loaded = Some(text),
        }
    }

    fn view(&self, ui: &mut Ui<'_, Loader>) {
        ui.button(Button::new("Load").on_click(Loader::Load));
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Page {
    Fetch(Loader),
}

#[derive(Default)]
struct Parent {
    fetch: Fetch,
    received: Vec<Page>,
}

impl App for Parent {
    type Message = Page;

    fn update(&mut self, message: Page, effects: &mut Effects<'_, Page>) {
        self.received.push(message.clone());
        match message {
            Page::Fetch(message) => self.fetch.update(message, &mut effects.map(Page::Fetch)),
        }
    }

    fn view(&self, ui: &mut Ui<'_, Page>) {
        ui.component(Style::default(), &self.fetch, Page::Fetch);
    }
}

#[test]
fn a_component_effect_result_reaches_the_parent_as_the_parent_message() {
    let mut harness = Harness::app(Size::new(400.0, 300.0), Parent::default());
    harness.click(harness.by_label("Load"));
    assert_eq!(harness.state().received, [Page::Fetch(Loader::Load)]);
    harness.run();
    assert_eq!(
        harness.state().received,
        [
            Page::Fetch(Loader::Load),
            Page::Fetch(Loader::Loaded("data".to_owned())),
        ]
    );
    assert_eq!(harness.state().fetch.loaded.as_deref(), Some("data"));
}

#[derive(Clone, Debug, PartialEq)]
enum Hop {
    Go,
    Job(u32),
    Heard(String),
}

/// Starts a job whose result starts the next job, three in all, and opens a
/// channel.
#[derive(Default)]
struct Relay {
    sender: Option<MessageSender<String>>,
    heard: Vec<Hop>,
}

impl App for Relay {
    type Message = Hop;

    fn init(&mut self, effects: &mut Effects<'_, Hop>) {
        self.sender = Some(effects.channel(4, Hop::Heard));
    }

    fn update(&mut self, message: Hop, effects: &mut Effects<'_, Hop>) {
        let next = match &message {
            Hop::Go => Some(1),
            Hop::Job(done) if *done < 3 => Some(done + 1),
            _ => None,
        };
        if let Some(number) = next {
            let _ = effects.spawn(
                format!("hop-{number}"),
                move |out| {
                    let _ = out.send(number);
                },
                Hop::Job,
            );
        }
        self.heard.push(message);
    }

    fn view(&self, ui: &mut Ui<'_, Hop>) {
        ui.button(Button::new("Go").on_click(Hop::Go));
    }
}

#[test]
fn settle_waits_for_jobs_that_start_jobs_and_for_what_a_channel_holds() {
    let mut harness = Harness::app(Size::new(400.0, 300.0), Relay::default());
    harness.click(harness.by_label("Go"));
    let sender = harness.state().sender.as_ref().expect("opened in init");
    sender.try_send("hello".to_owned()).expect("room");
    harness.settle();
    let heard = &harness.state().heard;
    assert_eq!(heard.first(), Some(&Hop::Go));
    assert!(heard.contains(&Hop::Heard("hello".to_owned())));
    // Which of the channel's value and the first job's result comes first
    // depends on when the job ran; the jobs come in their order.
    let jobs: Vec<_> = heard
        .iter()
        .filter(|hop| matches!(hop, Hop::Job(_)))
        .collect();
    assert_eq!(jobs, [&Hop::Job(1), &Hop::Job(2), &Hop::Job(3)]);
}

#[derive(Clone)]
struct Toggle;

#[derive(Default)]
struct Fade {
    blue: bool,
}

impl App for Fade {
    type Message = Toggle;

    fn update(&mut self, _: Toggle, _: &mut Effects<'_, Toggle>) {
        self.blue = !self.blue;
    }

    fn view(&self, ui: &mut Ui<'_, Toggle>) {
        let color = if self.blue {
            Color(0, 0, 200, 255)
        } else {
            Color(200, 0, 0, 255)
        };
        ui.label(
            Label::new("x").style(
                Style::default()
                    .background(color)
                    .transition(Transition::new(100).easing(Easing::Linear)),
            ),
        );
    }
}

#[test]
fn settle_takes_an_animation_to_its_end_on_the_harness_clock() {
    let mut harness = Harness::app(Size::new(200.0, 100.0), Fade::default());
    harness.send(Toggle);
    assert!(harness.context().animating());
    assert!(!harness.snapshot_scene().contains("#0000c8"));
    harness.settle();
    assert!(!harness.context().animating());
    assert!(harness.snapshot_scene().contains("#0000c8"));
    assert!(harness.context().now() >= Duration::from_millis(100));
}

/// Asks for another frame every time it declares.
struct Spinner;

impl App for Spinner {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Effects<'_, ()>) {}

    fn view(&self, ui: &mut Ui<'_, ()>) {
        ui.request_redraw();
    }
}

#[test]
#[should_panic(expected = "still animating after 1000 frames")]
fn settle_names_what_it_gave_up_on() {
    Harness::app(Size::new(200.0, 100.0), Spinner).settle();
}

/// A combo box in an app whose messages leave the view as it is.
struct Picker;

impl App for Picker {
    type Message = usize;

    fn update(&mut self, _: usize, _: &mut Effects<'_, usize>) {}

    fn view(&self, ui: &mut Ui<'_, usize>) {
        ui.combo_box("choose", 0, &["one", "two"], |index| index);
    }

    fn view_state(&self) -> Option<u64> {
        Some(0)
    }
}

#[test]
fn picking_what_is_chosen_closes_the_list_of_a_view_that_is_not_run_for_messages() {
    let mut harness = Harness::app(Size::new(300.0, 300.0), Picker);
    harness.click(harness.by_label("choose"));
    assert!(harness.query_label("two").is_some(), "the list is open");
    harness.press(Key::Enter);
    assert!(harness.query_label("two").is_none(), "the list is closed");
}

/// A calendar in an app that sends nothing for turning it.
struct Month;

impl App for Month {
    type Message = Date;

    fn update(&mut self, _: Date, _: &mut Effects<'_, Date>) {}

    fn view(&self, ui: &mut Ui<'_, Date>) {
        ui.calendar("month", Date::new(2026, 9, 21), |day| day);
    }

    fn view_state(&self) -> Option<u64> {
        Some(0)
    }
}

#[test]
fn a_calendar_turns_in_a_view_that_is_not_run_for_messages() {
    let mut harness = Harness::app(Size::new(400.0, 400.0), Month);
    harness.click(harness.by_label("Next month"));
    assert!(harness.query_label("October 2026").is_some());
}

/// A slider and a number field whose app keeps their values whatever is
/// asked, under a memo or with a view that messages leave as it is.
struct Fixed {
    memo: bool,
}

impl App for Fixed {
    type Message = f64;

    fn update(&mut self, _: f64, _: &mut Effects<'_, f64>) {}

    fn view(&self, ui: &mut Ui<'_, f64>) {
        let controls = |ui: &mut Ui<'_, f64>| {
            ui.slider("level", 5.0, 0.0..=10.0, 1.0, |value| value);
            ui.number_input("count", 3.0, NumberOptions::default(), |value| value);
        };
        if self.memo {
            ui.memo(&0, Style::default(), controls);
        } else {
            controls(ui);
        }
    }

    fn view_state(&self) -> Option<u64> {
        (!self.memo).then_some(0)
    }
}

#[test]
fn a_value_the_app_refuses_goes_back_where_the_view_is_skipped() {
    for memo in [true, false] {
        let mut harness = Harness::app(Size::new(300.0, 100.0), Fixed { memo });
        let slider = harness.by_label("level");
        harness.focus(slider);
        harness.press(Key::End);
        let tree = harness.snapshot_accessibility();
        assert!(tree.contains("number=5.0"), "memo {memo}: {tree}");

        harness.focus(harness.by_label("count"));
        harness.type_text("7");
        harness.press(Key::Enter);
        let tree = harness.snapshot_accessibility();
        assert!(tree.contains("number=3.0"), "memo {memo}: {tree}");
    }
}
