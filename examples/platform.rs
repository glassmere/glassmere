//! What the desktop itself provides: a menu, a tray icon, file dialogs,
//! notifications, and the files the system started the application with.
//!
//! The lists of files cut a path that does not fit at its start, so that the
//! file name stays: the ones the application was started with are painted
//! with `Ui::cut_text`, the ones a dialog returned are labels with
//! `Label::cut`.
//!
//! The menu is in the app bar, on the row with the window's title and its
//! buttons. `--separate-menu` leaves the menu out of the app bar and draws it
//! with `Ui::menu_bar` in the body, as a second bar under it. `--native-menu`
//! has no app bar at all: the window keeps the system's title bar and, on
//! Windows, the menu is its own menu bar. Linux has no native menu bar, so
//! there the menu is only behind the Menu button, a right click and the tray.
//!
//! ```sh
//! cargo run -p glassmere-examples --example platform --features platform
//! cargo run -p glassmere-examples --example platform --features platform -- --separate-menu
//! cargo run -p glassmere-examples --example platform --features platform -- --native-menu
//! ```
#![expect(clippy::print_stdout, reason = "an example reports on standard output")]
use glassmere::{
    App, AppBar, AppOptions, Command, CustomWidget, Effects, FileRequest, Image, Label, Length,
    Menu, MenuButton, MenuEntry, Notification, Primitive, Rect, Semantics, Shortcut, Size, Style,
    TextCut, TextWrap, Toast, Tray, Ui, WidgetBuilder, WindowCommand, WindowId, run,
};
use std::path::PathBuf;

fn menu(saved: bool) -> Menu {
    Menu::new([
        MenuEntry::submenu(
            "File",
            [
                MenuEntry::Command(Command::with_id(
                    "open",
                    "Open...",
                    Some(Shortcut::primary('o')),
                )),
                MenuEntry::Command(Command::with_id(
                    "save",
                    "Save as...",
                    Some(Shortcut::primary('s')),
                )),
                MenuEntry::Separator,
                // A submenu opens beside its row, in the drawn menu bar as
                // in a native one.
                MenuEntry::submenu(
                    "After saving",
                    [MenuEntry::Command(Command {
                        enabled: saved,
                        ..Command::with_id("notify", "Say it was saved", None)
                    })],
                ),
            ],
        ),
        MenuEntry::submenu(
            "Window",
            [MenuEntry::Command(Command::with_id(
                "quit",
                "Close the window",
                None,
            ))],
        ),
    ])
}

/// A menu for a button and a right click: a submenu in a submenu.
fn more(saved: bool) -> Menu {
    Menu::new([
        MenuEntry::Command(Command::with_id(
            "open",
            "Open...",
            Some(Shortcut::primary('o')),
        )),
        MenuEntry::Command(Command::with_id(
            "save",
            "Save as...",
            Some(Shortcut::primary('s')),
        )),
        MenuEntry::Separator,
        MenuEntry::submenu(
            "More",
            [
                MenuEntry::Command(Command {
                    enabled: saved,
                    ..Command::with_id("notify", "Say it was saved", None)
                }),
                MenuEntry::submenu(
                    "Window",
                    [MenuEntry::Command(Command::with_id(
                        "quit",
                        "Close the window",
                        None,
                    ))],
                ),
            ],
        ),
    ])
}

/// A teal disc, drawn here so the example needs no image file. The window
/// and the tray icon both use it.
fn icon() -> Image {
    const SIZE: u32 = 32;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = x as f32 + 0.5 - SIZE as f32 / 2.0;
            let dy = y as f32 + 0.5 - SIZE as f32 / 2.0;
            // One pixel of soft edge.
            let coverage =
                (SIZE as f32 / 2.0 - 1.0 - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            rgba.extend_from_slice(&[103, 232, 206, (coverage * 255.0) as u8]);
        }
    }
    Image::from_rgba8(SIZE, SIZE, rgba).expect("the size matches the pixels")
}

#[derive(Clone)]
enum Msg {
    Open,
    Save,
    Say,
    Quit,
    /// What the open dialog returned.
    Chosen(Vec<PathBuf>),
    /// What the save dialog returned.
    Saved(Vec<PathBuf>),
}

#[derive(Clone, Copy, PartialEq)]
enum Bar {
    /// The menu in the app bar.
    Inside,
    /// An app bar, and the menu as a bar of its own under it.
    Separate,
    /// The system's title bar and the platform's menu bar.
    Native,
}

struct Platform {
    smoke: bool,
    bar: Bar,
    chosen: Vec<String>,
    saved: bool,
    /// The user was told the notes are not saved, and closing again goes through.
    warned: bool,
    said: u32,
}

