//! Pins what the guide says the framework does: how a batch runs `update`
//! and `view`, what identifies a widget, what `Effects::spawn` delivers, and
//! what a stylesheet and a message catalog do. Each test names the chapter
//! sentence it stands behind.
#![expect(
    clippy::let_underscore_must_use,
    reason = "a test ignores a send that fails only when the receiver is gone"
)]
use glassmere::UiWidgets;
use glassmere::fluent::{FluentError, FluentMessages};
use glassmere::{
    App, Button, Context, CustomWidget, Effects, Event, EventArea, Key, Length, Messages, Role,
    Semantics, Size, Style, StyleSheet, Theme, Ui, UiEvent, WidgetBuilder,
};
use glassmere_testing::Harness;
use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// Runs batches until `done` holds, for at most ten seconds.
fn until<A: App>(ui: &mut Harness<A>, done: impl Fn(&A) -> bool) {
    let start = Instant::now();
    while !done(ui.state()) {
        assert!(start.elapsed() < Duration::from_secs(10), "timed out");
        std::thread::sleep(Duration::from_millis(5));
        ui.run();
    }
}

#[derive(Clone)]
enum Msg {
    Increase,
    Start(u32),
    Got(u32),
    Name(String),
    Same,
}

#[derive(Default)]
struct Counter {
    count: u32,
    views: Cell<u32>,
    got: Vec<u32>,
    names: Vec<String>,
    /// Jobs that are done sending, counted by the jobs themselves, so a test
    /// can wait for a result without running the batch that drains it.
    sent: Arc<AtomicU32>,
}

impl App for Counter {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Increase => self.count += 1,
            Msg::Start(query) => {
                let sent = self.sent.clone();
                effects.spawn(
                    "search",
                    move |out| {
                        if query == 1 {
                            std::thread::sleep(Duration::from_millis(150));
                        }
                        let _ = out.send_blocking(query);
                        sent.fetch_add(1, Ordering::Release);
                    },
                    Msg::Got,
                );
            }
            Msg::Got(value) => self.got.push(value),
            Msg::Name(name) => self.names.push(name),
            Msg::Same => {
                let sent = self.sent.clone();
                effects.spawn(
                    "same",
                    move |out| {
                        std::thread::sleep(Duration::from_millis(100));
                        let _ = out.send_blocking(1u32);
                        sent.fetch_add(1, Ordering::Release);
                    },
                    Msg::Got,
                );
                effects.spawn(
                    "same",
                    |out| {
                        let _ = out.send_blocking("text".to_owned());
                    },
                    Msg::Name,
                );
            }
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        self.views.set(self.views.get() + 1);
        ui.label(format!("Count: {}", self.count));
        ui.button(Button::new("Increase").on_click(Msg::Increase));
    }
}

/// Chapter 1: "A batch of ten clicks is ten calls to `update` and one call to
/// `view`", and the click is queued on its node and turned into the message
/// when the next batch begins.
#[test]
fn ten_clicks_in_one_batch_are_ten_updates_and_one_view() {
    let mut ui = Harness::app(Size::new(300.0, 200.0), Counter::default());
    assert_eq!(ui.state().views.get(), 1);
    let at = ui.center(ui.by_label("Increase"));
    for _ in 0..10 {
        ui.event(Event::pointer_moved(at));
        ui.event(Event::pointer_down());
        ui.event(Event::pointer_up());
    }
    // Nothing has run: the clicks wait on the node.
    assert_eq!(ui.state().count, 0);
    let stats = ui.run();
    assert_eq!(ui.state().count, 10);
    assert_eq!(ui.state().views.get(), 2);
    assert_eq!((stats.messages, stats.declared), (10, true));
    // The label is the only node whose text changed.
    assert_eq!(stats.created, 0);
    assert_eq!(stats.text_measures, 1);
}

