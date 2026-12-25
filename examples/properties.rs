//! A property grid editing the cards it sits next to. The rows and the
//! messages come from `#[derive(Properties)]` on the card; two more rows are
//! added by hand through the builder, which is what the derive expands to.
//! Tick several cards and the grid edits them together: a property where
//! they differ shows "Mixed", and an edit sets it on all of them. An enum
//! field is a drop-down of its variants, and an `Option` field has a box that
//! sets it.
use glassmere::UiWidgets;
use glassmere::{
    Align, App, AppOptions, Button, Color, Effects, FontFamily, Justify, Label, Length, Properties,
    PropertyChoice, PropertyGridOptions, PropertyGridState, PropertyMsg, Size, Style, TextAlign,
    TextWrap, Ui, run,
};

/// A drop-down of these three, named from the variants.
#[derive(Clone, Copy, Debug, PartialEq, PropertyChoice)]
pub enum Typeface {
    Sans,
    Serif,
    Mono,
}

#[derive(Properties)]
struct Corners {
    #[property(min = 0, max = 60, suffix = " px", default = 16)]
    radius: f64,
    #[property(min = 0, max = 60, suffix = " px", default = 20)]
    padding: f64,
}

#[derive(Properties)]
struct Card {
    #[property(group = "Content")]
    title: String,
    #[property(default = true)]
    bold: bool,
    #[property(default = Typeface::Sans)]
    typeface: Typeface,
    /// Unset keeps the default size.
    #[property(min = 10, max = 40, suffix = " px", default = 18)]
    size: Option<f64>,
    #[property(choices("Start", "Center", "End"))]
    align: usize,
    #[property(
        group = "Layout",
        min = 80,
        max = 420,
        step = 10,
        suffix = " px",
        default = 260
    )]
    width: f64,
    #[property(min = 80, max = 420, step = 10, suffix = " px", default = 140)]
    height: f64,
    #[property(flatten, many)]
    corners: Corners,
    #[property(group = "Appearance", default = Color::rgb(22, 105, 99))]
    fill: Color,
    #[property(default = Color::WHITE)]
    text: Color,
    #[property(min = 0.1, max = 1.0, step = 0.05, default = 1.0)]
    opacity: f64,
    visible: bool,
}

#[derive(Clone, Debug)]
enum Msg {
    Grid(PropertyMsg),
    Card(CardMsg),
    /// A card's tick box: whether the grid edits it.
    Select(usize, bool),
    /// The "Preset" row's button: sets two fields of every chosen card.
    Sunset,
}

struct Gallery {
    state: PropertyGridState,
    cards: [Card; 3],
    selected: [bool; 3],
    last: String,
}

impl App for Gallery {
    type Message = Msg;

