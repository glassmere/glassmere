//! The smallest complete window: buttons that change state, a details section
//! that comes and goes, a list that reorders under stable keys and a widget the
//! application paints itself. `--stress` sends a message every frame.
//! Run it with `cargo run -p glassmere-examples --example counter`.
#![expect(clippy::print_stdout, reason = "an example reports on standard output")]
use glassmere::{
    App, AppOptions, Button, Color, CustomWidget, Effects, GpuSetup, Label, Length, Placement,
    Primitive, Rect, Semantics, Size, Style, TextWrap, Ui, WidgetBuilder, run,
};

const MOTD: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/counter-motd.txt");

#[derive(Clone)]
enum Msg {
    Increase,
    Decrease,
    Reset,
    ToggleDetails,
    Reorder,
    /// Sent from a ticking thread under `--stress`, one per frame.
    Tick,
}

struct Counter {
    count: i32,
    show_details: bool,
    reversed: bool,
    hook: bool,
    stress: bool,
}

impl Counter {
    /// Under `glassmere-dev` the previous run's state comes back after a rebuild.
    fn restore(saved: &str, hook: bool, stress: bool) -> Self {
        let mut fields = saved.split_whitespace();
        Self {
            count: fields
                .next()
                .and_then(|field| field.parse().ok())
                .unwrap_or(0),
            show_details: fields.next() != Some("false"),
            reversed: fields.next() == Some("true"),
            hook,
            stress,
        }
    }
}

impl App for Counter {
    type Message = Msg;

    fn init(&mut self, effects: &mut Effects<'_, Msg>) {
        if !self.stress {
            return;
        }
        // The thread waits for the mailbox to drain, so it sends about one
        // tick per frame and never floods the event loop.
        let ticks = effects.channel(1, |()| Msg::Tick);
        std::thread::spawn(move || while ticks.send_blocking(()).is_ok() {});
    }

    fn update(&mut self, message: Msg, _effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Increase => self.count = self.count.saturating_add(1),
            Msg::Decrease => self.count = self.count.saturating_sub(1),
            Msg::Reset => self.count = 0,
            Msg::ToggleDetails => self.show_details = !self.show_details,
            Msg::Reorder => self.reversed = !self.reversed,
            Msg::Tick => {
                self.count += 1;
                self.show_details = self.count % 60 < 30;
                self.reversed = (self.count / 30) % 2 == 0;
            }
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        if self.hook {
            application_drawing(ui);
        }
        let message = ui.watched_text(MOTD);
        let theme = ui.theme();
        let (muted, accent) = (theme.text_muted, theme.accent);
        let page = Style {
            padding: 36.0,
            gap: 24.0,
            width: Length::Percent(1.0),
            height: Length::Percent(1.0),
            ..Style::default()
        };
        // A scroll view, so that a window smaller than the page can reach all of it.
        ui.scroll(page, |ui| {
            ui.label(Label::new("GLASSMERE  /  COUNTER").style(sized(12.0, Some(accent))));
            ui.label(Label::new("A small API. A retained engine.").style(sized(30.0, None)));
            ui.label(
                Label::new("Native window, stable identity, flex layout and GPU rendering.")
                    .style(wrapped()),
            );
            ui.label(
                Label::new(message.as_deref().unwrap_or("").trim_end())
                    .style(sized(13.0, Some(muted))),
            );
            self.counter_card(ui, muted);
            self.toggles(ui);
            if self.show_details {
                keyed_items(ui, self.reversed);
            }
            ui.label(
                Label::new("Edit, scroll and inspect the other examples for the rest of the API.")
                    .style(sized(12.0, Some(muted))),
            );
        });
    }

    fn save_state(&self) -> Option<String> {
        Some(format!(
            "{} {} {}",
            self.count, self.show_details, self.reversed
        ))
    }
}

impl Counter {
    fn counter_card(&self, ui: &mut Ui<'_, Msg>, muted: Color) {
        let theme = ui.theme();
        let (surface, selection) = (theme.surface, theme.selection);
        let card = Style {
            padding: 24.0,
            gap: 18.0,
            radius: 14.0,
            background: Some(surface),
            width: Length::Percent(1.0),
            ..Style::default()
        };
        ui.container(card, |ui| {
            ui.label(Label::new(format!("Counter   {}", self.count)).style(sized(36.0, None)));
            ui.row(wrapping(), |ui| {
                ui.button(Button::new("- Decrease").on_click(Msg::Decrease));
                ui.button(
                    Button::new("+ Increase")
                        .style(Style {
                            background: Some(selection),
                            ..Style::button()
                        })
                        .on_click(Msg::Increase),
                );
                ui.button(
                    Button::new("Reset")
                        .enabled(self.count != 0)
                        .on_click(Msg::Reset),
                );
            });
            ui.label(
                Label::new("Tab / Shift+Tab to focus. Enter or Space to activate.")
                    .style(sized(13.0, Some(muted))),
            );
        });
    }