/// Chapter 1: with no input the view does not run.
#[test]
fn a_batch_without_messages_does_not_declare() {
    let mut ui = Harness::app(Size::new(300.0, 200.0), Counter::default());
    let stats = ui.run();
    assert_eq!((stats.messages, stats.declared), (0, false));
    assert_eq!(ui.state().views.get(), 1);
}

/// Chapter 5: a newer job under the same key supersedes the older one, and
/// nothing the old one sends is delivered.
#[test]
fn a_newer_job_under_the_same_key_supersedes_the_older() {
    let mut ui = Harness::app(Size::new(300.0, 200.0), Counter::default());
    ui.send(Msg::Start(1));
    ui.send(Msg::Start(2));
    ui.settle();
    // The first job wakes up after 150 ms and sends; it must not arrive.
    until(&mut ui, |app| app.sent.load(Ordering::Acquire) == 2);
    ui.run();
    assert_eq!(ui.state().got, [2]);
}

/// Chapter 5: what a job sends arrives as `message(value)`, and the view runs
/// after the batch's updates. A result shares its batch with whatever else is
/// waiting, so it is not always "a batch of its own".
#[test]
fn a_result_arrives_in_the_next_batch_beside_the_input_waiting_for_it() {
    let mut ui = Harness::app(Size::new(300.0, 200.0), Counter::default());
    ui.send(Msg::Start(2));
    ui.settle();
    assert_eq!(ui.state().got, [2]);

    ui.send(Msg::Start(3));
    // Wait until both jobs have sent: the result is then in the mailbox, and
    // only the batch of the click below drains it.
    let start = Instant::now();
    while ui.state().sent.load(Ordering::Acquire) < 2 {
        assert!(start.elapsed() < Duration::from_secs(10), "timed out");
        std::thread::sleep(Duration::from_millis(1));
    }
    let before = ui.state().views.get();
    let stats = ui.click(ui.by_label("Increase"));
    assert_eq!(stats.messages, 2);
    assert_eq!((ui.state().count, ui.state().got.len()), (1, 2));
    assert_eq!(ui.state().views.get(), before + 1);
}

/// A newer job under a key supersedes the older one whatever type of value
/// each sends: the first job here would answer after 100 ms with a number, and
/// the second, under the same key, answers at once with text. Only the text
/// arrives.
#[test]
fn a_newer_job_under_the_same_key_supersedes_the_older_whatever_it_sends() {
    let mut ui = Harness::app(Size::new(300.0, 200.0), Counter::default());
    ui.send(Msg::Same);
    ui.settle();
    // The first job has answered, or would have, once it has counted itself.
    until(&mut ui, |app| app.sent.load(Ordering::Acquire) == 1);
    ui.run();
    assert_eq!(
        (ui.state().got.clone(), ui.state().names.clone()),
        (Vec::<u32>::new(), vec!["text".to_owned()])
    );
}

struct Conditional {
    first: bool,
    second: bool,
}

#[track_caller]
fn helper(ui: &mut Ui<'_, ()>, label: &str) {
    ui.button(Button::new(label));
}

impl App for Conditional {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Effects<'_, ()>) {}

    fn view(&self, ui: &mut Ui<'_, ()>) {
        if self.first {
            ui.button(Button::new("A"));
        }
        ui.button(Button::new("B"));
        if self.second {
            helper(ui, "C");
        }
        helper(ui, "D");
    }
}

/// Chapter 2: "that is why `ui.button(..)` after an `if` doesn't steal the
/// state of the widget after it", and a `#[track_caller]` helper's widgets
/// are told apart by where the helper is called.
#[test]
fn a_widget_keeps_its_identity_when_an_earlier_line_is_skipped() {
    let mut ui = Harness::app(
        Size::new(300.0, 300.0),
        Conditional {
            first: false,
            second: false,
        },
    );
    let (b, d) = (ui.by_label("B"), ui.by_label("D"));
    ui.app_mut().first = true;
    ui.app_mut().second = true;
    ui.run();
    assert_eq!(ui.by_label("B"), b);
    assert_eq!(ui.by_label("D"), d);
}

