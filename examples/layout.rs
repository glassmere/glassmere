//! Layout: flex rows and columns, grid tracks with spanning cells and dense
//! flow, alignment and baselines, and a badge widget the application draws.
//! Run it with `cargo run -p glassmere-examples --example layout`.
use glassmere::UiWidgets;
use glassmere::{
    Align, App, AppOptions, AutoFlow, Button, CustomWidget, Effects, GridArea, Justify, Label,
    Length, Primitive, Rect, Role, ScaleToFit, ScrollFade, Semantics, Size, Style, TextInput,
    TextWrap, Theme, Track, TrackSize, Ui, WidgetBuilder, WidgetInput, run,
};

#[derive(Clone)]
enum Msg {
    Name(String),
    Volume(f64),
    Notify(bool),
    Shrink(bool),
}

struct Layout {
    name: String,
    volume: f64,
    notify: bool,
    shrink: bool,
}

impl App for Layout {
    type Message = Msg;

    fn update(&mut self, message: Msg, _effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Name(name) => self.name = name,
            Msg::Volume(volume) => self.volume = volume,
            Msg::Notify(notify) => self.notify = notify,
            Msg::Shrink(shrink) => self.shrink = shrink,
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let theme = ui.theme().clone();
        // Wrapped, so that a long heading does not make the page scroll sideways.
        let heading = Style::default()
            .font_weight(700)
            .wrap(TextWrap::Word)
            .width(Length::Percent(1.0));
        let muted = Style::default()
            .font_size(13.0)
            .foreground(theme.text_muted)
            .wrap(TextWrap::Word)
            .width(Length::Percent(1.0));
        let card = Style::default()
            .background(theme.surface)
            .radius(10.0)
            .padding(12.0)
            .align_items(Align::Center)
            .justify_content(Justify::Center);
        let full = Style::default().width(Length::Percent(1.0));
        let page = full
            .clone()
            .height(Length::Percent(1.0))
            .padding(28.0)
            .gap(18.0);
        ui.scroll(page, |ui| {
            ui.label(Label::new("Layout").style(Style::default().font_size(28.0).font_weight(700)));
            ui.label(
                Label::new(
                    "Grid tracks with auto-placement and explicit areas, min/max constraints, \
                     aspect ratios, alignment and opt-in shrinking. Resize the window to see fr \
                     tracks and percentages respond.",
                )
                .style(muted.clone()),
            );

            grid_gallery(ui, &heading, &card, &full, &theme);
            named_areas(ui, &heading, &card, &full);
            auto_fill(ui, &heading, &card, &full);
            dense_flow(ui, &heading, &card, &full, &theme);
            self.form(ui, &heading, &full);
            alignment(ui, &heading, &full, &theme);
            wrapping(ui, &heading, &full);
            constraints(ui, &heading, &card, &full);
            measuring(ui, &heading);
            room(ui, &heading, &card, &full);
            fitting(ui, &heading, &card, &full);
            self.shrinking(ui, &card, &full);
            scrolling(ui, heading, &card, &full, &theme);
            ui.label(
                Label::new(
                    "Grid, constraints and alignment map onto Taffy; children keep their exact \
                     size unless shrink is set.",
                )
                .style(muted),
            );
        });
    }
}

impl Layout {
    fn form(&self, ui: &mut Ui<'_, Msg>, heading: &Style, full: &Style) {
        let form = full
            .clone()
            .columns(vec![Track::Auto, Track::Fr(1.0)])
            .align_items(Align::Center)
            .gap(10.0);
        let field = Style::button()
            .width(Length::Auto)
            .height(Length::Px(44.0))
            .padding(10.0);
        ui.label(
            Label::new(
                "Form · columns [auto, 1fr], rows centered; auto-width items stretch to their cell",
            )
            .style(heading.clone()),
        );
        ui.grid(form, |ui| {
            ui.label("Name");
            ui.text_input(
                TextInput::new("Name").placeholder("Your name").style(field),
                &self.name,
                Msg::Name,
            );
            ui.label("Volume");
            ui.slider("Volume", self.volume, 0.0..=100.0, 5.0, Msg::Volume);
            ui.label("Notify");
            ui.checkbox("Send notifications", self.notify, Msg::Notify);
        });
    }

    fn shrinking(&self, ui: &mut Ui<'_, Msg>, card: &Style, full: &Style) {
        ui.checkbox(
            "Let the wide children below shrink to fit",
            self.shrink,
            Msg::Shrink,
        );
        let factor = if self.shrink { 1.0 } else { 0.0 };
        ui.row(full.clone().gap(12.0), |ui| {
            let wide = card.clone().width(Length::Px(520.0));
            ui.container(
                wide.clone().min_width(Length::Px(200.0)).shrink(factor),
                |ui| {
                    ui.label("520 px, min 200");
                },
            );
            ui.container(wide.shrink(factor), |ui| {
                ui.label("520 px");
            });
        });
    }
}

