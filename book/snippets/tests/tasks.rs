//! Chapter 7: testing without a window.
// ANCHOR: app
use glassmere::UiWidgets;
use glassmere::{App, Button, Effects, Key, Size, TextInput, Ui};
use glassmere_testing::{Harness, assert_snapshot};

#[derive(Clone)]
enum Msg {
    Draft(String),
    Add,
    Toggle(u32, bool),
}

#[derive(Default)]
struct Tasks {
    tasks: Vec<(u32, String, bool)>,
    draft: String,
}

impl App for Tasks {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match message {
            Msg::Draft(text) => self.draft = text,
            Msg::Add => {
                let id = self.tasks.len() as u32;
                let title = std::mem::take(&mut self.draft);
                self.tasks.push((id, title, false));
            }
            Msg::Toggle(id, done) => self.tasks[id as usize].2 = done,
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.text_input(
            TextInput::new("New task").on_submit(Msg::Add),
            &self.draft,
            Msg::Draft,
        );
        ui.button(Button::new("Add").on_click(Msg::Add));
        for (id, title, done) in &self.tasks {
            let id = *id;
            ui.keyed(id.to_string(), |ui| {
                ui.checkbox(title.clone(), *done, move |done| Msg::Toggle(id, done));
            });
        }
    }
}
// ANCHOR_END: app

// ANCHOR: behaviour
#[test]
fn typing_a_title_and_pressing_enter_adds_a_task() {
    // The app runs on a real context with synthetic text metrics:
    // no window, no GPU, no fonts.
    let mut ui = Harness::app(Size::new(400.0, 300.0), Tasks::default());

    // Finders go by what a screen reader would announce.
    let field = ui.by_label("New task");
    ui.focus(field);
    ui.type_text("Write the guide");
    ui.press(Key::Enter);

    assert_eq!(ui.state().tasks.len(), 1);
    assert_eq!(ui.state().tasks[0].1, "Write the guide");

    // The new row is on screen, found by its label like any other node.
    let row = ui.by_label("Write the guide");
    ui.click(row);
    assert!(ui.state().tasks[0].2);
}
// ANCHOR_END: behaviour

// ANCHOR: snapshot
#[test]
fn the_empty_list_looks_as_it_did() {
    let ui = Harness::app(Size::new(400.0, 300.0), Tasks::default());
    // Compared with tests/snapshots/tasks-tree.snap. `UPDATE_SNAPSHOTS=1`
    // rewrites it, and the diff is what you review.
    assert_snapshot(
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/snapshots"),
        "tasks-tree",
        &ui.snapshot_tree(),
    );
}
// ANCHOR_END: snapshot
