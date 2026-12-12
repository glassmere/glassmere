//! Pins what the README and MIGRATION.md say about behaviour: the opening
//! snippet compiles and works, a quiet frame does not run the view, an
//! unchanged declaration skips layout and paint, a changed label damages only
//! itself, focus, the selection, undo history and a scroll offset survive a
//! redeclaration, a right-to-left row mirrors, and the changes that 0.2 made
//! without a compile error (dock layout comments, the focus ring, scroll
//! containers, the cursor and widgets with a pressed role).

use glassmere::{App, AppOptions, Button, Effects, Primitive, Style, Ui, run};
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
#[allow(dead_code, reason = "compiled and never called")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    run(AppOptions::default(), Counter { count: 0 })?;
    Ok(())
}

/// The README's counter counts, and a batch with no input does not run the view.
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

/// Declaring an unchanged view again lays out and paints nothing.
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

/// A message that changes one label damages one rectangle, around that label.
#[test]
fn a_changed_label_damages_that_label_and_not_the_window() {
    let mut harness = notes();
    harness.send(Note::Count);
    let label = harness
        .context()
        .node(harness.by_label("Clicked 1"))
        .unwrap();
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

/// Focus, the selection, the undo history and a scroll offset survive
/// redeclarations, among them one that removes a widget declared before them.
#[test]
fn focus_undo_history_and_scroll_offset_survive_redeclaration() {
    let mut harness = notes();
    let field = harness.by_label("Name");
    harness.focus(field);
    harness.type_text("a");
    harness.type_text("b");
    assert_eq!(harness.state().text, "ab");

    harness.event(glassmere::Event::pointer_moved(glassmere_scene::Point {
        x: 10.0,
        y: harness
            .context()
            .node(harness.by_label("Row 0"))
            .unwrap()
            .bounds
            .y
            + 5.0,
    }));
    harness.event(glassmere::Event::scroll(0.0, 30.0));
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

    // The selection survives too: select all, redeclare, type over it.
    harness.event(glassmere::Event::Text(glassmere::TextEdit::SelectAll));
    harness.send(Note::Count);
    harness.type_text("z");
    assert_eq!(harness.state().text, "z");

    // And so does the undo history, through all of that.
    // Typing over the selection is one step, and the typing before the
    // redeclarations is another.
    harness.event(glassmere::Event::Text(glassmere::TextEdit::Undo));
    harness.run();
    assert_eq!(harness.state().text, "ab");
    harness.event(glassmere::Event::Text(glassmere::TextEdit::Undo));
    harness.run();
    assert_eq!(harness.state().text, "");
}

use glassmere::{
    Action, Cursor, CustomWidget, DockLayout, EventArea, Key, Role, Semantics, UiEvent,
    WidgetBuilder,
};

/// `//` still starts a comment in a dock layout; a lone `/` is an error on its line.
#[test]
fn a_lone_slash_in_a_dock_layout_is_an_error_naming_its_line() {
    assert!(DockLayout::parse("dock v1 // header\nmain { } // trailing\n").is_ok());
    let error = DockLayout::parse("dock v1\nmain { } / not a comment\n").unwrap_err();
    assert_eq!(error.line, 2);
    assert_eq!(error.message, "a comment starts with `//`");
}

#[derive(Clone, Debug, PartialEq)]
enum Heard {
    Event(UiEvent),
    Clicked,
}

struct Pressed {
    log: Vec<Heard>,
    clicks: bool,
}

impl App for Pressed {
    type Message = Heard;

    fn update(&mut self, message: Heard, _: &mut Effects<'_, Heard>) {
        self.log.push(message);
    }

    fn view(&self, ui: &mut Ui<'_, Heard>) {
        let widget = WidgetBuilder::new(|_: &glassmere::WidgetInput| CustomWidget {
            size: glassmere_scene::Size::new(40.0, 20.0),
            semantics: Semantics {
                role: Role::Checkbox,
                label: "Notify me".into(),
                focusable: true,
                ..Semantics::default()
            },
            input: EventArea {
                pointer: true,
                keyboard: true,
                ..EventArea::default()
            },
            ..CustomWidget::default()
        });
        if self.clicks {
            ui.widget(Style::default(), widget.on_click(Heard::Clicked));
        } else {
            ui.widget(
                Style::default(),
                widget.on_event(|event| Some(Heard::Event(event))),
            );
        }
    }
}

/// A widget with the role of a checkbox is pressed like a button: Enter
/// and Space activate it, and a widget that listens hears the key and then
/// `Activate`; with `on_click` it is told once.
#[test]
fn a_widget_with_a_pressed_role_is_activated_by_enter_and_space() {
    let mut harness = Harness::app(
        Size::new(200.0, 100.0),
        Pressed {
            log: Vec::new(),
            clicks: false,
        },
    );
    let widget = harness.by_label("Notify me");
    harness.focus(widget);
    harness.press(Key::Enter);
    harness.press(Key::Space);
    let heard = &harness.state().log;
    let activations = heard
        .iter()
        .filter(|heard| **heard == Heard::Event(UiEvent::Activate))
        .count();
    assert_eq!(activations, 2, "{heard:?}");
    for pair in [Key::Enter, Key::Space] {
        let key = heard
            .iter()
            .position(
                |heard| matches!(heard, Heard::Event(UiEvent::Key { key, .. }) if *key == pair),
            )
            .unwrap();
        assert_eq!(heard[key + 1], Heard::Event(UiEvent::Activate), "{heard:?}");
    }

    let mut harness = Harness::app(
        Size::new(200.0, 100.0),
        Pressed {
            log: Vec::new(),
            clicks: true,
        },
    );
    let widget = harness.by_label("Notify me");
    harness.click(widget);
    harness.press(Key::Enter);
    harness.press(Key::Space);
    assert_eq!(harness.state().log, vec![Heard::Clicked; 3]);
}

#[derive(Clone)]
struct Nothing;

struct Views {
    tall: bool,
}

impl App for Views {
    type Message = Nothing;

    fn update(&mut self, _: Nothing, _: &mut Effects<'_, Nothing>) {}

    fn view(&self, ui: &mut Ui<'_, Nothing>) {
        let height = if self.tall { 400.0 } else { 20.0 };
        ui.keyed("page", |ui| {
            ui.column(Style::default(), |ui| {
                ui.keyed("area", |ui| {
                    ui.scroll(
                        Style {
                            height: glassmere::Length::Px(100.0),
                            ..Style::default()
                        },
                        |ui| {
                            ui.container(
                                Style {
                                    height: glassmere::Length::Px(height),
                                    ..Style::default()
                                },
                                |ui| ui.label("Inside"),
                            );
                        },
                    );
                });
                ui.keyed("plain", |ui| {
                    ui.button(Button::new("Plain").style(Style::button().focusable(false)));
                });
                ui.keyed("tab", |ui| ui.button("Tab stop"));
            });
        });
    }
}

/// A scroll container takes focus only while it scrolls, shows the arrow
/// where a button shows a hand, and a button that opts out of the focus order
/// keeps its hand.
#[test]
fn a_scroll_container_takes_focus_only_while_it_scrolls_and_shows_the_arrow() {
    let mut harness = Harness::app(Size::new(300.0, 300.0), Views { tall: false });
    let area = harness.find(&["page", "area"]);
    assert!(!harness.action(area, Action::Focus));
    harness.click(area);
    assert_ne!(harness.context().focused(), Some(area));
    harness.press(Key::Tab);
    assert_ne!(harness.context().focused(), Some(area));
    assert_eq!(harness.context().cursor(area), Cursor::Default);
    assert_eq!(
        harness.context().cursor(harness.by_label("Plain")),
        Cursor::Pointer
    );

    harness.app_mut().tall = true;
    harness.run();
    let area = harness.find(&["page", "area"]);
    assert!(harness.action(area, Action::Focus));
    assert_eq!(harness.context().focused(), Some(area));
    let offset = |harness: &Harness<Views>| {
        harness
            .context()
            .node(harness.find(&["page", "area"]))
            .and_then(|node| node.scroll)
            .map_or(0.0, |scroll| scroll.offset)
    };
    assert_eq!(offset(&harness), 0.0);
    harness.press(Key::ArrowDown);
    let after_arrow = offset(&harness);
    assert!(after_arrow > 0.0);
    harness.press(Key::PageDown);
    assert!(offset(&harness) > after_arrow);
    assert_eq!(harness.context().cursor(area), Cursor::Default);
}

fn rings(harness: &Harness<Views>) -> usize {
    let focus = harness.context().theme().focus;
    harness
        .context()
        .scene()
        .primitives
        .iter()
        .filter(|primitive| match primitive {
            Primitive::Quad { color, .. } => *color == focus,
            Primitive::Path {
                stroke: Some(stroke),
                ..
            } => stroke.color == focus,
            _ => false,
        })
        .count()
}

/// The ring of a widget that takes no typed text follows how focus was
/// given: a window shows it before the first press, a click hides it and
/// `Action::Focus` does not bring it back, a key that does something does.
#[test]
fn the_focus_ring_follows_how_focus_was_given() {
    let mut harness = Harness::app(Size::new(300.0, 300.0), Views { tall: false });
    let tab = harness.by_label("Tab stop");
    harness.focus(tab);
    assert!(rings(&harness) > 0, "before the first press");
    harness.click(tab);
    assert_eq!(harness.context().focused(), Some(tab));
    assert_eq!(rings(&harness), 0, "after a click");
    harness.focus(tab);
    assert_eq!(rings(&harness), 0, "Action::Focus does not bring it back");
    harness.press(Key::Tab);
    harness.press_shift(Key::Tab);
    assert_eq!(harness.context().focused(), Some(tab));
    assert!(rings(&harness) > 0, "after a key that did something");
}

struct Mirror {
    rtl: bool,
}

impl App for Mirror {
    type Message = Nothing;

    fn update(&mut self, _: Nothing, _: &mut Effects<'_, Nothing>) {}

    fn view(&self, ui: &mut Ui<'_, Nothing>) {
        let style = Style {
            direction: self.rtl.then_some(glassmere::Direction::Rtl),
            width: glassmere::Length::Px(300.0),
            ..Style::default()
        };
        ui.keyed("row", |ui| {
            ui.row(style, |ui| {
                ui.keyed("first", |ui| ui.label("First"));
                ui.keyed("second", |ui| ui.label("Second"));
            });
        });
    }
}

/// A right-to-left row runs from the right: its first child is on the right of
/// its second, where in a left-to-right row it is on the left.
#[test]
fn a_right_to_left_row_mirrors_its_children() {
    let order = |rtl: bool| {
        let harness = Harness::app(Size::new(400.0, 100.0), Mirror { rtl });
        let x = |key: &str| {
            harness
                .context()
                .node(harness.find(&["row", key]))
                .unwrap()
                .bounds
                .x
        };
        (x("first"), x("second"))
    };
    let (first, second) = order(false);
    assert!(first < second);
    let (first, second) = order(true);
    assert!(first > second);
}
