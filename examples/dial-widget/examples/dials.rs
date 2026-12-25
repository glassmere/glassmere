//! Three dials in a window, from a crate that knows nothing about the
//! framework beyond its published API. Drag one, turn the wheel over the
//! focused one, or tab to one and use the arrow keys.
//!
//! ```sh
//! cargo run -p dial-widget --example dials
//! ```
use dial_widget::{Dial, DialMsg};
use glassmere::UiWidgets;
use glassmere::{App, AppOptions, Effects, Label, Length, Size, Style, TextWrap, Ui, run};

#[derive(Clone, Debug)]
enum Msg {
    Dial(usize, DialMsg),
    Enabled(bool),
}

struct Dials {
    dials: [(&'static str, Dial); 3],
    enabled: bool,
    changes: usize,
}

impl App for Dials {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match message {
            Msg::Dial(index, message) => {
                if self.dials[index].1.update(message) {
                    self.changes += 1;
                }
            }
            Msg::Enabled(enabled) => self.enabled = enabled,
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let page = Style {
            padding: 24.0,
            gap: 16.0,
            width: Length::Percent(1.0),
            height: Length::Percent(1.0),
            ..Style::default()
        };
        ui.keyed("page", |ui| {
            ui.scroll(page, |ui| {
                ui.keyed("title", |ui| {
                    ui.label(Label::new("A widget from another crate").style(Style {
                        font_size: Some(26.0),
                        font_weight: Some(700),
                        ..Style::default()
                    }));
                });
                ui.keyed("intro", |ui| {
                    ui.label(
                        Label::new(
                            "Drag a dial, or click or tab to it and use the wheel or the arrow \
                             keys. Shift makes the keys finer.",
                        )
                        .style(Style {
                            width: Length::Percent(1.0),
                            wrap: TextWrap::Word,
                            ..Style::default()
                        }),
                    );
                });
                ui.keyed("enabled", |ui| {
                    ui.checkbox("Enabled", self.enabled, Msg::Enabled)
                });
                ui.enabled(self.enabled, |ui| {
                    ui.keyed("dials", |ui| {
                        ui.row(Style::default().gap(28.0), |ui| {
                            for (index, (label, dial)) in self.dials.iter().enumerate() {
                                ui.keyed(format!("column{index}"), |ui| {
                                    ui.column(Style::default().gap(8.0), |ui| {
                                        dial.view(ui, "dial", label, 120.0, move |message| {
                                            Msg::Dial(index, message)
                                        });
                                        ui.keyed("reading", |ui| {
                                            ui.label(format!(
                                                "{label}: {:.0}%",
                                                dial.value() * 100.0
                                            ));
                                        });
                                    });
                                });
                            }
                        });
                    });
                });
                let accent = ui.theme().accent;
                ui.keyed("changes", |ui| {
                    ui.label(
                        Label::new(format!(
                            "{} change{}",
                            self.changes,
                            if self.changes == 1 { "" } else { "s" }
                        ))
                        .style(Style {
                            foreground: Some(accent),
                            ..Style::default()
                        }),
                    );
                });
            });
        });
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = Dials {
        dials: [
            ("Gain", Dial::new(0.2)),
            ("Tone", Dial::new(0.55)),
            ("Mix", Dial::new(0.9)),
        ],
        enabled: true,
        changes: 0,
    };
    run(
        AppOptions {
            title: "Dial widget".into(),
            size: Size::new(560.0, 420.0),
            ..AppOptions::default()
        },
        app,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere::{Primitive, Theme};
    use glassmere_testing::Harness;

    fn dials() -> Dials {
        Dials {
            dials: [
                ("Gain", Dial::new(0.2)),
                ("Tone", Dial::new(0.55)),
                ("Mix", Dial::new(0.9)),
            ],
            enabled: true,
            changes: 0,
        }
    }

    #[test]
    fn the_smallest_window_reaches_the_whole_page() {
        let harness = Harness::app(Size::new(480.0, 360.0), dials());
        let root = harness.context().root();
        let page = harness.context().node(root).unwrap().children[0];
        let scroll = harness.context().node(page).unwrap().scroll;
        let changes = harness.bounds(harness.by_label("0 changes"));
        let reach = 360.0 + scroll.map_or(0.0, |scroll| scroll.maximum);
        assert!(changes.y + changes.height <= reach, "{changes:?}");
    }

    #[test]
    fn the_change_count_is_readable_in_the_light_theme() {
        let mut context = glassmere::Context::new();
        context.set_theme(Theme::light());
        let mut driver = glassmere::AppDriver::<Msg>::new(|| true);
        let size = Size::new(560.0, 420.0);
        let mut measurer = glassmere::MonospaceMeasurer;
        driver.frame(&mut dials(), &mut context, size, &mut measurer);
        let color = context
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::Text { text, color, .. } | Primitive::StyledText { text, color, .. }
                    if text == "0 changes" =>
                {
                    Some(*color)
                }
                _ => None,
            })
            .expect("the count is painted");
        let ratio = color.contrast_ratio(Theme::light().window);
        assert!(ratio >= 4.5, "{color:?} is {ratio:.2} : 1");
    }
}
