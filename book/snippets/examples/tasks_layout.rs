//! Chapter 3: the task list, laid out. Rows, columns, growth and scrolling.
use glassmere::UiWidgets;
use glassmere::{App, AppOptions, Button, Effects, Label, Length, Size, Style, TextInput, Ui, run};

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

#[derive(Clone)]
enum Msg {
    Draft(String),
    Add,
    Toggle(u32, bool),
    Remove(u32),
}

impl App for Tasks {
    type Message = Msg;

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

    // ANCHOR: view
    fn view(&self, ui: &mut Ui<'_, Msg>) {
        // ANCHOR: page
        let page = Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Percent(1.0))
            .padding(24.0)
            .gap(16.0);
        // ANCHOR_END: page

        ui.column(page, |ui| {
            // A row lays its children out side by side. The text field grows
            // into whatever the button leaves.
            ui.row(
                Style::default().width(Length::Percent(1.0)).gap(8.0),
                |ui| {
                    ui.text_input(
                        TextInput::new("New task")
                            .placeholder("What needs doing?")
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
                },
            );

            // The list takes the rest of the height and scrolls when it
            // is longer than that.
            ui.scroll(Style::default().flex(1.0).gap(4.0), |ui| {
                for task in &self.tasks {
                    let id = task.id;
                    ui.keyed(id.to_string(), |ui| {
                        ui.row(Style::default().gap(8.0), |ui| {
                            ui.checkbox(task.title.clone(), task.done, move |done| {
                                Msg::Toggle(id, done)
                            });
                            ui.button(Button::new("Remove").on_click(Msg::Remove(id)));
                        });
                    });
                }
            });

            let open = self.tasks.iter().filter(|task| !task.done).count();
            ui.label(Label::new(format!("{open} open")));
        });
    }
    // ANCHOR_END: view
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = Tasks {
        tasks: ["Read the guide", "Write a view", "Open the inspector"]
            .into_iter()
            .zip(1..)
            .map(|(title, id)| Task {
                id,
                title: title.to_owned(),
                done: false,
            })
            .collect(),
        draft: String::new(),
        next_id: 4,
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
