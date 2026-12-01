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
    Remove(usize),
    ToggleTheme,
    OpenPreview,
}

pub struct Notes {
    pub notes: Vec<String>,
    pub draft: String,
    pub dark: bool,
    /// The second window, while it is open.
    preview: Option<WindowId>,
}

impl Default for Notes {
    fn default() -> Self {
        Self {
            notes: Vec::new(),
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
        Self {
            notes: saved.lines().map(str::to_owned).collect(),
            ..Self::default()
        }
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
                    self.notes.push(note);
                    self.draft.clear();
                }
            }
            Msg::Remove(index) => {
                if index < self.notes.len() {
                    self.notes.remove(index);
                }
            }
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
            ui.row(Style::default().gap(8.0), |ui| {
                ui.text_input(
                    TextInput::new("New note")
                        .placeholder("Write something")
                        .style(Style::default().flex(1.0).height(Length::Px(44.0)))
                        .on_submit(Msg::Add),
                    &self.draft,
                    Msg::Draft,
                );
                ui.button(Button::new("Add").on_click(Msg::Add));
            });
            ui.scroll(Style::default().flex(1.0).gap(4.0), |ui| {
                for (index, note) in self.notes.iter().enumerate() {
                    // Key rows by their text, so that removing one does not
                    // move the focus and hover state of the rest. Two equal
                    // notes would share a key, which panics in a debug build.
                    ui.keyed(note.clone(), |ui| {
                        ui.row(Style::default().gap(8.0), |ui| {
                            ui.label(note.clone());
                            ui.button(Button::new("Remove").on_click(Msg::Remove(index)));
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
                ui.keyed(note.clone(), |ui| ui.label(note.clone()));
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
        Some(self.notes.join("\n"))
    }
}
