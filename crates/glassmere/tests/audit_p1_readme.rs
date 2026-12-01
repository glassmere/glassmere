//! Pins what the README's opening snippet and its "Why this shape" table say:
//! the snippet compiles and works, a quiet frame does not run the view, an
//! unchanged declaration skips layout and paint, a changed label damages only
//! itself, and focus, undo history and a scroll offset survive a redeclaration.

use glassmere::{App, AppOptions, Button, Effects, Style, Ui, run};
use glassmere_scene::Size;
use glassmere_testing::Harness;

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
}

/// The README's `main`, compiled and never called.
#[allow(dead_code)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    run(AppOptions::default(), Counter { count: 0 })
}

#[test]
fn readme_counter_counts_and_only_declares_when_it_must() {
    let mut harness = Harness::app(Size::new(400.0, 300.0), Counter { count: 0 });
    harness.by_label("Count: 0");
    // Nothing happened: the view does not run again.
    assert!(!harness.run().declared);
    let stats = harness.click(harness.by_label("Increase"));
    assert!(stats.declared);
    assert_eq!(stats.messages, 1);
    harness.by_label("Count: 1");
}

#[test]
fn an_unchanged_declaration_skips_layout_and_paint() {
    let mut harness = Harness::app(Size::new(400.0, 300.0), Counter { count: 0 });
    // The next batch declares the view although nothing it reads changed.
    harness.app_mut();
    let stats = harness.run();
    assert!(stats.declared);
    assert_eq!(stats.layout_passes, 0);
    assert!(!stats.scene_rebuilt);
    assert_eq!(stats.paint_nodes, 0);
}

#[derive(Clone)]
enum Note {
    Count,
    Text(String),
    Hide,
}

struct Notes {
    count: u32,
    text: String,
    banner: bool,
}

impl App for Notes {
    type Message = Note;

    fn update(&mut self, message: Note, _: &mut Effects<'_, Note>) {
        match message {
            Note::Count => self.count += 1,
            Note::Text(text) => self.text = text,
            Note::Hide => self.banner = false,
        }
    }

    fn view(&self, ui: &mut Ui<'_, Note>) {
        ui.column(Style::default(), |ui| {
            if self.banner {
                ui.label("Banner");
            }
            ui.keyed("count", |ui| ui.label(format!("Clicked {}", self.count)));
            ui.button(Button::new("Count").on_click(Note::Count));
            ui.button(Button::new("Hide").on_click(Note::Hide));
            ui.text_input("Name", &self.text, Note::Text);
            ui.scroll(
                Style {
                    height: glassmere::Length::Px(60.0),
                    ..Style::default()
                },
                |ui| {
                    for index in 0..30 {
                        ui.keyed(format!("row{index}"), |ui| ui.label(format!("Row {index}")));
                    }
                },
            );
        });
    }
}

fn notes() -> Harness<Notes> {
    Harness::app(
        Size::new(400.0, 400.0),
        Notes {
            count: 0,
            text: String::new(),
            banner: true,
        },
    )
}

#[test]
fn a_changed_label_damages_that_label_and_not_the_window() {
    let mut harness = notes();
    harness.send(Note::Count);
    let label = harness.context().node(harness.by_label("Clicked 1")).unwrap();
    let damage = harness.context().damage_regions().to_vec();
    assert_eq!(damage.len(), 1, "{damage:?}");
    let area = damage[0].width * damage[0].height;
    assert!(area < 400.0 * 400.0 / 4.0, "{damage:?}");
    assert!(damage[0].x <= label.bounds.x && damage[0].y <= label.bounds.y);
    assert!(
        damage[0].x + damage[0].width >= label.bounds.x + label.bounds.width
            && damage[0].y + damage[0].height >= label.bounds.y + label.bounds.height
    );
}

#[test]
fn focus_undo_history_and_scroll_offset_survive_redeclaration() {
    let mut harness = notes();
    let field = harness.by_label("Name");
    harness.focus(field);
    harness.type_text("a");
    harness.type_text("b");
    assert_eq!(harness.state().text, "ab");

    harness.event(glassmere::Event::PointerMoved(glassmere_scene::Point {
        x: 10.0,
        y: harness
            .context()
            .node(harness.by_label("Row 0"))
            .unwrap()
            .bounds
            .y
            + 5.0,
    }));
    harness.event(glassmere::Event::Scroll {
        delta_x: 0.0,
        delta_y: 30.0,
    });
    harness.run();
    let scroll_of = |harness: &Harness<Notes>| {
        harness
            .context()
            .snapshots()
            .iter()
            .filter_map(|node| node.scroll)
            .map(|scroll| scroll.offset)
            .fold(0.0_f32, f32::max)
    };
    let offset = scroll_of(&harness);
    assert!(offset > 0.0);

    // Several redeclarations, one of which removes a widget declared before
    // the text field.
    harness.send(Note::Count);
    harness.send(Note::Hide);
    assert!(harness.query_label("Banner").is_none());
    assert_eq!(harness.context().focused(), Some(harness.by_label("Name")));
    assert_eq!(scroll_of(&harness), offset);
    harness.focus(harness.by_label("Name"));
    harness.context_event_undo();
}

trait UndoExt {
    fn context_event_undo(&mut self);
}

impl UndoExt for Harness<Notes> {
    fn context_event_undo(&mut self) {
        self.event(glassmere::Event::Text(glassmere::TextEdit::Undo));
        self.run();
        assert!(self.state().text.len() < 2, "{:?}", self.state().text);
    }
}
