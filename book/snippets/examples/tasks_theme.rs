//! Chapter 6: theme tokens, a stylesheet and a style that follows both.
use glassmere::{App, AppOptions, Button, Effects, Label, Length, Size, Style, Theme, Ui, run};
use std::path::PathBuf;

#[derive(Clone)]
enum Msg {
    Dark,
    Light,
}

struct Themed;

impl App for Themed {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Dark => effects.set_theme(Theme::dark()),
            Msg::Light => effects.set_theme(Theme::light()),
        }
    }

    // ANCHOR: view
    fn view(&self, ui: &mut Ui<'_, Msg>) {
        // Named styles come from the stylesheet.
        let title = ui.class("title");
        let muted = ui.class("muted");
        let primary = ui.class("primary");

        // Tokens come from the theme in force, so a surface you build
        // yourself follows a switch between dark and light.
        let theme = ui.theme();
        let card = Style::default()
            .padding(20.0)
            .gap(12.0)
            .radius(12.0)
            .background(theme.surface);

        let page = Style::default()
            .width(Length::Percent(1.0))
            .padding(24.0)
            .gap(16.0);
        ui.column(page, |ui| {
            ui.label(Label::new("Tokens and classes").style(title));
            ui.container(card, |ui| {
                ui.label("This card is painted with the theme's `surface` token.");
                ui.label(Label::new("Edit tasks.style while this runs.").style(muted));
                ui.row(Style::default().gap(8.0), |ui| {
                    ui.button(Button::new("Dark").on_click(Msg::Dark));
                    ui.button(Button::new("Light").on_click(Msg::Light));
                    ui.button(Button::new("Accent").style(primary).on_click(Msg::Dark));
                });
            });
        });
    }
    // ANCHOR_END: view
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: options
    let options = AppOptions {
        title: "Themes".into(),
        size: Size::new(520.0, 360.0),
        // While developing: installed at start and reloaded whenever the
        // file changes. The path is on the machine that built the program.
        stylesheet: Some(PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/examples/tasks.style"
        ))),
        // What ships: the same file, compiled in. It is used where the path
        // above is not set or has no file.
        stylesheet_text: Some(include_str!("tasks.style")),
        ..AppOptions::default()
    };
    // ANCHOR_END: options
    run(options, Themed)?;
    Ok(())
}
