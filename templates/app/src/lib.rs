//! {{description}}
//!
//! The app is a library so that `tests/ui.rs` can drive it without a window;
//! `main.rs` restores the saved state and opens the window.
use glassmere::{
    App, Button, Effects, Label, Length, Size, Style, TextInput, Theme, Ui, WindowId,
    WindowRequest,
};

/// Everything that can happen in either window.
#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Draft(String),
    Add,
    Remove(u32),
    ToggleTheme,
    OpenPreview,
}

/// One note. The id is what names its row, so two notes with the same text
/// are two rows, and removing one leaves the other's focus and hover alone.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub id: u32,
    pub text: String,
}

pub struct Notes {
    pub notes: Vec<Note>,
    next_id: u32,
    pub draft: String,
    pub dark: bool,
    /// The second window, while it is open.
    preview: Option<WindowId>,
}

impl Default for Notes {
    fn default() -> Self {
        Self {
            notes: Vec::new(),
            next_id: 0,
            draft: String::new(),
            // `main` starts the window in the dark theme.
            dark: true,
            preview: None,
        }
    }
}

impl Notes {
    /// The state a rebuild under `glassmere-dev` hands back: one note a line.
    pub fn restore(saved: &str) -> Self {
        let mut notes = Self::default();
        for line in saved.lines() {
            notes.push(line.to_owned());
        }
        notes
    }

    /// The text of every note, in order.
    pub fn texts(&self) -> Vec<&str> {
        self.notes.iter().map(|note| note.text.as_str()).collect()
    }

    fn push(&mut self, text: String) {
        self.notes.push(Note {
            id: self.next_id,
            text,
        });
        self.next_id += 1;
    }
}

impl App for Notes {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Draft(text) => self.draft = text,
            Msg::Add => {
                let note = self.draft.trim().to_owned();
                if !note.is_empty() {
                    self.push(note);
                    self.draft.clear();
                }
            }
            Msg::Remove(id) => self.notes.retain(|note| note.id != id),
            Msg::ToggleTheme => {
                self.dark = !self.dark;
                effects.set_theme(if self.dark {
                    Theme::dark()
                } else {
                    Theme::light()
                });
            }
            Msg::OpenPreview => {
                if self.preview.is_none() {
                    self.preview = Some(effects.open_window(WindowRequest {
                        title: "Preview".into(),
                        size: Some(Size::new(360.0, 280.0)),
                        modal_owner: None,
                    }));
                }
            }
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let title = ui.class("title");
        let page = Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Percent(1.0))
            .padding(24.0)
            .gap(16.0);
        ui.column(page, |ui| {
            ui.label(Label::new("Notes").style(title));
            ui.row(
                Style::default().width(Length::Percent(1.0)).gap(8.0),
                |ui| {
                    ui.text_input(
                        TextInput::new("New note")
                            .placeholder("Write something")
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
            ui.scroll(Style::default().flex(1.0).gap(4.0), |ui| {
                for note in &self.notes {
                    let id = note.id;
                    // Key rows by the note's id, so that removing one does not
                    // move the focus and hover state of the rest.
                    ui.keyed(id.to_string(), |ui| {
                        ui.row(Style::default().gap(8.0), |ui| {
                            ui.label(note.text.clone());
                            ui.button(Button::new("Remove").on_click(Msg::Remove(id)));
                        });
                    });
                }
            });
            ui.row(Style::default().gap(8.0), |ui| {
                ui.button(Button::new("Toggle theme").on_click(Msg::ToggleTheme));
                ui.button(Button::new("Open preview").on_click(Msg::OpenPreview));
            });
        });
    }

    fn view_window(&self, _window: WindowId, ui: &mut Ui<'_, Msg>) {
        ui.column(Style::default().padding(16.0).gap(8.0), |ui| {
            for note in &self.notes {
                ui.keyed(note.id.to_string(), |ui| ui.label(note.text.clone()));
            }
        });
    }

    fn window_closed(&mut self, window: WindowId, _: &mut Effects<'_, Msg>) {
        if self.preview == Some(window) {
            self.preview = None;
        }
    }

    /// Kept across a rebuild by `glassmere-dev`.
    fn save_state(&self) -> Option<String> {
        Some(self.texts().join("\n"))
    }
}