    fn toggles(&self, ui: &mut Ui<'_, Msg>) {
        ui.row(wrapping(), |ui| {
            let toggle = if self.show_details {
                "Hide details"
            } else {
                "Show details"
            };
            ui.button(Button::new(toggle).on_click(Msg::ToggleDetails));
            ui.button(Button::new("Reorder keyed items").on_click(Msg::Reorder));
        });
    }
}

/// A row of buttons that starts a new line when the window is too narrow for one.
fn wrapping() -> Style {
    Style::default()
        .width(Length::Percent(1.0))
        .wrap_items(true)
}

/// A label's style that wraps, so that a narrow window does not cut it off.
fn wrapped() -> Style {
    Style {
        width: Length::Percent(1.0),
        wrap: TextWrap::Word,
        ..Style::default()
    }
}

fn sized(font_size: f32, foreground: Option<Color>) -> Style {
    Style {
        font_size: Some(font_size),
        foreground,
        ..wrapped()
    }
}

fn application_drawing(ui: &mut Ui<'_, Msg>) {
    // A leaf that says "the application draws this part".
    ui.widget(
        Style::default(),
        WidgetBuilder::new(|_| CustomWidget {
            size: Size::new(120.0, 60.0),
            semantics: Semantics {
                label: "Application drawing".into(),
                ..Semantics::default()
            },
            primitives: vec![Primitive::Custom {
                rect: Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 120.0,
                    height: 60.0,
                },
                id: 7,
            }],
            ..CustomWidget::default()
        }),
    );
}

fn keyed_items(ui: &mut Ui<'_, Msg>, reversed: bool) {
    ui.column(Style::default().gap(8.0), |ui| {
        let mut items = [
            ("identity", "01  Keys preserve identity when siblings move."),
            (
                "layout",
                "02  Unchanged declarations skip layout and paint.",
            ),
            ("paint", "03  Scene commands are independent of widgets."),
        ];
        if reversed {
            items.reverse();
        }
        for (key, text) in items {
            ui.keyed(key, |ui| ui.label(Label::new(text).style(wrapped())));
        }
    });
}

/// The window the example opens in.
const SIZE: Size = Size::new(900.0, 720.0);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    // `--gpu-hook` draws one rectangle with the application's own wgpu code,
    // through `AppOptions::gpu` and `Primitive::Custom`.
    let hook = std::env::args().any(|arg| arg == "--gpu-hook");
    let drawn = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = drawn.clone();
    let stress = std::env::args().any(|arg| arg == "--stress");
    let arguments: Vec<_> = std::env::args().collect();
    let stress_frames = arguments
        .windows(2)
        .find(|pair| pair[0] == "--frames")
        .map(|pair| pair[1].parse::<u64>())
        .transpose()?
        .unwrap_or(600);
    let saved = glassmere::hot::saved_state().unwrap_or_default();
    let app = Counter::restore(&saved, hook, stress);
    run(
        AppOptions {
            title: "Glassmere / Counter".into(),
            size: SIZE,
            gpu: hook.then(|| {
                GpuSetup::new(move |renderer| {
                    let counted = counted.clone();
                    renderer.set_custom_draw(
                        7,
                        Some(Box::new(move |draw| {
                            // A real callback would draw here; this one only
                            // reports that it was asked to, and where.
                            let seen = counted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            if seen == 0 {
                                println!(
                                    "GPU_HOOK rect={:?} scale={} target={:?}",
                                    draw.rect, draw.scale, draw.target_size
                                );
                            }
                        })),
                    );
                })
            }),
            // `--centered` opens it in the middle of the screen, or of the
            // one named after `--screen`.
            placement: match std::env::args().position(|arg| arg == "--screen") {
                Some(at) => Placement::Named(std::env::args().nth(at + 1).unwrap_or_default()),
                None if std::env::args().any(|arg| arg == "--centered") => Placement::Centered,
                None => Placement::default(),
            },
            frame_limit: if stress {
                Some(stress_frames)
            } else {
                smoke.then_some(2)
            },
            ..AppOptions::default()
        },
        app,
    )?;
    if smoke {
        println!("COUNTER_SMOKE_OK");
    }
    Ok(())
}

#[cfg(test)]
#[path = "support/small_window.rs"]
mod small_window;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::small_window::{SMALL, assert_page_reachable, page_scroll};
    use glassmere_testing::Harness;

    /// With the details, the longest the page gets.
    fn counter(size: Size) -> Harness<Counter> {
        Harness::app(size, Counter::restore("", false, false))
    }

    #[test]
    fn the_default_window_shows_the_whole_page() {
        assert_eq!(page_scroll(&counter(SIZE)).maximum, 0.0);
    }

    #[test]
    fn a_small_window_scrolls_to_the_rest_of_the_page() {
        assert_page_reachable(&mut counter(SMALL), SMALL);
    }
}
