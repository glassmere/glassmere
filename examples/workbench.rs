//! The architecture workbench: `Component`s with state of their own, a widget
//! the application paints, and a worker thread that sends messages through a
//! `MessageSender`.
//! Run it with `cargo run -p glassmere-examples --example workbench`.
#![expect(clippy::print_stdout, reason = "an example reports on standard output")]
use glassmere::{
    App, AppOptions, Button, Color, Component, CustomWidget, Effects, FocusScope, Label, Length,
    MessageSender, Primitive, Rect, Role, Semantics, Size, Style, TextWrap, Ui, WidgetBuilder,
    WidgetInput, WindowCommand, run,
};
use std::{sync::mpsc::Sender, time::Duration};

struct Counter {
    name: &'static str,
    value: u32,
}

#[derive(Clone)]
struct Increase;

impl Component for Counter {
    type Message = Increase;

    fn update(&mut self, _: Increase, _: &mut Effects<'_, Increase>) {
        self.value += 1;
    }

    fn view(&self, ui: &mut Ui<'_, Increase>) {
        ui.label(format!("{} count: {}", self.name, self.value));
        ui.button(Button::new(format!("Increase {}", self.name)).on_click(Increase));
    }
}

#[derive(Clone)]
enum Message {
    Left(Increase),
    Right(Increase),
    Select(usize),
    Custom,
    Tick(u32),
}

struct Workbench {
    smoke: bool,
    /// Hands the worker's channel to `main`, which checks that it is turned
    /// away once the event loop has closed.
    closed_probe: Sender<MessageSender<u32>>,
    left: Counter,
    right: Counter,
    custom_count: u32,
    selection: String,
    tick: u32,
}

impl App for Workbench {
    type Message = Message;

    fn init(&mut self, effects: &mut Effects<'_, Message>) {
        if self.smoke {
            println!("WAKE_UPDATE {}", self.tick);
        }
        let sender = effects.channel(16, Message::Tick);
        self.closed_probe.send(sender.clone()).unwrap();
        let smoke = self.smoke;
        std::thread::spawn(move || {
            for value in 1..=if smoke { 3 } else { 3600 } {
                std::thread::sleep(Duration::from_millis(if smoke { 150 } else { 1000 }));
                if sender.send_blocking(value).is_err() {
                    break;
                }
            }
        });
    }

    fn update(&mut self, message: Message, effects: &mut Effects<'_, Message>) {
        match message {
            Message::Left(message) => self.left.update(message, &mut effects.map(Message::Left)),
            Message::Right(message) => self.right.update(message, &mut effects.map(Message::Right)),
            Message::Select(index) => self.selection = format!("{index:03}"),
            Message::Custom => self.custom_count += 1,
            Message::Tick(tick) => {
                self.tick = tick;
                if self.smoke {
                    println!("WAKE_UPDATE {tick}");
                    if tick == 3 {
                        println!("WAKE_SMOKE_OK");
                        effects.window_command(WindowCommand::Close);
                    }
                }
            }
        }
    }