impl App for Platform {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Open => {
                if !self.smoke {
                    effects.choose_files(
                        FileRequest::open_many("Open some files")
                            .with_filter("Text", ["txt", "md"])
                            .with_filter("Every file", ["*"]),
                        Msg::Chosen,
                    );
                }
            }
            Msg::Save => {
                if self.smoke {
                    // No dialog without a person to answer it.
                    self.saved = true;
                } else {
                    effects.choose_files(
                        FileRequest::save("Save the notes").named("notes.txt"),
                        Msg::Saved,
                    );
                }
            }
            Msg::Saved(paths) => {
                // A cancelled dialog saved nothing.
                self.saved |= !paths.is_empty();
                self.show(&paths);
            }
            Msg::Say => {
                self.said += 1;
                if !self.smoke {
                    effects.notify(Notification::new(
                        "Glassmere",
                        "The notes were saved.".to_owned(),
                    ));
                }
            }
            Msg::Quit => {
                // The app's own close: `close_requested` is not asked.
                if !self.smoke {
                    effects.window_command(WindowCommand::Close);
                }
            }
            Msg::Chosen(paths) => self.show(&paths),
        }
    }

    /// The close button, Alt+F4 and the app bar's close button come here.
    fn close_requested(&mut self, _: Option<WindowId>, effects: &mut Effects<'_, Msg>) -> bool {
        if self.saved || self.warned {
            return true;
        }
        self.warned = true;
        effects.toast(Toast::new("The notes are not saved. Close again to leave."));
        false
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        if self.smoke {
            ui.request_redraw();
        }
        self.desktop_menus(ui);
        let page = Style {
            // What the app bar leaves of the window.
            grow: 1.0,
            shrink: 1.0,
            height: Length::Px(0.0),
            padding: 20.0,
            gap: 14.0,
            width: Length::Percent(1.0),
            ..Style::default()
        };
        ui.scroll(page, |ui| {
            ui.label(Label::new("Desktop integration").style(Style {
                font_size: Some(26.0),
                font_weight: Some(700),
                ..Style::default()
            }));
            ui.label(
                Label::new(
                    "The menu, the tray icon and the buttons below all go through the same \
                 commands. Start the example with a file name to see it arrive.",
                )
                .style(Style {
                    width: Length::Percent(1.0),
                    wrap: TextWrap::Word,
                    ..Style::default()
                }),
            );
            if self.bar == Bar::Native && cfg!(all(unix, not(target_os = "macos"))) {
                ui.label(
                    "Linux has no native menu bar: use the Menu button, a right click or the tray.",
                );
            }
            self.menu_buttons(ui);
            self.command_buttons(ui);
            self.file_lists(ui);
            ui.label(format!("Notifications posted: {}", self.said));
        });
        if self.smoke && self.said > 0 {
            println!("PLATFORM saved={} said={}", self.saved, self.said);
        }
    }
}

impl Platform {
    /// Lists what a dialog returned; a cancelled one leaves the last choice.
    fn show(&mut self, paths: &[PathBuf]) {
        if !paths.is_empty() {
            self.chosen = paths
                .iter()
                .map(|path| path.display().to_string())
                .collect();
        }
    }

    fn desktop_menus(&self, ui: &mut Ui<'_, Msg>) {
        // The platform's own menu where there is one, and a tray icon
        // everywhere. Both send the commands declared below.
        ui.set_menu(menu(self.saved));
        ui.set_tray(Some(
            Tray::new("Glassmere desktop example")
                .with_icon(icon())
                .with_menu(menu(self.saved)),
        ));
        match self.bar {
            Bar::Inside => ui.app_bar(AppBar::new().menu(menu(self.saved))),
            // Together, so the page's gap does not open between the two bars.
            Bar::Separate => ui.column(
                Style::default().gap(0.0).width(Length::Percent(1.0)),
                |ui| {
                    ui.app_bar(AppBar::new());
                    ui.menu_bar(&menu(self.saved));
                },
            ),
            Bar::Native => {}
        }
    }

    fn menu_buttons(&self, ui: &mut Ui<'_, Msg>) {
        ui.row(Style::default().gap(10.0), |ui| {
            // A `Menu` is not only a bar: a button can drop one down, and
            // a right click, the menu key or a long press can open one
            // where the pointer is. Submenus nest in both, and choosing a
            // command activates the same commands as below. The button is
            // as wide as its label, like the buttons under it, over a popup
            // with room for the items and their shortcuts.
            ui.command_menu_with(
                MenuButton::new("Menu")
                    .style(Style::button())
                    .popup_width(Length::Px(220.0)),
                &more(self.saved),
            );
            ui.command_context_menu(
                &more(self.saved),
                Style::default()
                    .width(Length::Px(300.0))
                    .height(Length::Px(44.0))
                    .padding(12.0),
                |ui| {
                    ui.label("Right-click here for the same menu.");
                },
            );
        });
    }