fn grid_gallery(ui: &mut Ui<'_, Msg>, heading: &Style, card: &Style, full: &Style, theme: &Theme) {
    let gallery = full
        .clone()
        .columns(vec![Track::repeat(3, vec![Track::Fr(1.0)])])
        .auto_rows(vec![Track::Px(90.0)])
        .align_items(Align::Stretch)
        .gap(12.0);
    ui.label(
        Label::new("Grid gallery · repeat(3, 1fr), 90px implicit rows, one card spans two columns")
            .style(heading.clone()),
    );
    ui.grid(gallery, |ui| {
        for index in 1..=5 {
            ui.keyed(format!("card-{index}"), |ui| {
                ui.container(card.clone(), |ui| {
                    ui.label(format!("Card {index}"));
                });
            });
        }
        let spanning = card
            .clone()
            .area(GridArea::span(1, 3, 2, 1))
            .background(theme.selection);
        ui.container(spanning, |ui| {
            ui.label("area(1, 3, span 2 × 1)");
        });
    });
}

fn named_areas(ui: &mut Ui<'_, Msg>, heading: &Style, card: &Style, full: &Style) {
    ui.label(
        Label::new(
            "Named areas · a head over side and body over a foot, each child placed by name",
        )
        .style(heading.clone()),
    );
    let shell = full
        .clone()
        .columns(vec![Track::Px(120.0), Track::Fr(1.0)])
        .auto_rows(vec![Track::Px(44.0)])
        .areas(["head head", "side body", "foot foot"])
        .align_items(Align::Stretch)
        .row_gap(6.0)
        .column_gap(12.0);
    ui.grid(shell, |ui| {
        for name in ["foot", "body", "side", "head"] {
            ui.keyed(name, |ui| {
                ui.container(card.clone().area_name(name.to_owned()), |ui| {
                    ui.label(name);
                });
            });
        }
    });
}

fn auto_fill(ui: &mut Ui<'_, Msg>, heading: &Style, card: &Style, full: &Style) {
    ui.label(
        Label::new(
            "Auto-fill · repeat(auto-fill, minmax(110px, 1fr)) adds a column whenever \
                     another 110 px fits",
        )
        .style(heading.clone()),
    );
    let tiles = full
        .clone()
        .columns(vec![Track::auto_fill(vec![Track::MinMax(
            TrackSize::Px(110.0),
            TrackSize::Fr(1.0),
        )])])
        .auto_rows(vec![Track::Px(56.0)])
        .gap(10.0);
    ui.grid(tiles, |ui| {
        for index in 1..=7 {
            ui.keyed(format!("tile-{index}"), |ui| {
                ui.container(card.clone(), |ui| {
                    ui.label(format!("Tile {index}"));
                });
            });
        }
    });
}

fn dense_flow(ui: &mut Ui<'_, Msg>, heading: &Style, card: &Style, full: &Style, theme: &Theme) {
    ui.label(
        Label::new("Dense flow · wide cards leave holes and the small ones after them fill them")
            .style(heading.clone()),
    );
    let packed = full
        .clone()
        .columns(vec![Track::repeat(4, vec![Track::Fr(1.0)])])
        .auto_rows(vec![Track::Px(48.0)])
        .auto_flow(AutoFlow::RowDense)
        .gap(10.0);
    ui.grid(packed, |ui| {
        for (index, span) in [1, 3, 2, 1, 1, 3].into_iter().enumerate() {
            let style = card.clone().area(GridArea::auto_span(span, 1));
            let style = if span > 1 {
                style.background(theme.selection)
            } else {
                style
            };
            ui.keyed(format!("packed-{index}"), |ui| {
                ui.container(style, |ui| {
                    ui.label(format!("{index} · span {span}"));
                });
            });
        }
    });
}