struct Rows {
    items: Vec<u32>,
    keyed_row: bool,
}

impl App for Rows {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Effects<'_, ()>) {}

    fn view(&self, ui: &mut Ui<'_, ()>) {
        for id in &self.items {
            let id = *id;
            if self.keyed_row {
                ui.keyed(id.to_string(), |ui| {
                    ui.row(glassmere::Style::default(), |ui| {
                        ui.checkbox(format!("task {id}"), false, |_| ());
                        ui.button(Button::new(format!("Remove {id}")));
                    });
                });
            } else {
                ui.keyed(id.to_string(), |ui| {
                    ui.checkbox(format!("task {id}"), false, |_| ());
                    ui.button(Button::new(format!("Remove {id}")));
                });
            }
        }
    }
}

/// Chapter 2: `ui.keyed` names the next widget declared inside it, so a row
/// whose widgets are in a container is named as a whole, and a bare pair of
/// widgets is not: only the first is.
#[test]
fn keyed_names_the_next_widget_declared_inside_it() {
    let mut bare = Harness::app(
        Size::new(300.0, 300.0),
        Rows {
            items: vec![1, 2, 3],
            keyed_row: false,
        },
    );
    let (check_before, remove_before, first_remove) = (
        bare.by_label("task 2"),
        bare.by_label("Remove 2"),
        bare.by_label("Remove 1"),
    );
    bare.app_mut().items.remove(0);
    bare.run();
    assert_eq!(bare.by_label("task 2"), check_before);
    assert_ne!(bare.by_label("Remove 2"), remove_before);
    assert_eq!(bare.by_label("Remove 2"), first_remove);

    let mut row = Harness::app(
        Size::new(300.0, 300.0),
        Rows {
            items: vec![1, 2, 3],
            keyed_row: true,
        },
    );
    let (check_before, remove_before) = (row.by_label("task 2"), row.by_label("Remove 2"));
    row.app_mut().items.remove(0);
    row.run();
    assert_eq!(row.by_label("task 2"), check_before);
    assert_eq!(row.by_label("Remove 2"), remove_before);
}

/// Chapter 6: the stylesheet of the chapter parses, its classes carry what
/// the text says, and its tokens stay applied when the theme is switched.
#[test]
fn the_chapter_stylesheet_overlays_both_themes() {
    let sheet = StyleSheet::parse(include_str!("../examples/tasks.style")).unwrap();
    let accent = glassmere::Color::rgb(0x1a, 0x9c, 0x8f);
    let mut context = Context::new();
    context.set_stylesheet(sheet);
    assert_eq!(context.theme().accent, accent);
    context.set_theme(Theme::light());
    assert_eq!(context.theme().accent, accent);
    assert_eq!(context.theme().focus, accent);
    assert_eq!(context.theme().surface, Theme::light().surface);
    context.set_theme(Theme::dark());
    assert_eq!(context.theme().surface, Theme::dark().surface);

    let primary = context.stylesheet().class("primary").unwrap();
    assert_eq!(primary.radius, 8.0);
    assert_eq!(primary.padding, 12.0);
    let states = primary.states.as_ref().unwrap();
    assert_eq!(
        states.hover.background,
        Some(glassmere::Color::rgb(0x22, 0xb0, 0xa0))
    );
    assert_eq!(
        states.pressed.background,
        Some(glassmere::Color::rgb(0x15, 0x7d, 0x72))
    );
    let title = context.stylesheet().class("title").unwrap();
    assert_eq!(
        (title.font_size, title.font_weight),
        (Some(26.0), Some(700))
    );
    // Small text, so it has to read on the window of either theme.
    let muted = context.stylesheet().class("muted").unwrap();
    let ink = muted.foreground.unwrap();
    for theme in [Theme::light(), Theme::dark()] {
        let ratio = ink.contrast_ratio(theme.window);
        assert!(ratio >= 3.0, "{}: {ratio}", theme.name);
    }
}

