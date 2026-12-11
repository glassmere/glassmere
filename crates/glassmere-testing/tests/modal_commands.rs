//! A modal dialog keeps the commands declared outside it from firing, whether
//! a shortcut or a menu pick asks for them.

use glassmere_core::{App, Command, DialogOptions, Effects, Event, Key, Shortcut, Ui};
use glassmere_scene::Size;
use glassmere_testing::Harness;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    New,
    Apply,
    Dialog(bool),
}

#[derive(Default)]
struct Editor {
    dialog: bool,
    fired: Vec<&'static str>,
}

impl App for Editor {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match message {
            Msg::New => self.fired.push("new"),
            Msg::Apply => self.fired.push("apply"),
            Msg::Dialog(open) => self.dialog = open,
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let new = Command::with_id("new", "New", Some(Shortcut::primary('n')));
        ui.command_button(&new, Msg::New);
        ui.dialog(
            "save",
            self.dialog,
            DialogOptions::new("Save changes?"),
            Msg::Dialog,
            |ui| {
                let apply = Command::with_id("apply", "Apply", Some(Shortcut::primary('s')));
                ui.command_button(&apply, Msg::Apply);
            },
        );
    }
}

#[test]
fn a_modal_dialog_ignores_a_shortcut_and_a_menu_pick_of_a_window_command() {
    let editor = Editor {
        dialog: true,
        ..Editor::default()
    };
    let mut harness = Harness::app(Size::new(800.0, 600.0), editor);
    assert!(!harness.event(Event::Shortcut(Shortcut::primary('n'))));
    assert!(!harness.event(Event::Command("new".to_owned())));
    harness.run();
    assert!(harness.state().fired.is_empty());

    // The dialog's own command still answers both.
    assert!(harness.event(Event::Shortcut(Shortcut::primary('s'))));
    assert!(harness.event(Event::Command("apply".to_owned())));
    harness.run();
    assert_eq!(harness.state().fired, ["apply", "apply"]);

    // Escape closes it, and the window's command answers on the next event.
    harness.press(Key::Escape);
    assert!(!harness.state().dialog);
    assert!(harness.event(Event::Shortcut(Shortcut::primary('n'))));
    assert!(harness.event(Event::Command("new".to_owned())));
    harness.run();
    assert_eq!(harness.state().fired, ["apply", "apply", "new", "new"]);
}
