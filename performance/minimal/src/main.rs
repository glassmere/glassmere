//! The minimal single-window application the desktop measurements of
//! `performance/` run: a heading, a count and a button, with the default
//! features of `glassmere`, as an application made from `templates/app`
//! would have them. `performance/desktop.ps1` starts it.
//!
//! `--windows N` opens N windows in all, each the same. `--stress` sends a
//! message every frame, for frames that never settle.
use glassmere::{App, AppOptions, Button, Effects, Size, Ui, WindowId, WindowRequest, run};

#[derive(Clone)]
enum Msg {
    Count,
    Tick,
}

struct Minimal {
    count: u64,
    windows: usize,
    stress: bool,
}

impl App for Minimal {
    type Message = Msg;

    fn init(&mut self, effects: &mut Effects<'_, Msg>) {
        for window in 1..self.windows {
            let _ = effects.open_window(WindowRequest {
                title: format!("Minimal {}", window + 1),
                size: Some(Size::new(480.0, 320.0)),
                modal_owner: None,
            });
        }
        if self.stress {
            // Waits for the mailbox to drain, so about one tick a frame.
            let ticks = effects.channel(1, |()| Msg::Tick);
            std::thread::spawn(move || while ticks.send_blocking(()).is_ok() {});
        }
    }

    fn update(&mut self, message: Msg, _effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Count | Msg::Tick => self.count += 1,
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.label("Minimal");
        ui.label(format!("Count {}", self.count));
        ui.button(Button::new("Count").on_click(Msg::Count));
    }

    fn view_window(&self, _window: WindowId, ui: &mut Ui<'_, Msg>) {
        self.view(ui);
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let mut app = Minimal {
        count: 0,
        windows: 1,
        stress: false,
    };
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--windows" => {
                app.windows = arguments
                    .next()
                    .and_then(|count| count.parse().ok())
                    .filter(|&count| count > 0)
                    .ok_or("--windows takes a count of at least 1")?;
            }
            "--stress" => app.stress = true,
            other => return Err(format!("unknown argument `{other}`").into()),
        }
    }
    run(
        AppOptions {
            title: "Minimal".into(),
            ..AppOptions::default()
        },
        app,
    )?;
    Ok(())
}
