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
            // Save assets/app.style while the app runs and it follows.
            stylesheet: Some(PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/assets/app.style"
            ))),
            // F12 opens the inspector. Set this to `false` to ship without it.
            devtools: true,
            ..AppOptions::default()
        },
        app,
    )
}