/// The template's stylesheet parses.
#[test]
fn the_template_stylesheet_parses() {
    let sheet = StyleSheet::parse(include_str!("../../../templates/app/assets/app.style")).unwrap();
    assert_eq!(sheet.tokens.len(), 2);
    assert!(sheet.class("title").is_some());
}

/// Chapter 9: plurals come from the catalog, and a key that no catalog of the
/// chain has is left to the caller, which shows the key and lists it.
#[test]
fn a_catalog_picks_the_plural_and_a_missing_key_falls_to_the_key() {
    let mut messages = FluentMessages::new("cs", "en").unwrap();
    messages
        .add(
            "en",
            "files = { $count ->\n    [0] No files selected\n    [one] { $count } file selected\n   *[other] { $count } files selected\n}\n",
        )
        .unwrap();
    let text = |count: u32| messages.text("files", &[("count", count.into())]).unwrap();
    assert_eq!(text(0), "No files selected");
    assert_eq!(text(1), "1 file selected");
    assert_eq!(text(5), "5 files selected");
    assert_eq!(messages.text("absent", &[]), None);

    let mut context = Context::new();
    context.set_messages(Some(Box::new(messages)));
    assert_eq!(context.tr("absent", &[]), "absent");
    assert_eq!(context.missing_messages(), ["absent"]);
    // The framework's own texts come from the catalog first, and Czech ships
    // with the fluent crate; without one they are the built-in English.
    assert_eq!(context.tr("glassmere-close", &[]), "Zavřít");
    context.set_messages(None);
    assert_eq!(context.tr("glassmere-close", &[]), "Close");
}

struct Pressed {
    with_click: bool,
    toggled: u32,
    heard: Vec<String>,
}

#[derive(Clone)]
enum PressedMsg {
    Toggle,
    Heard(String),
}

impl App for Pressed {
    type Message = PressedMsg;

    fn update(&mut self, message: PressedMsg, _: &mut Effects<'_, PressedMsg>) {
        match message {
            PressedMsg::Toggle => self.toggled += 1,
            PressedMsg::Heard(event) => self.heard.push(event),
        }
    }

    fn view(&self, ui: &mut Ui<'_, PressedMsg>) {
        let builder = WidgetBuilder::new(|_| CustomWidget {
            size: Size::new(24.0, 24.0),
            semantics: Semantics {
                role: Role::Checkbox,
                label: "Notify me".into(),
                focusable: true,
                ..Semantics::default()
            },
            input: EventArea {
                pointer: true,
                keyboard: true,
                ..EventArea::default()
            },
            ..CustomWidget::default()
        })
        .on_event(|event| {
            let name = match event {
                UiEvent::Key { .. } => "key",
                UiEvent::Activate => "activate",
                UiEvent::PointerDown { .. } => "down",
                UiEvent::PointerUp { .. } => "up",
                _ => return None,
            };
            Some(PressedMsg::Heard(name.to_owned()))
        });
        let builder = if self.with_click {
            builder.on_click(PressedMsg::Toggle)
        } else {
            builder
        };
        ui.widget(Style::default(), builder);
    }
}

