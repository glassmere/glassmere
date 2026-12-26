//! Dialogs and focus: a modal confirm dialog that holds the focus, one nested
//! in it, a preferences dialog that is not modal and a native modal window that
//! blocks its owner, and a command palette driven by Up, Down and Enter.
//! `--open` starts with the confirm dialog showing.
//! Run it with `cargo run -p glassmere-examples --example dialogs`.
#![expect(clippy::print_stdout, reason = "an example reports on standard output")]
use glassmere::UiWidgets;
use glassmere::{
    App, AppOptions, Button, Command, CommandPalette, DialogOptions, Effects, FocusScope, Label,
    Length, Shortcut, Size, Style, TextInput, TextWrap, Theme, Ui, WindowId, WindowRequest, run,
};

/// The window `run` opens first. Its id is 0 by construction; the native
/// modal names it as its owner.
const MAIN: WindowId = WindowId(0);

#[derive(Clone)]
enum Msg {
    /// The confirm dialog opened or closed.
    Confirm(bool),
    Delete,
    MoreOptions,
    /// The nested dialog opened or closed.
    Nested(bool),
    /// The preferences dialog was opened, or dismissed with Escape.
    Preferences(bool),
    ClosePreferences,
    Name(String),
    Autosave(bool),
    Backup(bool),
    OpenNative,
    CloseNative {
        ok: bool,
    },
    /// The command palette opened or closed.
    Palette(bool),
    Query(String),
    /// The field of the form at this index was typed into.
    Address(usize, String),
    /// Enter in the last field of the form.
    Send,
    /// The command at this index of `COMMANDS` was picked.
    Pick(usize),
}

/// What the palette offers; Rename cannot run, and Up and Down skip it.
const COMMANDS: [(&str, bool); 5] = [
    ("Open file", true),
    ("Rename file", false),
    ("Delete file", true),
    ("Toggle autosave", true),
    ("Show preferences", true),
];

struct Dialogs {
    smoke: bool,
    confirm: bool,
    nested: bool,
    preferences: bool,
    deleted: u32,
    dismissed: u32,
    name: String,
    autosave: bool,
    backup: bool,
    /// Street, postcode and city.
    address: [String; 3],
    sent: u32,
    native: Option<WindowId>,
    native_results: u32,
    palette: bool,
    query: String,
    picked: Option<&'static str>,
}

impl Dialogs {
    fn open_native(&mut self, effects: &mut Effects<'_, Msg>) {
        if self.native.is_some() {
            return;
        }
        self.native = Some(effects.open_window(WindowRequest {
            title: "Native modal".into(),
            size: Some(Size::new(420.0, 220.0)),
            modal_owner: Some(MAIN),
        }));
    }
}

impl App for Dialogs {
    type Message = Msg;