    fn update(&mut self, message: Msg, _effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Grid(grid) => self.state.apply(&grid),
            Msg::Card(message) => {
                self.last = format!("{message:?}");
                for card in self.chosen_mut() {
                    card.apply(message.clone());
                }
            }
            Msg::Select(index, on) => self.selected[index] = on,
            Msg::Sunset => {
                self.last = "Preset: sunset".into();
                for card in self.chosen_mut() {
                    card.fill = Color::rgb(232, 120, 72);
                    card.text = Color::rgb(40, 20, 50);
                }
            }
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let chosen: Vec<&Card> = self
            .cards
            .iter()
            .zip(self.selected)
            .filter_map(|(card, on)| on.then_some(card))
            .collect();
        let page = Style {
            padding: 24.0,
            gap: 24.0,
            width: Length::Percent(1.0),
            height: Length::Percent(1.0),
            ..Style::default()
        };
        // A scroll view, so that a window smaller than the cards and the grid
        // can reach all of them.
        ui.scroll(page, |ui| {
            // The grid wraps under the stage when the window is too narrow for
            // both, and the row is as tall as the window at least. The stage
            // is as tall as the row.
            let row = Style {
                width: Length::Percent(1.0),
                min_height: Length::Percent(1.0),
                gap: 24.0,
                wrap_items: true,
                align_items: Align::Stretch,
                ..Style::default()
            };
            ui.row(row, |ui| {
                // No height of its own, so that tall cards make the page
                // scroll instead of being cut off.
                let stage = Style {
                    grow: 1.0,
                    min_width: Length::Px(280.0),
                    radius: 12.0,
                    background: Some(ui.theme().surface),
                    align_items: Align::Center,
                    justify_content: Justify::Center,
                    gap: 16.0,
                    ..Style::default()
                };
                ui.column(stage, |ui| {
                    for (index, card) in self.cards.iter().enumerate() {
                        ui.keyed(format!("card-{index}"), |ui| {
                            let name = format!("Edit card {}", index + 1);
                            ui.checkbox(name, self.selected[index], move |on| {
                                Msg::Select(index, on)
                            });
                            if card.visible {
                                let look = Style {
                                    width: Length::Px(card.width as f32),
                                    max_width: Length::Percent(1.0),
                                    height: Length::Px(card.height as f32),
                                    radius: card.corners.radius as f32,
                                    padding: card.corners.padding as f32,
                                    opacity: card.opacity as f32,
                                    background: Some(card.fill),
                                    foreground: Some(card.text),
                                    font_weight: card.bold.then_some(700),
                                    font_family: Some(match card.typeface {
                                        Typeface::Sans => FontFamily::SansSerif,
                                        Typeface::Serif => FontFamily::Serif,
                                        Typeface::Mono => FontFamily::Monospace,
                                    }),
                                    font_size: card.size.map(|size| size as f32),
                                    justify_content: Justify::Center,
                                    align_items: [Align::Start, Align::Center, Align::End]
                                        [card.align],
                                    ..Style::default()
                                };
                                ui.column(look, |ui| ui.label(card.title.clone()));
                            }
                        });
                    }
                    ui.label(
                        Label::new(format!("Last change: {}", self.last)).style(Style {
                            width: Length::Percent(1.0),
                            wrap: TextWrap::Word,
                            text_align: Some(TextAlign::Center),
                            ..Style::default()
                        }),
                    );
                });

                let options = PropertyGridOptions::new("Card properties")
                    .height(598.0)
                    .style(Style {
                        width: Length::Px(460.0),
                        max_width: Length::Percent(1.0),
                        ..Style::default()
                    });
                ui.property_grid(&self.state, options, Msg::Grid, |grid| {
                    Card::properties_many(&chosen, grid, Msg::Card);
                    // Rows the derive cannot know about: a computed value, which
                    // marks itself mixed by hand, and an action that touches
                    // several fields.
                    grid.group("Extras", |grid| {
                        let length = |card: &&Card| card.title.chars().count();
                        let first = chosen.first().map_or(0, length);
                        grid.mixed(chosen.iter().any(|card| length(card) != first));
                        grid.readonly("Characters", first.to_string());
                        grid.custom("Preset", |ui, label| {
                            ui.button(
                                Button::new(format!("{label}: sunset"))
                                    .enabled(!chosen.is_empty())
                                    .on_click(Msg::Sunset),
                            );
                        });
                    });
                });
            });
        });
    }
}

impl Gallery {
    fn chosen_mut(&mut self) -> impl Iterator<Item = &mut Card> {
        self.cards
            .iter_mut()
            .zip(self.selected)
            .filter_map(|(card, on)| on.then_some(card))
    }
}

fn card(title: &str, width: f64, height: f64, fill: Color) -> Card {
    Card {
        title: title.into(),
        typeface: Typeface::Sans,
        size: None,
        width,
        height,
        corners: Corners {
            radius: 16.0,
            padding: 20.0,
        },
        fill,
        text: Color::WHITE,
        align: 1,
        bold: true,
        visible: true,
        opacity: 1.0,
    }
}

