//! The snippet of `docs/accessibility.md`, "Testing it without a screen
//! reader", on an application it could be run against.
use glassmere_core::{Action, App, Button, Effects, Style, Ui};
use glassmere_scene::Size;
use glassmere_testing::Harness;
use glassmere_widgets::UiWidgets;

#[derive(Default)]
struct Mixer {
    saved: bool,
    gain: f64,
}

#[derive(Clone)]
enum Message {
    Save,
    Gain(f64),
}

impl App for Mixer {
    type Message = Message;

    fn update(&mut self, message: Message, _: &mut Effects<'_, Message>) {
        match message {
            Message::Save => self.saved = true,
            Message::Gain(gain) => self.gain = gain,
        }
    }

    fn view(&self, ui: &mut Ui<'_, Message>) {
        ui.keyed("toolbar", |ui| {
            ui.row(Style::default(), |ui| {
                ui.keyed("save", |ui| {
                    ui.button(Button::new("Save").on_click(Message::Save));
                });
                ui.keyed("gain", |ui| {
                    ui.slider("Gain", self.gain, 0.0..=100.0, 1.0, Message::Gain);
                });
            });
        });
    }
}

#[test]
fn the_snippet_runs() {
    let size = Size::new(400.0, 200.0);
    let app = Mixer {
        gain: 70.0,
        ..Mixer::default()
    };
    let mut harness = Harness::app(size, app);
    harness.run();
    assert_eq!(harness.by_label("Save"), harness.find(&["toolbar", "save"]));
    assert!(
        harness
            .snapshot_accessibility()
            .contains("Slider \"Gain\" number=70.0")
    );
    harness.action(harness.by_label("Save"), Action::Activate);
    harness.run();
    assert!(harness.state().saved);
}
