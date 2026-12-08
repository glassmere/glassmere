//! Chapter 8: an app that keeps its count across a hot restart.
use glassmere::{App, AppOptions, Button, Effects, Ui, run};

#[derive(Clone)]
enum Msg {
    Increase,
}

struct Counter {
    count: u32,
}

impl App for Counter {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match message {
            Msg::Increase => self.count += 1,
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.label(format!("Count: {}", self.count));
        ui.button(Button::new("Increase").on_click(Msg::Increase));
    }

    // ANCHOR: save
    fn save_state(&self) -> Option<String> {
        Some(self.count.to_string())
    }
    // ANCHOR_END: save
}

// ANCHOR: main
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let count = glassmere::hot::saved_state()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    run(AppOptions::default(), Counter { count })?;
    Ok(())
}
// ANCHOR_END: main
