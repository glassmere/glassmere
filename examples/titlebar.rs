//! A window with no system title bar, drawing its own: a strip that moves
//! the window, a menu inside it, the three window buttons, and edges that
//! resize it.
//!
//! Press the strip to move the window, press it twice to maximize it, and
//! pull any edge or corner to resize.
use glassmere::{
    Align, App, AppOptions, Command, Effects, Label, Length, Menu, MenuEntry, Shortcut, Size,
    Style, TextWrap, Ui, WindowCommand, run,
};

/// Narrow enough to be a small window, wide enough that the title, the menu
/// and the three caption buttons all fit in the strip, and tall enough for the
/// page: at this width its text wraps, and the Quit button, the last thing on it,
/// ends about 386 pixels down, with 24 of padding below it.
const MIN_SIZE: Size = Size::new(360.0, 440.0);

#[derive(Clone)]
enum Msg {
    New,
    Quit,
    Window(WindowCommand),
}

fn menu() -> Menu {
    Menu::new([MenuEntry::submenu(
        "File",
        [
            MenuEntry::Command(Command::with_id(
                "new",
                "New window",
                Some(Shortcut::primary('n')),
            )),
            MenuEntry::Separator,
            MenuEntry::Command(Command::with_id("quit", "Quit", None)),
        ],
    )])
}

struct TitleBar {
    news: u32,
    smoke: bool,
}

impl App for TitleBar {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::New => self.news += 1,
            Msg::Quit => {
                if !self.smoke {
                    effects.window_command(WindowCommand::Close);
                }
            }
            Msg::Window(command) => effects.window_command(command),
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let theme = ui.theme().clone();
        let maximized = ui.window().maximized;
        ui.title_bar(
            // As tall as the system's caption, which a title bar is unless
            // its style says otherwise.
            Style {
                width: Length::Percent(1.0),
                gap: 6.0,
                align_items: Align::Center,
                background: Some(theme.surface),
                ..Style::default()
            },
            |ui| {
                ui.label(Label::new("Title bar").style(Style {
                    font_weight: Some(700),
                    padding: 6.0,
                    ..Style::default()
                }));
                // The menu as a bar in the strip. `Ui::app_bar` assembles all
                // of this, so this is how its pieces fit together.
                ui.menu_bar(&menu());
                // Everything after this sits at the far end.
                ui.container(Style::default().grow(1.0), |_| {});
                ui.window_buttons(Msg::Window);
            },
        );
        let page = Style {
            padding: 24.0,
            gap: 14.0,
            width: Length::Percent(1.0),
            ..Style::default()
        };
        ui.column(page, |ui| {
            ui.label(Label::new("A window of your own").style(Style {
                font_size: Some(26.0),
                font_weight: Some(700),
                ..Style::default()
            }));
            ui.label(
                Label::new(
                    "The strip above moves this window, and a double click on it maximizes it. The \
                 six pixels along each edge resize it. Nothing here is the system's.",
                )
                .style(Style {
                    width: Length::Percent(1.0),
                    wrap: TextWrap::Word,
                    ..Style::default()
                }),
            );
            ui.command_button(
                &Command::with_id("new", "New window", Some(Shortcut::primary('n'))),
                Msg::New,
            );
            ui.label(
                Label::new(format!(
                    "{} · {} asked for",
                    if maximized { "Maximized" } else { "Restored" },
                    self.news
                ))
                .style(Style {
                    foreground: Some(theme.accent),
                    ..Style::default()
                }),
            );
            ui.command_button(&Command::with_id("quit", "Quit", None), Msg::Quit);
        });
        // Last, so the edges lie over everything else.
        ui.resize_frame(6.0);
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    run(
        AppOptions {
            title: "Glassmere / Title bar".into(),
            size: Size::new(720.0, 480.0),
            min_size: Some(MIN_SIZE),
            // Without the system's frame the window has nothing but what the
            // view draws, which is the point of this example.
            decorations: false,
            frame_limit: smoke.then_some(20),
            ..AppOptions::default()
        },
        TitleBar { news: 0, smoke },
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "support/light_theme.rs"]
mod light_theme;

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere_testing::Harness;

    #[test]
    fn the_page_fits_in_the_smallest_window() {
        let harness = Harness::app(
            MIN_SIZE,
            TitleBar {
                news: 0,
                smoke: true,
            },
        );
        let quit = harness.bounds(harness.by_label("Quit"));
        // The page's padding stays below the last button.
        let bottom = quit.y + quit.height + 24.0;
        assert!(
            bottom <= MIN_SIZE.height,
            "Quit is at {} to {} in a window {} tall",
            quit.y,
            bottom,
            MIN_SIZE.height
        );
    }

    #[test]
    fn the_caption_buttons_fit_in_the_smallest_window() {
        let harness = Harness::app(
            MIN_SIZE,
            TitleBar {
                news: 0,
                smoke: true,
            },
        );
        for label in ["Minimize", "Maximize", "Close"] {
            let bounds = harness.bounds(harness.by_label(label));
            assert!(
                bounds.x >= 0.0 && bounds.x + bounds.width <= MIN_SIZE.width,
                "{label} is at {} to {} in a window {} wide",
                bounds.x,
                bounds.x + bounds.width,
                MIN_SIZE.width
            );
        }
    }

    #[test]
    fn the_page_is_readable_under_the_light_theme() {
        let app = TitleBar {
            news: 0,
            smoke: true,
        };
        let size = Size::new(720.0, 480.0);
        assert_eq!(
            crate::light_theme::unreadable(app, size),
            Vec::<String>::new()
        );
    }
}