fn alignment(ui: &mut Ui<'_, Msg>, heading: &Style, full: &Style, theme: &Theme) {
    let spread = full
        .clone()
        .height(Length::Px(84.0))
        .justify_content(Justify::SpaceBetween)
        .align_items(Align::Center)
        .background(theme.surface)
        .radius(10.0)
        .padding(8.0);
    ui.label(
        Label::new(
            "Alignment · space-between, centered cross axis, one child aligned to the end; \
                     second row aligns text bottoms",
        )
        .style(heading.clone()),
    );
    ui.row(spread, |ui| {
        ui.button("Short");
        ui.button(Button::new("Taller button").style(Style::button().padding(22.0)));
        ui.button(Button::new("align_self(End)").style(Style::button().align_self(Align::End)));
    });
    ui.row(
        Style::default().align_items(Align::Baseline).gap(10.0),
        |ui| {
            ui.label(
                Label::new("Baseline").style(Style::default().font_size(34.0).font_weight(700)),
            );
            ui.label(Label::new("alignment").style(Style::default().font_size(22.0)));
            ui.label(
                Label::new("lines text bottoms up across sizes").style(
                    Style::default()
                        .font_size(14.0)
                        .foreground(theme.text_muted),
                ),
            );
        },
    );
}

fn wrapping(ui: &mut Ui<'_, Msg>, heading: &Style, full: &Style) {
    ui.label(
        Label::new(
            "Wrapping · a row with wrap_items(true) starts a new line when the next \
                     child does not fit, and the gap is between the lines too",
        )
        .style(heading.clone()),
    );
    ui.row(full.clone().gap(8.0).wrap_items(true), |ui| {
        for tag in [
            "layout", "flex", "grid", "margin", "border", "padding", "gap", "wrap", "align",
            "justify", "grow", "shrink", "percent", "offset",
        ] {
            ui.keyed(tag, |ui| {
                ui.container(
                    Style::default().padding(6.0).radius(6.0).border(1.0),
                    |ui| ui.label(tag),
                );
            });
        }
    });
}

fn constraints(ui: &mut Ui<'_, Msg>, heading: &Style, card: &Style, full: &Style) {
    let ratio_card = card
        .clone()
        .min_width(Length::Px(120.0))
        .max_width(Length::Px(260.0))
        .aspect_ratio(16.0 / 9.0);
    ui.label(
        Label::new(
            "Constraints · 16:9 cards bounded by min 120 / max 260 width; a row that \
                     shrinks only when asked",
        )
        .style(heading.clone()),
    );
    ui.row(full.clone().gap(12.0), |ui| {
        for (index, share) in [0.15, 0.3, 0.45].into_iter().enumerate() {
            ui.keyed(format!("ratio-{index}"), |ui| {
                ui.container(ratio_card.clone().width(Length::Percent(share)), |ui| {
                    ui.label(format!("{:.0}% → 16:9", share * 100.0));
                });
            });
        }
    });
}

fn measuring(ui: &mut Ui<'_, Msg>, heading: &Style) {
    ui.label(
        Label::new(
            "Measuring · a badge drawn by the application, sized to its label by \
                     asking the same text measurer the layout uses",
        )
        .style(heading.clone()),
    );
    ui.row(Style::default().gap(8.0), |ui| {
        for text in ["new", "In review", "Waiting for a long-running build"] {
            badge(ui, text);
        }
    });
}

fn room(ui: &mut Ui<'_, Msg>, heading: &Style, card: &Style, full: &Style) {
    ui.label(
        Label::new("Room · responsive_size tells a view the width and height it was given")
            .style(heading.clone()),
    );
    let style = card.clone().height(Length::Px(64.0)).width(full.width);
    ui.responsive_size(style, |ui, size| {
        ui.label(format!(
            "{:.0} × {:.0} inside the padding",
            size.width, size.height
        ));
    });
}

/// A page laid out for one size, drawn smaller where there is less room.
fn fitting(ui: &mut Ui<'_, Msg>, heading: &Style, card: &Style, full: &Style) {
    ui.label(
        Label::new(
            "Scale to fit · a page made for 1200 × 240, drawn as large as it fits, down to half",
        )
        .style(heading.clone()),
    );
    let area = full.clone().height(Length::Px(160.0));
    let page = ScaleToFit::new(Size::new(1200.0, 240.0)).min_scale(0.5);
    ui.scale_to_fit(area, page, |ui| {
        let fill = full.clone().height(Length::Percent(1.0));
        ui.row(fill.gap(16.0).align_items(Align::Stretch), |ui| {
            for (name, value) in [
                ("Orders", "1,284"),
                ("Revenue", "48,210"),
                ("Returns", "31"),
            ] {
                ui.keyed(name, |ui| {
                    ui.column(card.clone().flex(1.0).gap(8.0), |ui| {
                        ui.label(name);
                        let figure = Style::default().font_size(48.0).font_weight(700);
                        ui.label(Label::new(value).style(figure));
                        ui.button("Details");
                    });
                });
            }
        });
    });
}

