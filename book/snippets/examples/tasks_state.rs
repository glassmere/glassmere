//! Chapter 2: a task list. State, messages and widget identity.
use glassmere::UiWidgets;
use glassmere::{App, AppOptions, Button, Effects, Style, TextInput, Ui, run};

// ANCHOR: model
struct Task {
    id: u32,
    title: String,
    done: bool,
}

struct Tasks {
    tasks: Vec<Task>,
    draft: String,
    next_id: u32,
}
// ANCHOR_END: model

// ANCHOR: message
#[derive(Clone)]
enum Msg {
    Draft(String),
    Add,
    Toggle(u32, bool),
    Remove(u32),
}
// ANCHOR_END: message

impl App for Tasks {
    type Message = Msg;

    // ANCHOR: update
    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match message {
            Msg::Draft(text) => self.draft = text,
            Msg::Add => {
                let title = self.draft.trim().to_owned();
                if !title.is_empty() {
                    self.tasks.push(Task {
                        id: self.next_id,
                        title,
                        done: false,
                    });
                    self.next_id += 1;
                    self.draft.clear();
                }
            }
            Msg::Toggle(id, done) => {
                if let Some(task) = self.tasks.iter_mut().find(|task| task.id == id) {
                    task.done = done;
                }
            }
            Msg::Remove(id) => self.tasks.retain(|task| task.id != id),
        }
    }
    // ANCHOR_END: update

    // ANCHOR: view
    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.text_input(
            TextInput::new("New task")
                .placeholder("What needs doing?")
                .on_submit(Msg::Add),
            &self.draft,
            Msg::Draft,
        );
        ui.button(Button::new("Add").on_click(Msg::Add));

        for task in &self.tasks {
            let id = task.id;
            // The key names the next widget declared inside, here the row,
            // after the task and not after its place in the list. What is
            // inside the row is told apart within it.
            ui.keyed(id.to_string(), |ui| {
                ui.row(Style::default().gap(8.0), |ui| {
                    ui.checkbox(task.title.clone(), task.done, move |done| {
                        Msg::Toggle(id, done)
                    });
                    ui.button(Button::new("Remove").on_click(Msg::Remove(id)));
                });
            });
        }
    }
    // ANCHOR_END: view
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = Tasks {
        tasks: Vec::new(),
        draft: String::new(),
        next_id: 1,
    };
    run(AppOptions::default(), app)?;
    Ok(())
}