    fn command_buttons(&self, ui: &mut Ui<'_, Msg>) {
        let row = Style {
            width: Length::Percent(1.0),
            gap: 10.0,
            wrap_items: true,
            ..Style::default()
        };
        ui.row(row, |ui| {
            ui.command_button(
                &Command::with_id("open", "Open...", Some(Shortcut::primary('o'))),
                Msg::Open,
            );
            ui.command_button(
                &Command::with_id("save", "Save as...", Some(Shortcut::primary('s'))),
                Msg::Save,
            );
            let say = Command {
                enabled: self.saved,
                ..Command::with_id("notify", "Say it was saved", None)
            };
            ui.command_button(&say, Msg::Say);
            ui.command_button(
                &Command::with_id("quit", "Close the window", None),
                Msg::Quit,
            );
        });
    }

    fn file_lists(&self, ui: &mut Ui<'_, Msg>) {
        let opened: Vec<String> = ui
            .opened_files()
            .iter()
            .map(|path| path.display().to_string())
            .collect();
        let accent = ui.theme().accent;
        for (key, label, paths, painted) in [
            ("opened", "Started with", &opened, true),
            ("chosen", "Chosen in a dialog", &self.chosen, false),
        ] {
            ui.keyed(key, |ui| {
                let heading = Style {
                    foreground: Some(accent),
                    width: Length::Percent(1.0),
                    wrap: TextWrap::Word,
                    ..Style::default()
                };
                let empty = if paths.is_empty() { " nothing" } else { "" };
                ui.label(Label::new(format!("{label}:{empty}")).style(heading));
                for (index, path) in paths.iter().enumerate() {
                    ui.keyed(index.to_string(), |ui| {
                        if painted {
                            painted_path(ui, path);
                        } else {
                            let row = Style::default().width(Length::Percent(1.0));
                            ui.label(Label::new(path.as_str()).cut(TextCut::Start).style(row));
                        }
                    });
                }
            });
        }
    }
}