fn scrolling(ui: &mut Ui<'_, Msg>, heading: Style, card: &Style, full: &Style, theme: &Theme) {
    let strip = full
        .clone()
        .height(Length::Px(104.0))
        .padding(8.0)
        .radius(10.0)
        .background(theme.surface)
        // The cards go away into it where there are more of them.
        .scroll_fade(ScrollFade::new(theme.surface, 48.0));
    // The strip is the surface, so its cards are a step lighter to keep their edges.
    let strip_card = card
        .clone()
        .background(theme.control)
        .width(Length::Px(150.0))
        .height(Length::Px(80.0));
    ui.label(
        Label::new(
            "Scrolling · both axes: Shift+wheel, a touchpad, or arrow keys once the view \
                     has focus",
        )
        .style(heading),
    );
    ui.scroll(strip, |ui| {
        ui.row(Style::default().gap(8.0), |ui| {
            for index in 1..=16 {
                ui.keyed(format!("card-{index}"), |ui| {
                    ui.container(strip_card.clone(), |ui| {
                        ui.label(format!("Card {index}"));
                    });
                });
            }
        });
    });
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    run(
        AppOptions {
            title: "Glassmere / Layout".into(),
            size: Size::new(900.0, 820.0),
            frame_limit: smoke.then_some(3),
            ..AppOptions::default()
        },
        Layout {
            name: String::from("Grace"),
            volume: 65.0,
            notify: false,
            shrink: true,
        },
    )?;
    Ok(())
}

/// A pill with a label, drawn by the application. Its size is the label's, as
/// the layout measures it, plus room around it: no table of glyph widths.
fn badge(ui: &mut Ui<'_, Msg>, text: &str) {
    let style = ui.text_style();
    let label = ui.measure_text(text, &style);
    let size = Size::new(label.width + 24.0, label.height + 10.0);
    let (fill, ink) = (ui.theme().control, ui.theme().text);
    let text = text.to_owned();
    ui.keyed(text.clone(), |ui| {
        ui.widget(
            Style::default(),
            WidgetBuilder::new(move |_: &WidgetInput| CustomWidget {
                size,
                semantics: Semantics {
                    role: Role::Label,
                    label: text.clone(),
                    ..Semantics::default()
                },
                primitives: vec![
                    Primitive::Quad {
                        rect: Rect {
                            x: 0.0,
                            y: 0.0,
                            width: size.width,
                            height: size.height,
                        },
                        color: fill,
                        radius: size.height / 2.0,
                    },
                    Primitive::Text {
                        rect: Rect {
                            x: 12.0,
                            y: 5.0,
                            width: label.width,
                            height: label.height,
                        },
                        text: text.clone(),
                        font_size: style.font_size,
                        color: ink,
                    },
                ],
                ..CustomWidget::default()
            }),
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere::{Key, NodeId};
    use glassmere_testing::Harness;

    /// The strip of cards, the one scroll view that only scrolls sideways.
    fn strip(harness: &Harness<Layout>) -> (NodeId, glassmere::ScrollState) {
        harness
            .context()
            .snapshots()
            .into_iter()
            .filter(|node| node.semantics.role == Role::ScrollView)
            .find_map(|node| {
                node.scroll
                    .filter(|scroll| scroll.maximum == 0.0 && scroll.maximum_x > 0.0)
                    .map(|scroll| (node.id, scroll))
            })
            .expect("the strip scrolls sideways")
    }

    fn figure_size(window: Size) -> f32 {
        let app = Layout {
            name: String::new(),
            volume: 0.0,
            notify: false,
            shrink: true,
        };
        let harness = Harness::app(window, app);
        let mut drawn = harness.context().scene().primitives.iter();
        drawn
            .find_map(|primitive| match primitive {
                Primitive::StyledText { text, style, .. } if text == "1,284" => {
                    Some(style.font_size)
                }
                _ => None,
            })
            .expect("the figure is drawn")
    }

    #[test]
    fn the_fitted_page_follows_the_window_down_to_half() {
        // The page is as wide as the window without the padding of 28.
        for (width, scale) in [(1656.0, 160.0 / 240.0), (776.0, 0.6), (400.0, 0.5)] {
            let size = figure_size(Size::new(width, 3000.0));
            assert!((size - 48.0 * scale).abs() < 0.01, "{width}: {size}");
        }
    }

    #[test]
    fn home_and_end_scroll_the_strip_to_its_ends() {
        let mut harness = Harness::app(
            Size::new(900.0, 820.0),
            Layout {
                name: String::from("Grace"),
                volume: 65.0,
                notify: false,
                shrink: true,
            },
        );
        let (id, scroll) = strip(&harness);
        harness.focus(id);
        harness.press(Key::End);
        assert_eq!(strip(&harness).1.offset_x, scroll.maximum_x);
        harness.press(Key::Home);
        assert_eq!(strip(&harness).1.offset_x, 0.0);
    }
}