    fn init(&mut self, effects: &mut Effects<'_, Msg>) {
        if self.smoke {
            self.open_native(effects);
        }
    }

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Confirm(open) => self.confirm = open,
            Msg::Delete => {
                self.deleted += 1;
                self.confirm = false;
            }
            Msg::MoreOptions => self.nested = true,
            Msg::Nested(open) => self.nested = open,
            Msg::Preferences(open) => {
                if !open {
                    self.dismissed += 1;
                }
                self.preferences = open;
            }
            Msg::ClosePreferences => self.preferences = false,
            Msg::Name(name) => self.name = name,
            Msg::Autosave(on) => self.autosave = on,
            Msg::Backup(on) => self.backup = on,
            Msg::Palette(open) => {
                self.palette = open;
                self.query.clear();
            }
            Msg::Query(query) => self.query = query,
            Msg::Address(index, text) => self.address[index] = text,
            Msg::Send => self.sent += 1,
            Msg::Pick(index) => {
                let picked = COMMANDS[index].0;
                self.picked = Some(picked);
                self.palette = false;
                self.query.clear();
                match index {
                    0 => {}
                    2 => self.confirm = true,
                    3 => self.autosave = !self.autosave,
                    _ => self.preferences = true,
                }
            }
            Msg::OpenNative => self.open_native(effects),
            Msg::CloseNative { ok } => {
                if ok {
                    self.native_results += 1;
                }
                if let Some(native) = self.native.take() {
                    effects.close_window(native);
                }
            }
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let theme = ui.theme().clone();
        let muted = Style::default()
            .font_size(13.0)
            .foreground(theme.text_muted)
            .wrap(TextWrap::Word)
            .width(Length::Percent(1.0));
        let page = Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Percent(1.0))
            .padding(28.0)
            .gap(16.0);
        // A scroll view, so that a window smaller than the page can reach all of it.
        ui.scroll(page, |ui| {
            ui.label(
                Label::new("Dialogs and focus").style(
                    Style::default()
                        .font_size(28.0)
                        .font_weight(700)
                        .width(Length::Percent(1.0))
                        .wrap(TextWrap::Word),
                ),
            );
            ui.label(
                Label::new(
                    "Modal dialogs trap Tab, block the content behind them and return focus when \
                     they close. Focus scopes remember their last child and can move focus with \
                     arrow keys. Escape or the scrim dismisses.",
                )
                .style(muted.clone()),
            );
            ui.row(wrapping(), |ui| {
                ui.button(Button::new("Delete file…").on_click(Msg::Confirm(true)));
                ui.button(Button::new("Preferences (non-modal)").on_click(Msg::Preferences(true)));
                ui.button(Button::new("Native modal window…").on_click(Msg::OpenNative));
                ui.button(Button::new("Command palette…").on_click(Msg::Palette(true)));
            });
            ui.label(
                Label::new(format!(
                    "Deleted {}  ·  dismissed {}  ·  native results {}  ·  name \"{}\"  ·  \
                     palette {}",
                    self.deleted,
                    self.dismissed,
                    self.native_results,
                    self.name,
                    self.picked.unwrap_or("-"),
                ))
                .style(
                    Style::default()
                        .width(Length::Percent(1.0))
                        .wrap(TextWrap::Word),
                ),
            );

            focus_scopes(ui);
            self.address_form(ui);
            ui.label(
                Label::new(
                    "Native modal windows block their owner until closed and, on Windows, stay \
                     above it as owned windows.",
                )
                .style(muted),
            );
        });

        self.confirm_dialog(ui, &theme);
        self.preferences_dialog(ui);
        self.command_palette(ui);
    }

    fn window_closed(&mut self, window: WindowId, _effects: &mut Effects<'_, Msg>) {
        if self.native == Some(window) {
            self.native = None;
        }
    }

    fn view_window(&self, _window: WindowId, ui: &mut Ui<'_, Msg>) {
        // The only window besides the main one is the native modal.
        ui.column(Style::default().padding(24.0).gap(12.0), |ui| {
            ui.label(
                Label::new("Native modal window")
                    .style(Style::default().font_size(20.0).font_weight(700)),
            );
            ui.label(
                Label::new("The owner window ignores input while this is open.").style(
                    Style::default()
                        .wrap(TextWrap::Word)
                        .width(Length::Px(370.0)),
                ),
            );
            ui.row(Style::default().gap(8.0), |ui| {
                ui.keyed("ok", |ui| {
                    ui.button(Button::new("OK").on_click(Msg::CloseNative { ok: true }))
                });
                ui.keyed("cancel", |ui| {
                    ui.button(Button::new("Cancel").on_click(Msg::CloseNative { ok: false }))
                });
            });
        });
    }
}

impl Dialogs {
    fn confirm_dialog(&self, ui: &mut Ui<'_, Msg>, theme: &Theme) {
        ui.dialog(
            "confirm",
            self.confirm,
            DialogOptions::new("Delete file?"),
            Msg::Confirm,
            |ui| {
                ui.label(
                    Label::new("The file will be removed permanently. This cannot be undone.")
                        .style(
                            Style::default()
                                .wrap(TextWrap::Word)
                                .width(Length::Percent(1.0)),
                        ),
                );
                ui.row(Style::default().gap(8.0), |ui| {
                    ui.button(Button::new("Cancel").on_click(Msg::Confirm(false)));
                    ui.button(
                        Button::new("Delete")
                            .style(
                                Style::button()
                                    .background(theme.accent)
                                    .foreground(theme.window),
                            )
                            .on_click(Msg::Delete),
                    );
                    ui.button(Button::new("More options…").on_click(Msg::MoreOptions));
                });
                ui.dialog(
                    "nested",
                    self.nested,
                    DialogOptions::new("More options").width(Length::Px(320.0)),
                    Msg::Nested,
                    |ui| {
                        ui.checkbox("Keep a backup copy", self.backup, Msg::Backup);
                        ui.button(Button::new("Done").on_click(Msg::Nested(false)));
                    },
                );
            },
        );
    }

