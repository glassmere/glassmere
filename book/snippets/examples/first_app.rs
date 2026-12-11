//! Chapter 1: the smallest app.
// ANCHOR: all
use glassmere::{App, AppOptions, Button, Effects, Ui, run};

// ANCHOR: message
/// Everything that can happen in this window.
#[derive(Clone)]
enum Msg {
    Increase,
}
// ANCHOR_END: message

// ANCHOR: state
struct Counter {
    count: u32,
}
// ANCHOR_END: state

impl App for Counter {
    type Message = Msg;

    // ANCHOR: update
    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match message {
            Msg::Increase => self.count += 1,
        }
    }
    // ANCHOR_END: update

    // ANCHOR: view
    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.label(format!("Count: {}", self.count));
        ui.button(Button::new("Increase").on_click(Msg::Increase));
    }
    // ANCHOR_END: view
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    run(AppOptions::default(), Counter { count: 0 })?;
    Ok(())
}
// ANCHOR_END: all