fn gallery() -> Gallery {
    Gallery {
        state: PropertyGridState::default(),
        cards: [
            card("Hello, properties", 260.0, 100.0, Color::rgb(22, 105, 99)),
            Card {
                typeface: Typeface::Serif,
                size: Some(22.0),
                ..card("Second", 200.0, 100.0, Color::rgb(22, 105, 99))
            },
            Card {
                typeface: Typeface::Mono,
                ..card("Third", 160.0, 80.0, Color::rgb(90, 70, 160))
            },
        ],
        selected: [true, true, false],
        last: String::from("nothing yet"),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    run(
        AppOptions {
            title: "Glassmere / Property grid".into(),
            size: Size::new(960.0, 720.0),
            frame_limit: smoke.then_some(3),
            ..AppOptions::default()
        },
        gallery(),
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "tests/reachable/mod.rs"]
mod reachable;

#[cfg(test)]
#[path = "support/light_theme.rs"]
mod light_theme;

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere::Action;
    use glassmere_testing::Harness;

    fn properties(size: Size) -> Harness<Gallery> {
        let mut harness = Harness::app(size, gallery());
        harness.run();
        harness
    }

    #[test]
    fn the_default_window_shows_the_whole_page() {
        let harness = properties(Size::new(960.0, 720.0));
        assert_eq!(reachable::scroll(harness.context()).maximum, 0.0);
        assert_eq!(
            reachable::out_of_reach(harness.context()),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_tiny_window_scrolls_to_every_card_and_the_whole_grid() {
        let mut harness = properties(Size::new(320.0, 240.0));
        assert_eq!(
            reachable::out_of_reach(harness.context()),
            Vec::<String>::new()
        );
        // The stage and the grid stack, and the page scrolls to the end of both.
        assert!(reachable::scroll(harness.context()).maximum > 500.0);
        reachable::scroll_to_end(&mut harness);
        let content = harness.bounds(reachable::page(harness.context()).children[0]);
        assert!(
            content.y + content.height <= 240.0,
            "the content ends at {}",
            content.y + content.height
        );
    }

    #[test]
    fn a_short_window_scrolls_to_the_first_and_the_last_card() {
        // At 960x600 the cards do not fit the stage; the page scrolls to each.
        let mut harness = properties(Size::new(960.0, 600.0));
        for card in ["Edit card 3", "Edit card 1"] {
            let checkbox = harness.by_label(card);
            harness.action(checkbox, Action::ScrollIntoView);
            harness.run();
            let bounds = harness.bounds(checkbox);
            assert!(
                bounds.y >= 0.0 && bounds.y + bounds.height <= 600.0 + 0.5,
                "{card} is at {bounds:?}"
            );
        }
    }

    #[test]
    fn the_preset_needs_a_card_to_act_on() {
        let mut harness = properties(Size::new(960.0, 720.0));
        harness.send(Msg::Select(0, false));
        harness.send(Msg::Select(1, false));
        let disabled = |harness: &Harness<Gallery>| {
            let preset = harness.by_label("Preset: sunset");
            harness.context().node(preset).unwrap().semantics.disabled
        };
        assert!(disabled(&harness), "no card is selected");
        harness.send(Msg::Select(0, true));
        // With a card selected its rows push the button below the fold of
        // the grid, the one thing on this page that scrolls.
        let grid = harness
            .context()
            .snapshots()
            .into_iter()
            .find(|node| node.scroll.is_some_and(|scroll| scroll.maximum > 0.0))
            .expect("the grid scrolls");
        harness.action(grid.id, Action::ScrollBy(100_000.0));
        harness.run();
        assert!(!disabled(&harness), "a card is selected");
    }

    #[test]
    fn the_stage_is_readable_under_the_light_theme() {
        let size = Size::new(960.0, 720.0);
        assert_eq!(
            crate::light_theme::unreadable(gallery(), size),
            Vec::<String>::new()
        );
    }
}