    fn view(&self, ui: &mut Ui<'_, Message>) {
        let tick = self.tick;
        let page = Style {
            padding: 28.0,
            gap: 16.0,
            width: Length::Percent(1.0),
            height: Length::Percent(1.0),
            ..Style::default()
        };
        // Text that wraps in a narrow window instead of running out of it.
        let wrapped = Style {
            width: Length::Percent(1.0),
            wrap: TextWrap::Word,
            ..Style::default()
        };
        let rows = Style {
            width: Length::Percent(1.0),
            height: Length::Px(240.0),
            padding: 8.0,
            background: Some(ui.theme().surface),
            ..Style::default()
        };
        let row_button = Style {
            width: Length::Percent(0.97),
            height: Length::Px(36.0),
            padding: 7.0,
            ..Style::button()
        };
        // A scroll view, so that a window shorter than the page can reach its end.
        ui.scroll(page, |ui| {
            ui.label(Label::new("Architecture workbench").style(Style {
                font_size: Some(28.0),
                ..wrapped.clone()
            }));
            ui.label(format!("Background updates: {tick}"));
            ui.label(
                Label::new(
                    "Wheel to scroll. Tab and the arrows move between the rows and keep the \
                     focused one in view; so do Page Up and Page Down, and Home and End go to \
                     the first and the last row.",
                )
                .style(wrapped.clone()),
            );
            ui.row(Style::default().gap(36.0).wrap_items(true), |ui| {
                ui.component(Style::default(), &self.left, Message::Left);
                ui.component(Style::default(), &self.right, Message::Right);
            });
            let custom_count = self.custom_count;
            ui.widget(
                Style::default(),
                WidgetBuilder::new(move |_: &WidgetInput| custom_action(custom_count))
                    .on_click(Message::Custom),
            );
            ui.button(Button::new("Unavailable action").enabled(false));
            ui.label(format!("Selected row: {}", self.selection));
            ui.scroll(rows, |ui| {
                // The arrows, Page Up and Page Down, Home and End move focus
                // from row to row, and focus brings its row into view; without
                // the scope they scroll the list away from the focused row.
                let arrows = FocusScope {
                    arrows: true,
                    ..FocusScope::default()
                };
                ui.focus_scope(
                    arrows,
                    Style::default().width(Length::Percent(1.0)).gap(4.0),
                    |ui| {
                    for index in 0..250 {
                        ui.keyed(index.to_string(), |ui| {
                            ui.button(
                                Button::new(format!("Row {index:03}"))
                                    .style(row_button.clone())
                                    .on_click(Message::Select(index)),
                            )
                        });
                    }
                });
            });
            ui.label(
                Label::new(
                    "Native accessibility shares the same IDs and actions as pointer and keyboard input.",
                )
                .style(Style {
                    font_size: Some(13.0),
                    ..wrapped
                }),
            );
        });
    }
}