    /// Type to filter, Up and Down to move the highlight over the commands
    /// that can run, Enter or a click to pick, Escape to close.
    fn command_palette(&self, ui: &mut Ui<'_, Msg>) {
        let commands: Vec<Command> = COMMANDS
            .iter()
            .enumerate()
            .map(|(index, (label, enabled))| {
                let shortcut = (index == 0).then(|| Shortcut::primary('o'));
                Command::with_id(format!("command{index}"), *label, shortcut).enabled(*enabled)
            })
            .collect();
        ui.command_palette(
            self.palette,
            &self.query,
            &commands,
            CommandPalette::new(Msg::Query)
                .on_open(Msg::Palette)
                .on_pick(Msg::Pick)
                .width(Length::Px(480.0))
                .placeholder("Type a command")
                .footer("Up and Down move, Enter runs, Escape closes"),
        );
    }

    /// Enter goes to the next field and Up and Down to the one above or
    /// below; the last field keeps Enter for its own message.
    fn address_form(&self, ui: &mut Ui<'_, Msg>) {
        let fields = FocusScope {
            fields: true,
            ..FocusScope::default()
        };
        ui.label(
            Label::new(format!(
                "Form  ·  Enter and Up or Down move between fields, Enter in City sends  ·  \
                 sent {}",
                self.sent
            ))
            .style(
                Style::default()
                    .font_weight(700)
                    .width(Length::Percent(1.0))
                    .wrap(TextWrap::Word),
            ),
        );
        let [street, postcode, city] = &self.address;
        let whole = Style::default().width(Length::Percent(1.0));
        ui.focus_scope(fields, whole, |ui| {
            ui.text_input(
                TextInput::new("Street").placeholder("Street"),
                street,
                |text| Msg::Address(0, text),
            );
            ui.row(wrapping(), |ui| {
                ui.text_input(
                    TextInput::new("Postcode").placeholder("Postcode"),
                    postcode,
                    |text| Msg::Address(1, text),
                );
                ui.text_input(
                    TextInput::new("City")
                        .placeholder("City")
                        .on_submit(Msg::Send),
                    city,
                    |text| Msg::Address(2, text),
                );
            });
        });
    }

    fn preferences_dialog(&self, ui: &mut Ui<'_, Msg>) {
        ui.dialog(
            "preferences",
            self.preferences,
            DialogOptions::new("Preferences")
                .modal(false)
                .width(Length::Px(360.0)),
            Msg::Preferences,
            |ui| {
                ui.label("Document name");
                ui.text_input("Document name", &self.name, Msg::Name);
                ui.checkbox("Autosave", self.autosave, Msg::Autosave);
                ui.button(Button::new("Close").on_click(Msg::ClosePreferences));
            },
        );
    }
}

/// A row of buttons that starts a new line when the window is too narrow for one.
fn wrapping() -> Style {
    Style::default()
        .width(Length::Percent(1.0))
        .gap(8.0)
        .wrap_items(true)
}

