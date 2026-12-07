use glassmere::{AppOptions, Size, Theme, ThemeChoice, run};
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // After a rebuild under `glassmere-dev`, the previous run's notes.
    let app = match glassmere::hot::saved_state() {
        Some(saved) => {{crate_name}}::Notes::restore(&saved),
        None => {{crate_name}}::Notes::default(),
    };
    run(
        AppOptions {
            title: "{{project-name}}".into(),
            size: Size::new(520.0, 560.0),
            theme: ThemeChoice::Fixed(Theme::dark()),
            // Save assets/app.style while the app runs and it follows. That
            // path is on the machine that built the app, so the same file is
            // compiled in too, and a copy of the app elsewhere uses it.
            stylesheet: Some(PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/assets/app.style"
            ))),
            stylesheet_text: Some(include_str!("../assets/app.style")),
            // The rest are the defaults. One of them is the inspector, which
            // F12 opens in a debug build and a release build leaves out;
            // `devtools: true` here keeps it in a release build too.
            ..AppOptions::default()
        },
        app,
    )?;
    Ok(())
}
