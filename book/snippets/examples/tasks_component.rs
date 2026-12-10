//! Chapter 4: a component with a state and messages of its own.
use glassmere::UiWidgets;
use glassmere::{
    App, AppOptions, Button, Component, Effects, Length, Size, Style, TextInput, Ui, run,
};

// ANCHOR: component
/// The field that new tasks are typed into. It owns the draft, so the
/// application never handles typing itself.
#[derive(Default)]
struct Composer {
    draft: String,
}

#[derive(Clone)]
enum ComposerMsg {
    Draft(String),
    Submit,
}

impl Composer {
    /// The draft, emptied; what the application does when `Submit` arrives.
    fn take(&mut self) -> String {
        std::mem::take(&mut self.draft)
    }
}

impl Component for Composer {
    type Message = ComposerMsg;

    fn update(&mut self, message: ComposerMsg, _: &mut Effects<'_, ComposerMsg>) {
        if let ComposerMsg::Draft(text) = message {
            self.draft = text;
        }
    }

    fn view(&self, ui: &mut Ui<'_, ComposerMsg>) {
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
                        .on_submit(ComposerMsg::Submit),
                    &self.draft,
                    ComposerMsg::Draft,
                );
                ui.button(Button::new("Add").on_click(ComposerMsg::Submit));
            },
        );
    }
}
// ANCHOR_END: component

struct Task {
    id: u32,
    title: String,
    done: bool,
}

// ANCHOR: parent
#[derive(Clone)]
enum Msg {
    Composer(ComposerMsg),
    Toggle(u32, bool),
    Remove(u32),
}

struct Tasks {
    composer: Composer,
    tasks: Vec<Task>,
    next_id: u32,
}

impl App for Tasks {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            // The component says "submit"; only the application knows
            // what a task is, so the application reacts.
            Msg::Composer(ComposerMsg::Submit) => {
                let title = self.composer.take();
                if !title.trim().is_empty() {
                    self.tasks.push(Task {
                        id: self.next_id,
                        title: title.trim().to_owned(),
                        done: false,
                    });
                    self.next_id += 1;
                }
            }
            // Everything else about typing is the component's business.
            Msg::Composer(message) => self
                .composer
                .update(message, &mut effects.map(Msg::Composer)),
            Msg::Toggle(id, done) => {
                if let Some(task) = self.tasks.iter_mut().find(|task| task.id == id) {
                    task.done = done;
                }
            }
            Msg::Remove(id) => self.tasks.retain(|task| task.id != id),
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let page = Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Percent(1.0))
            .padding(24.0)
            .gap(16.0);
        ui.column(page, |ui| {
            // The component gets a scope of its own, and its messages are
            // wrapped into the application's.
            ui.component(Style::default(), &self.composer, Msg::Composer);
            ui.scroll(Style::default().flex(1.0).gap(4.0), |ui| {
                for task in &self.tasks {
                    task_row(ui, task);
                }
            });
        });
    }
}

// A function is the lightest kind of widget: it declares built-in ones.
// `#[track_caller]` tells apart the widgets it declares directly by where it
// is called; its row is named by `keyed` instead.
#[track_caller]
fn task_row(ui: &mut Ui<'_, Msg>, task: &Task) {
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
// ANCHOR_END: parent

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = Tasks {
        composer: Composer::default(),
        tasks: Vec::new(),
        next_id: 1,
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