fn focus_scopes(ui: &mut Ui<'_, Msg>) {
    let heading = Style::default()
        .font_weight(700)
        .width(Length::Percent(1.0))
        .wrap(TextWrap::Word);
    let arrows = FocusScope {
        arrows: true,
        ..FocusScope::default()
    };
    ui.label(Label::new("Arrow-key toolbar  ·  focus_scope(arrows: true)").style(heading.clone()));
    ui.focus_scope(arrows, Style::default(), |ui| {
        ui.row(wrapping(), |ui| {
            for tool in ["Cut", "Copy", "Paste", "Find"] {
                ui.keyed(tool.to_lowercase(), |ui| ui.button(tool));
            }
        });
        ui.row(wrapping(), |ui| {
            for tool in ["Undo", "Redo", "Format"] {
                ui.keyed(tool.to_lowercase(), |ui| ui.button(tool));
            }
        });
    });
    ui.label(
        Label::new("Remembered scope  ·  Tab away and back lands on the last used button")
            .style(heading),
    );
    ui.focus_scope(FocusScope::default(), Style::default(), |ui| {
        ui.row(wrapping(), |ui| {
            for choice in ["Alpha", "Beta", "Gamma"] {
                ui.keyed(choice.to_lowercase(), |ui| ui.button(choice));
            }
        });
    });
    ui.button("A button after the scopes");
}

/// The window the example opens in.
const SIZE: Size = Size::new(900.0, 780.0);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let open = std::env::args().any(|arg| arg == "--open");
    run(
        AppOptions {
            title: "Glassmere / Dialogs and focus".into(),
            size: SIZE,
            frame_limit: smoke.then_some(4),
            ..AppOptions::default()
        },
        Dialogs {
            smoke,
            confirm: smoke || open,
            nested: false,
            preferences: false,
            deleted: 0,
            dismissed: 0,
            name: "Untitled".into(),
            autosave: true,
            backup: false,
            address: Default::default(),
            sent: 0,
            native: None,
            native_results: 0,
            palette: false,
            query: String::new(),
            picked: None,
        },
    )?;
    if smoke {
        println!("DIALOGS_SMOKE_OK");
    }
    Ok(())
}

#[cfg(test)]
#[path = "support/small_window.rs"]
mod small_window;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::small_window::{SMALL, assert_page_reachable, page_scroll};
    use glassmere_testing::Harness;

    fn dialogs(size: Size) -> Harness<Dialogs> {
        Harness::app(
            size,
            Dialogs {
                smoke: false,
                confirm: false,
                nested: false,
                preferences: false,
                deleted: 0,
                dismissed: 0,
                name: "Untitled".into(),
                autosave: true,
                backup: false,
                address: Default::default(),
                sent: 0,
                native: None,
                native_results: 0,
                palette: false,
                query: String::new(),
                picked: None,
            },
        )
    }

    #[test]
    fn the_default_window_shows_the_whole_page() {
        assert_eq!(page_scroll(&dialogs(SIZE)).maximum, 0.0);
    }

    #[test]
    fn the_palette_picks_the_highlighted_command_that_can_run() {
        use glassmere::Key;
        let mut harness = dialogs(SIZE);
        harness.click(harness.by_label("Command palette…"));
        // Rename file cannot run: Down goes from Open file to Delete file.
        harness.press(Key::ArrowDown);
        harness.press(Key::Enter);
        assert_eq!(harness.state().picked, Some("Delete file"));
        assert!(!harness.state().palette);
        assert!(harness.state().confirm);
    }

    #[test]
    fn enter_walks_the_form_and_sends_it_from_the_last_field() {
        use glassmere::Key;
        let mut harness = dialogs(SIZE);
        harness.focus(harness.by_label("Street"));
        for label in ["Postcode", "City", "City"] {
            harness.press(Key::Enter);
            assert_eq!(harness.context().focused(), Some(harness.by_label(label)));
        }
        assert_eq!(harness.state().sent, 1);
        harness.press(Key::ArrowUp);
        assert_eq!(
            harness.context().focused(),
            Some(harness.by_label("Street"))
        );
    }

    #[test]
    fn a_small_window_scrolls_to_the_focus_scopes() {
        assert_page_reachable(&mut dialogs(SMALL), SMALL);
    }

    #[test]
    fn keeping_a_backup_copy_is_not_the_autosave_setting() {
        let mut harness = dialogs(SIZE);
        harness.send(Msg::Confirm(true));
        harness.send(Msg::MoreOptions);
        let backup = harness.by_label("Keep a backup copy");
        harness.click(backup);
        assert!(harness.state().backup, "the box is checked");
        assert!(harness.state().autosave, "autosave is left as it was");
    }
}
