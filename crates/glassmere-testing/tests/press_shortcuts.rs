//! `Harness::press` and its variants do what the winit host does with a key:
//! the press is offered as a shortcut first, and the key events follow only if
//! nothing took it.
use glassmere_core::{
    App, Button, Command, Effects, Event, FocusScope, Key, MenuItem, Modifiers, Shortcut,
    ShortcutKey, Style, TextEdit, TextInput, Ui,
};
use glassmere_scene::Size;
use glassmere_testing::Harness;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Save,
    Rename,
    Refresh,
    Accept,
    Palette,
    Click,
    Text(String),
}

#[derive(Default)]
struct Page {
    /// Whether a command is bound to a bare Enter.
    enter_command: bool,
    text: String,
    log: Vec<Msg>,
}

fn named(key: Key, shift: bool) -> Shortcut {
    Shortcut {
        key: ShortcutKey::Named(key),
        control: false,
        alt: false,
        shift,
        super_key: false,
    }
}

impl App for Page {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        if let Msg::Text(text) = &message {
            self.text.clone_from(text);
        }
        self.log.push(message);
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let command = |id, shortcut| Command::with_id(id, id, Some(shortcut));
        ui.command_button(&command("save", Shortcut::primary('s')), Msg::Save);
        ui.command_button(&command("rename", named(Key::F2, false)), Msg::Rename);
        ui.command_button(&command("refresh", named(Key::F(5), true)), Msg::Refresh);
        if self.enter_command {
            ui.command_button(&command("accept", named(Key::Enter, false)), Msg::Accept);
        }
        let palette = command("palette", Shortcut::primary('k')).while_editing();
        ui.command_button(&palette, Msg::Palette);
        ui.button(Button::new("Plain").on_click(Msg::Click));
        ui.text_input(TextInput::new("Field"), &self.text, Msg::Text);
    }
}

fn harness(enter_command: bool) -> Harness<Page> {
    Harness::app(
        Size::new(400.0, 300.0),
        Page {
            enter_command,
            ..Page::default()
        },
    )
}

#[test]
fn press_runs_the_command_bound_to_a_named_key() {
    let mut harness = harness(false);
    harness.press(Key::F2);
    assert_eq!(harness.state().log, [Msg::Rename]);
}

#[test]
fn press_with_holds_the_modifiers_the_shortcut_wants() {
    let mut harness = harness(false);
    // F5 is bound with Shift: bare F5 and Ctrl+F5 take nothing.
    harness.press(Key::F(5));
    harness.press_with(
        Key::F(5),
        Modifiers {
            control: true,
            ..Modifiers::default()
        },
    );
    assert_eq!(harness.state().log, []);
    harness.press_shift(Key::F(5));
    assert_eq!(harness.state().log, [Msg::Refresh]);
    harness.press_with(
        Key::F(5),
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    );
    assert_eq!(harness.state().log, [Msg::Refresh, Msg::Refresh]);
}

#[test]
fn press_shortcut_runs_a_character_shortcut_such_as_ctrl_s() {
    let mut harness = harness(false);
    harness.press_shortcut(&Shortcut::primary('s'));
    assert_eq!(harness.state().log, [Msg::Save]);
    // A character key has no key event of its own: nothing else happened.
    harness.press_shortcut(&Shortcut::primary('q'));
    assert_eq!(harness.state().log, [Msg::Save]);
}

#[test]
fn key_events_follow_only_when_nothing_took_the_shortcut() {
    // Enter activates the focused button on its key up, when its key down came.
    let mut harness = harness(false);
    harness.focus(harness.by_label("Plain"));
    harness.press(Key::Enter);
    assert_eq!(harness.state().log, [Msg::Click]);

    // With a command on Enter, the shortcut takes the press: the button hears
    // neither the key down nor, with no key down before it, the key up.
    let mut harness = self::harness(true);
    harness.focus(harness.by_label("Plain"));
    harness.press(Key::Enter);
    assert_eq!(harness.state().log, [Msg::Accept]);
}

#[test]
fn a_press_nothing_takes_reaches_the_focused_field() {
    let mut harness = harness(false);
    harness.focus(harness.by_label("Field"));
    harness.type_text("ab");
    // A command is not offered the keys of a field that takes typed text.
    harness.press_shortcut(&Shortcut::primary('s'));
    harness.press(Key::Backspace);
    assert_eq!(harness.state().text, "a");
    assert_eq!(
        harness.state().log,
        [Msg::Text("ab".into()), Msg::Text("a".into())]
    );
}