/// Migration, section 7: a widget with a pressed role is activated once by a
/// click, Enter and Space when it asks for `on_click`, which `on_event` does
/// not hear as `Activate`. A widget that listens to the keyboard and has no
/// `on_click` hears the key and then `Activate` for Enter, and for a click
/// only the pointer events.
#[test]
fn a_widget_with_a_pressed_role_is_activated_by_click_and_keys_once() {
    let mut ui = Harness::app(
        Size::new(200.0, 100.0),
        Pressed {
            with_click: true,
            toggled: 0,
            heard: Vec::new(),
        },
    );
    let widget = ui.by_label("Notify me");
    ui.focus(widget);
    ui.press(Key::Enter);
    assert_eq!(ui.state().toggled, 1);
    ui.press(Key::Space);
    assert_eq!(ui.state().toggled, 2);
    ui.click(widget);
    assert_eq!(ui.state().toggled, 3);
    assert_eq!(ui.state().heard, ["key", "key", "down", "up"]);

    let mut ui = Harness::app(
        Size::new(200.0, 100.0),
        Pressed {
            with_click: false,
            toggled: 0,
            heard: Vec::new(),
        },
    );
    let widget = ui.by_label("Notify me");
    ui.focus(widget);
    ui.press(Key::Enter);
    assert_eq!(ui.state().heard, ["key", "activate"]);
    ui.click(widget);
    assert_eq!(ui.state().heard, ["key", "activate", "down", "up"]);
    assert_eq!(ui.state().toggled, 0);
}

/// The code blocks of the layout, localization and tooling chapters, as
/// written there.
fn catalogs() -> Result<Box<dyn Messages>, FluentError> {
    let mut messages = FluentMessages::new("cs", "en")?; // locale, fallback
    messages.load_dir("locales")?; // en.ftl, cs.ftl, ...
    Ok(Box::new(messages))
}

struct Hot {
    count: u32,
}

impl App for Hot {
    type Message = ();

    fn update(&mut self, _: (), effects: &mut Effects<'_, ()>) {
        // In `init` or `update`:
        if let Ok(messages) = catalogs() {
            effects.set_messages(Some(messages));
        }
    }

    fn view(&self, _: &mut Ui<'_, ()>) {}

    fn save_state(&self) -> Option<String> {
        Some(self.count.to_string())
    }
}

#[test]
fn the_chapter_code_blocks_compile_and_do_what_they_say() {
    let card = Style::default()
        .width(Length::Percent(1.0))
        .padding(12.0)
        .gap(8.0)
        .radius(8.0);
    assert_eq!((card.padding, card.gap, card.radius), (12.0, 8.0, 8.0));

    // Outside `glassmere-dev` there is no saved state, and a missing
    // catalog directory is not an error.
    assert_eq!(glassmere::hot::saved_state(), None);
    let count = glassmere::hot::saved_state()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    assert_eq!(count, 0);
    assert!(catalogs().is_ok());

    // The block of `update` installs the catalogs the application gets.
    let mut ui = Harness::app(Size::new(100.0, 100.0), Hot { count });
    assert_eq!(ui.context().locale(), "en");
    ui.send(());
    assert_eq!(ui.context().locale(), "cs");
}

struct Inherit;

impl App for Inherit {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Effects<'_, ()>) {}

    fn view(&self, ui: &mut Ui<'_, ()>) {
        let red = glassmere::Color::rgb(200, 0, 0);
        ui.column(
            Style::default()
                .foreground(red)
                .font_size(31.0)
                .font_weight(700),
            |ui| {
                ui.label("inside");
                ui.button(Button::new("press"));
                ui.checkbox("tick", false, |_| ());
                ui.label(
                    glassmere::Label::new("own")
                        .style(Style::default().foreground(glassmere::Color::rgb(0, 200, 0))),
                );
            },
        );
    }
}

/// Chapter 3: text properties set on a column are inherited by what is
/// inside it, unless a style sets its own.
#[test]
fn text_properties_are_inherited_unless_a_style_sets_its_own() {
    let ui = Harness::app(Size::new(300.0, 300.0), Inherit);
    let resolved = |label: &str| ui.context().details(ui.by_label(label)).unwrap().resolved;
    for label in ["inside", "press", "tick"] {
        let text = resolved(label);
        assert_eq!(text.foreground, glassmere::Color::rgb(200, 0, 0), "{label}");
        assert_eq!((text.font_size, text.font_weight), (31.0, 700), "{label}");
    }
    assert_eq!(resolved("own").foreground, glassmere::Color::rgb(0, 200, 0));
    assert_eq!(resolved("own").font_size, 31.0);
}
