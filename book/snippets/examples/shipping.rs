//! Chapter 10: the options of a program that other people install.
use glassmere::{App, AppOptions, Effects, Font, Ui, run};
use std::path::Path;

#[derive(Clone)]
enum Msg {}

struct Notes;

impl App for Notes {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match message {}
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.label("Notes");
    }
}

// ANCHOR: options
/// `data_dir` is where this program keeps its files for the user, which is
/// for the program to choose.
fn options(data_dir: &Path) -> Result<AppOptions, glassmere::image::ImageError> {
    Ok(AppOptions {
        title: "Notes".into(),
        // Names the program to the desktop: notifications, the taskbar group
        // and the single-instance lock.
        app_id: Some("com.example.notes".into()),
        single_instance: true,
        // Compiled in, so the program has no files to lose beside it. These
        // paths are relative to this source file.
        icon: Some(glassmere::image::decode(include_bytes!(
            "../../../examples/assets/dusk.png"
        ))?),
        fonts: vec![Font::from_static(include_bytes!(
            "../../../crates/glassmere-render-wgpu/fonts/FiraMono-Regular.ttf"
        ))],
        stylesheet_text: Some(include_str!("tasks.style")),
        // Where the window opens next time.
        window_state: Some(data_dir.join("window-state")),
        ..AppOptions::default()
    })
}
// ANCHOR_END: options

fn main() -> Result<(), Box<dyn std::error::Error>> {
    run(options(&std::env::temp_dir())?, Notes)?;
    Ok(())
}