/// A row the application paints: the path cut to the row's width. A screen
/// reader gets all of it.
fn painted_path(ui: &mut Ui<'_, Msg>, path: &str) {
    const WIDTH: f32 = 420.0;
    let style = ui.text_style();
    let shown = ui.cut_text(path, &style, WIDTH, TextCut::Start);
    let height = ui.measure_text(&shown, &style).height;
    let color = ui.theme().text;
    let path = path.to_owned();
    let widget = WidgetBuilder::new(move |_| CustomWidget {
        size: Size::new(WIDTH, height),
        semantics: Semantics {
            label: path.clone(),
            ..Semantics::default()
        },
        primitives: vec![Primitive::StyledText {
            rect: Rect {
                x: 0.0,
                y: 0.0,
                width: WIDTH,
                height,
            },
            text: shown.clone(),
            style: style.clone(),
            color,
        }],
        ..CustomWidget::default()
    });
    ui.widget(Style::default(), widget);
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let bar = if std::env::args().any(|arg| arg == "--separate-menu") {
        Bar::Separate
    } else if std::env::args().any(|arg| arg == "--native-menu") {
        Bar::Native
    } else {
        Bar::Inside
    };
    run(
        AppOptions {
            title: "Glassmere / Desktop".into(),
            size: Size::new(640.0, 460.0),
            // How the desktop knows the application: on Linux a
            // `glassmere-platform-example.desktop` file would give it its
            // taskbar icon. On Linux notifications are posted under this name
            // too; Windows labels them "Windows PowerShell" (docs/limitations.md).
            app_id: Some("glassmere-platform-example".into()),
            icon: Some(icon()),
            frame_limit: smoke.then_some(20),
            ..AppOptions::default()
        },
        Platform {
            smoke,
            bar,
            chosen: Vec::new(),
            saved: false,
            warned: false,
            said: 0,
        },
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "tests/reachable/mod.rs"]
mod reachable;

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere::{AppDriver, Context, FileKind, MonospaceMeasurer, Primitive, Theme};
    use glassmere_testing::Harness;

    fn platform() -> Harness<Platform> {
        Harness::app(
            Size::new(640.0, 460.0),
            Platform {
                smoke: false,
                bar: Bar::Inside,
                chosen: Vec::new(),
                saved: false,
                warned: false,
                said: 0,
            },
        )
    }

    /// The file dialog the app puts up for `message`, if it does.
    fn dialog_for(message: Msg, app: &mut Platform) -> Option<FileRequest> {
        let mut context = Context::new();
        let mut driver = AppDriver::<Msg>::new(|| true);
        driver.send(message);
        driver.frame(
            app,
            &mut context,
            Size::new(640.0, 460.0),
            &mut MonospaceMeasurer,
        );
        context.take_file_request()
    }

    fn app_with(smoke: bool) -> Platform {
        Platform {
            smoke,
            bar: Bar::Inside,
            chosen: Vec::new(),
            saved: false,
            warned: false,
            said: 0,
        }
    }

    #[test]
    fn asking_to_save_saves_nothing_until_the_dialog_answers() {
        let mut app = app_with(false);
        let request = dialog_for(Msg::Save, &mut app).expect("a save dialog");
        assert_eq!(request.kind, FileKind::Save);
        assert_eq!(request.file_name.as_deref(), Some("notes.txt"));
        assert!(!app.saved);
        // The answer is what saves.
        let mut harness = Harness::app(Size::new(640.0, 460.0), app);
        harness.send(Msg::Saved(vec![PathBuf::from("notes.txt")]));
        assert!(harness.state().saved);
    }

    #[test]
    fn a_smoke_run_saves_without_a_dialog() {
        let mut app = app_with(true);
        assert!(dialog_for(Msg::Save, &mut app).is_none());
        assert!(app.saved);
    }

    #[test]
    fn asking_to_open_puts_up_a_dialog_for_several_files() {
        let mut app = app_with(false);
        let request = dialog_for(Msg::Open, &mut app).expect("an open dialog");
        assert_eq!(request.kind, FileKind::OpenMany);
        assert!(dialog_for(Msg::Open, &mut app_with(true)).is_none());
    }

    #[test]
    fn a_cancelled_save_dialog_leaves_the_notes_unsaved() {
        let mut harness = platform();
        harness.send(Msg::Saved(Vec::new()));
        assert!(!harness.state().saved);
        harness.by_label("Chosen in a dialog: nothing");
    }

    #[test]
    fn a_cancelled_save_dialog_keeps_the_notes_saved_before() {
        let mut harness = platform();
        harness.send(Msg::Saved(vec![PathBuf::from("a.txt")]));
        harness.send(Msg::Saved(Vec::new()));
        assert!(harness.state().saved);
        harness.by_label("a.txt");
    }

    #[test]
    fn a_save_to_a_path_saves_the_notes_and_enables_saying_so() {
        let mut harness = platform();
        harness.send(Msg::Saved(vec![PathBuf::from("notes.txt")]));
        assert!(harness.state().saved);
        harness.by_label("notes.txt");
        let say = harness.by_label("Say it was saved");
        assert!(!harness.context().node(say).unwrap().semantics.disabled);
    }

    #[test]
    fn a_small_window_reaches_the_whole_page() {
        let mut harness = Harness::app(Size::new(480.0, 360.0), app_with(false));
        let mut below = reachable::out_of_reach(harness.context());
        // The app bar stands above the page and is in sight as it is.
        below.retain(|line| !line.contains("past the top"));
        assert_eq!(below, Vec::<String>::new());
        reachable::scroll_to_end(&mut harness);
        let last = harness.bounds(harness.by_label("Notifications posted: 0"));
        assert!(last.y + last.height <= 360.0, "{last:?}");
    }

    #[test]
    fn the_file_lists_are_readable_in_the_light_theme() {
        let mut context = Context::new();
        context.set_theme(Theme::light());
        let mut driver = AppDriver::<Msg>::new(|| true);
        let size = Size::new(640.0, 460.0);
        driver.frame(
            &mut app_with(false),
            &mut context,
            size,
            &mut MonospaceMeasurer,
        );
        let color = context
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::Text { text, color, .. } | Primitive::StyledText { text, color, .. }
                    if text.starts_with("Started with") =>
                {
                    Some(*color)
                }
                _ => None,
            })
            .expect("the list is painted");
        let ratio = color.contrast_ratio(Theme::light().window);
        assert!(ratio >= 4.5, "{color:?} is {ratio:.2} : 1");
    }

    #[test]
    fn a_cancelled_open_dialog_keeps_the_files_shown() {
        let mut harness = platform();
        harness.send(Msg::Chosen(vec![
            PathBuf::from("a.md"),
            PathBuf::from("b.md"),
        ]));
        harness.send(Msg::Chosen(Vec::new()));
        harness.by_label("a.md");
        harness.by_label("b.md");
    }
}