#[test]
fn no_shortcut_is_offered_while_an_input_method_composes() {
    let mut harness = harness(false);
    harness.focus(harness.by_label("Field"));
    harness.press_shortcut(&Shortcut::primary('k'));
    assert_eq!(harness.state().log, [Msg::Palette]);
    harness.event(Event::Text(TextEdit::Preedit {
        text: "\u{3042}".into(),
        selection: None,
    }));
    harness.press_shortcut(&Shortcut::primary('k'));
    assert_eq!(harness.state().log, [Msg::Palette]);
}

#[test]
fn a_composing_input_method_keeps_every_key_but_escape_and_tab() {
    let mut harness = harness(false);
    harness.focus(harness.by_label("Field"));
    harness.type_text("ab");
    harness.event(Event::Text(TextEdit::Preedit {
        text: "\u{3042}".into(),
        selection: None,
    }));
    harness.press(Key::Backspace);
    assert_eq!(harness.state().text, "ab");
    let field = harness.by_label("Field");
    harness.press(Key::Tab);
    assert_ne!(harness.context().focused(), Some(field));
}

#[test]
fn shift_f10_opens_the_context_menu() {
    struct Menu;
    impl App for Menu {
        type Message = ();
        fn update(&mut self, (): (), _: &mut Effects<'_, ()>) {}
        fn view(&self, ui: &mut Ui<'_, ()>) {
            let items = [MenuItem::new("Copy")];
            ui.context_menu(
                &items,
                Style::default(),
                |_| (),
                |ui| {
                    ui.button("Target");
                },
            );
        }
    }
    let mut harness = Harness::app(Size::new(400.0, 300.0), Menu);
    harness.focus(harness.by_label("Target"));
    harness.press_shift(Key::F(10));
    harness.run();
    assert!(harness.query_label("Copy").is_some());
}

#[test]
fn an_open_menu_takes_enter_and_escape_before_the_commands_on_them() {
    struct Picks(Vec<&'static str>);
    impl App for Picks {
        type Message = &'static str;
        fn update(&mut self, message: &'static str, _: &mut Effects<'_, &'static str>) {
            self.0.push(message);
        }
        fn view(&self, ui: &mut Ui<'_, &'static str>) {
            for (id, key) in [("accept", Key::Enter), ("cancel", Key::Escape)] {
                let command = Command::with_id(id, id, Some(named(key, false)));
                ui.command_button(&command, id);
            }
            ui.menu("Menu", &[MenuItem::new("Copy")], |_| "copy");
        }
    }
    let mut harness = Harness::app(Size::new(400.0, 300.0), Picks(Vec::new()));
    harness.focus(harness.by_label("Menu"));
    // Opened by the command's own key, with no menu in the way yet.
    harness.press(Key::Space);
    harness.press(Key::Enter);
    assert_eq!(harness.state().0, ["copy"]);
    harness.press(Key::Space);
    harness.press(Key::Escape);
    assert_eq!(harness.state().0, ["copy"]);
    assert!(harness.query_label("Copy").is_none());
    harness.press(Key::Escape);
    assert_eq!(harness.state().0, ["copy", "cancel"]);
}

/// A form, with a command that may be bound to a bare Enter.
struct Entry {
    enter_command: bool,
    accepted: u32,
}

impl App for Entry {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        if message == Msg::Accept {
            self.accepted += 1;
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        if self.enter_command {
            let accept = Command::with_id("accept", "accept", Some(named(Key::Enter, false)));
            ui.command_button(&accept.while_editing(), Msg::Accept);
        }
        let fields = FocusScope {
            fields: true,
            ..FocusScope::default()
        };
        ui.focus_scope(fields, Style::default(), |ui| {
            ui.text_input("First", "", Msg::Text);
            ui.text_input("Second", "", Msg::Text);
        });
    }
}

#[test]
fn a_command_bound_to_enter_keeps_it_from_a_form() {
    for enter_command in [false, true] {
        let mut harness = Harness::app(
            Size::new(400.0, 300.0),
            Entry {
                enter_command,
                accepted: 0,
            },
        );
        let first = harness.by_label("First");
        harness.focus(first);
        harness.press(Key::Enter);
        let expected = if enter_command { "First" } else { "Second" };
        assert_eq!(
            harness.context().focused(),
            Some(harness.by_label(expected))
        );
        assert_eq!(harness.state().accepted, u32::from(enter_command));
    }
}
