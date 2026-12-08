//! Chapter 9: Fluent catalogs, installed at start and read with `tr!`.
use glassmere::{App, AppOptions, Effects, Ui, run, tr};

// ANCHOR: catalogs
use glassmere::Messages;
use glassmere::fluent::{FluentError, FluentMessages};

fn catalogs() -> Result<Box<dyn Messages>, FluentError> {
    let mut messages = FluentMessages::new("cs", "en")?; // locale, fallback
    messages.load_dir("locales")?; // en.ftl, cs.ftl, ...
    Ok(Box::new(messages))
}
// ANCHOR_END: catalogs

#[derive(Clone)]
enum Msg {}

struct Files {
    selected: usize,
}

impl App for Files {
    type Message = Msg;

    fn init(&mut self, effects: &mut Effects<'_, Msg>) {
        // ANCHOR: install
        if let Ok(messages) = catalogs() {
            effects.set_messages(Some(messages));
        }
        // ANCHOR_END: install
    }

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match message {}
    }

    // ANCHOR: view
    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.label(tr!(ui, "files", count = self.selected));
    }
    // ANCHOR_END: view
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    run(AppOptions::default(), Files { selected: 0 })?;
    Ok(())
}