fn custom_action(count: u32) -> CustomWidget {
    CustomWidget {
        size: Size::new(230.0, 44.0),
        semantics: Semantics {
            role: Role::Button,
            label: format!("Custom action: {count}"),
            focusable: true,
            ..Semantics::default()
        },
        primitives: vec![
            Primitive::Quad {
                rect: Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 230.0,
                    height: 44.0,
                },
                color: Color::rgb(22, 105, 99),
                radius: 8.0,
            },
            Primitive::Text {
                rect: Rect {
                    x: 12.0,
                    y: 10.0,
                    width: 205.0,
                    height: 30.0,
                },
                text: format!("Custom action: {count}"),
                font_size: 16.0,
                color: Color::WHITE,
            },
        ],
        ..CustomWidget::default()
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let (closed_probe, probe) = std::sync::mpsc::channel();
    run(
        AppOptions {
            title: "Glassmere / Architecture workbench".into(),
            size: Size::new(920.0, 820.0),
            ..AppOptions::default()
        },
        Workbench {
            smoke,
            closed_probe,
            left: Counter {
                name: "left",
                value: 0,
            },
            right: Counter {
                name: "right",
                value: 10,
            },
            custom_count: 0,
            selection: String::from("none"),
            tick: 0,
        },
    )?;
    if smoke {
        let sender = probe.recv()?;
        assert!(!sender.wake(), "closed event loop must reject wakeups");
        println!("WAKE_CLOSED_OK");
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/reachable/mod.rs"]
mod reachable;

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere::{Event, Key, Point};
    use glassmere_testing::Harness;
    use std::sync::mpsc::Receiver;

    /// The workbench in a window of `size`, and the end of the channel that
    /// `init` hands the worker's sender to, which has to stay open.
    fn workbench(size: Size) -> (Harness<Workbench>, Receiver<MessageSender<u32>>) {
        let (closed_probe, probe) = std::sync::mpsc::channel();
        let mut harness = Harness::app(
            size,
            Workbench {
                smoke: false,
                closed_probe,
                left: Counter {
                    name: "left",
                    value: 0,
                },
                right: Counter {
                    name: "right",
                    value: 10,
                },
                custom_count: 0,
                selection: String::from("none"),
                tick: 0,
            },
        );
        harness.run();
        (harness, probe)
    }

    #[test]
    fn the_default_window_shows_the_whole_page() {
        let (harness, _probe) = workbench(Size::new(920.0, 820.0));
        assert_eq!(reachable::scroll(harness.context()).maximum, 0.0);
        assert_eq!(
            reachable::out_of_reach(harness.context()),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_tiny_window_scrolls_to_the_heading_the_hint_and_the_footer() {
        let (mut harness, _probe) = workbench(Size::new(320.0, 240.0));
        assert_eq!(
            reachable::out_of_reach(harness.context()),
            Vec::<String>::new()
        );
        // The heading and the hint wrap instead of running out of the window.
        for text in ["Architecture workbench", "Wheel to scroll."] {
            let label = harness
                .context()
                .snapshots()
                .into_iter()
                .find(|node| node.semantics.label.starts_with(text))
                .unwrap_or_else(|| panic!("no label starts with {text:?}"));
            assert!(
                label.bounds.width <= 320.0 - 56.0 + 0.5,
                "{text} is {} wide",
                label.bounds.width
            );
        }
        reachable::scroll_to_end(&mut harness);
        let footer = harness.by_label(
            "Native accessibility shares the same IDs and actions as pointer and keyboard input.",
        );
        assert!(harness.bounds(footer).y + harness.bounds(footer).height <= 240.0);
    }

    #[test]
    fn only_a_press_released_on_the_custom_action_where_it_began_counts() {
        let (mut harness, _probe) = workbench(Size::new(920.0, 820.0));
        let action = harness.center(harness.by_label("Custom action: 0"));
        // A press that began beside it.
        harness.event(Event::pointer_moved(Point { x: 1.0, y: 1.0 }));
        harness.event(Event::pointer_down());
        harness.event(Event::pointer_moved(action));
        harness.event(Event::pointer_up());
        // A press the window's lost focus ended.
        harness.event(Event::pointer_down());
        harness.event(Event::FocusLost);
        harness.run();
        harness.click(harness.by_label("Custom action: 0"));
        harness.by_label("Custom action: 1");
    }

    #[test]
    fn the_arrows_move_focus_down_the_rows_and_keep_the_focused_row_in_view() {
        let (mut harness, _probe) = workbench(Size::new(920.0, 820.0));
        harness.focus(harness.by_label("Row 000"));
        for _ in 0..12 {
            harness.press(Key::ArrowDown);
        }
        let row = harness.by_label("Row 012");
        let node = harness.context().node(row).expect("the row is alive");
        assert!(node.focused, "the focus is not on Row 012");
        assert!(
            node.clip.height >= node.bounds.height,
            "Row 012 is cut off: {:?} in {:?}",
            node.bounds,
            node.clip
        );
        // Space acts on the row that is focused, which is the one in view.
        harness.press(Key::Space);
        harness.by_label("Selected row: 012");
    }

    #[test]
    fn page_up_page_down_home_and_end_move_the_focus_and_keep_it_in_view() {
        let (mut harness, _probe) = workbench(Size::new(920.0, 820.0));
        harness.focus(harness.by_label("Row 000"));
        // The focused row is whole in the list, and is the one named.
        let focused_row = |harness: &mut Harness<Workbench>| {
            let id = harness.context().focused().expect("a row has the focus");
            let node = harness.context().node(id).expect("the row is alive");
            assert!(
                node.clip.height >= node.bounds.height,
                "{:?} is cut off: {:?} in {:?}",
                node.semantics.label,
                node.bounds,
                node.clip
            );
            node.semantics.label
        };
        harness.press(Key::PageDown);
        let first_page = focused_row(&mut harness);
        assert_ne!(first_page, "Row 000");
        harness.press(Key::PageDown);
        let second_page = focused_row(&mut harness);
        assert!(second_page > first_page, "{second_page} after {first_page}");
        harness.press(Key::PageUp);
        assert_eq!(focused_row(&mut harness), first_page);
        harness.press(Key::End);
        assert_eq!(focused_row(&mut harness), "Row 249");
        harness.press(Key::Home);
        assert_eq!(focused_row(&mut harness), "Row 000");
        // Space acts on the row that is focused, which is the one in view.
        harness.press(Key::End);
        harness.press(Key::Space);
        harness.by_label("Selected row: 249");
    }
}
