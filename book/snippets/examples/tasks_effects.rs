//! Chapter 5: work on another thread, answered with a message.
#![expect(
    clippy::let_underscore_must_use,
    reason = "a send fails only when the receiver is gone, and the sender has nothing left to do then"
)]
use glassmere::UiWidgets;
use glassmere::{App, AppOptions, Button, Effects, Length, Size, Style, TextInput, Toast, Ui, run};
use std::{path::PathBuf, time::Duration};

struct Task {
    id: u32,
    title: String,
    done: bool,
}

// ANCHOR: message
#[derive(Clone)]
enum Msg {
    Draft(String),
    Add,
    Toggle(u32, bool),
    Save,
    /// The save finished: how many tasks were written, or why it failed.
    Saved(Result<usize, String>),
}
// ANCHOR_END: message

struct Tasks {
    tasks: Vec<Task>,
    draft: String,
    next_id: u32,
    saving: bool,
    path: PathBuf,
}

impl App for Tasks {
    type Message = Msg;

    // ANCHOR: update
    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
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
            Msg::Save => {
                self.saving = true;
                // Copy what the job needs: it runs on its own thread and
                // cannot borrow the application.
                let lines: Vec<String> = self
                    .tasks
                    .iter()
                    .map(|task| format!("[{}] {}", if task.done { 'x' } else { ' ' }, task.title))
                    .collect();
                let path = self.path.clone();
                effects.spawn(
                    "save",
                    move |out| {
                        std::thread::sleep(Duration::from_millis(400)); // a slow disk
                        let result = std::fs::write(&path, lines.join("\n"))
                            .map(|()| lines.len())
                            .map_err(|error| error.to_string());
                        // Whatever the job sends arrives as `Msg::Saved(..)`
                        // in a later batch.
                        let _ = out.send_blocking(result);
                    },
                    Msg::Saved,
                );
            }
            Msg::Saved(result) => {
                self.saving = false;
                effects.toast(match result {
                    Ok(count) => Toast::success(format!("Tasks saved: {count}")),
                    Err(error) => Toast::warning(format!("Could not save: {error}")),
                });
            }
        }
    }
    // ANCHOR_END: update

    // ANCHOR: view
    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let page = Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Percent(1.0))
            .padding(24.0)
            .gap(16.0);
        ui.column(page, |ui| {
            ui.row(
                Style::default().width(Length::Percent(1.0)).gap(8.0),
                |ui| {
                    ui.text_input(
                        TextInput::new("New task")
                            .style(
                                Style::button()
                                    .flex(1.0)
                                    .height(Length::Px(44.0))
                                    .padding(10.0),
                            )
                            .on_submit(Msg::Add),
                        &self.draft,
                        Msg::Draft,
                    );
                    ui.button(Button::new("Add").on_click(Msg::Add));
                    // A button that cannot be pressed while the job runs.
                    let label = if self.saving { "Saving…" } else { "Save" };
                    ui.button(Button::new(label).enabled(!self.saving).on_click(Msg::Save));
                },
            );
            ui.scroll(Style::default().flex(1.0).gap(4.0), |ui| {
                for task in &self.tasks {
                    let id = task.id;
                    ui.keyed(id.to_string(), |ui| {
                        ui.checkbox(task.title.clone(), task.done, move |done| {
                            Msg::Toggle(id, done)
                        });
                    });
                }
            });
        });
    }
    // ANCHOR_END: view
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = Tasks {
        tasks: Vec::new(),
        draft: String::new(),
        next_id: 1,
        saving: false,
        path: std::env::temp_dir().join("glassmere-tasks.txt"),
    };
    run(
        AppOptions {
            title: "Tasks".into(),
            size: Size::new(480.0, 560.0),
            ..AppOptions::default()
        },
        app,
    )?;
    Ok(())
}
