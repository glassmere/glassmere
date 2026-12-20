//! A button made with `Ui::button_with` is one node to the harness: it is
//! found by its name alone, though its content has a label and a key cap
//! that say the same, and a click on it reaches the application.
use glassmere_core::{App, Button, Command, Effects, Shortcut, Ui};
use glassmere_scene::Size;
use glassmere_testing::Harness;
use glassmere_widgets::UiWidgets;

#[derive(Clone, Debug)]
enum Msg {
    Edit,
    Save,
}

#[derive(Default)]
struct Page {
    sent: Vec<String>,
}

impl App for Page {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        self.sent.push(format!("{message:?}"));
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.button_with(Button::new("Edit").on_click(Msg::Edit), |ui| {
            ui.label("Edit");
            ui.key_cap("F2");
        });
        let save = Command::new("Save", Some(Shortcut::primary('s')));
        ui.button_with(Button::new("").command(&save).on_click(Msg::Save), |ui| {
            ui.label("Save");
            ui.key_cap(&Shortcut::primary('s'));
        });
    }
}

#[test]
fn the_name_finds_the_button_alone_and_a_click_on_it_is_a_click() {
    let mut harness = Harness::app(Size::new(400.0, 200.0), Page::default());
    let edit = harness.by_label("Edit");
    harness.click(edit);
    assert_eq!(harness.state().sent, ["Edit"]);
    assert!(
        harness.query_label("F2").is_none(),
        "the key cap is not a node of its own"
    );
    let text = harness.snapshot_accessibility();
    assert_eq!(text.matches("\"Edit\"").count(), 1, "{text}");
    assert_eq!(text.matches("\"Save\"").count(), 1, "{text}");
}
