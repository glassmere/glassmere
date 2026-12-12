//! What the documentation of `UiEvent` and `EventArea` says reaches an area or
//! a widget of the application's own, in whose coordinates, and what an area
//! that consumes keeps from whom.
use glassmere_core::{
    Action, App, AreaBuilder, Button, CustomWidget, Effects, Event, EventArea, Key, Modifiers,
    NodeId, PointerButton, Role, Semantics, Style, TextEdit, Ui, UiEvent, WidgetBuilder,
};
use glassmere_scene::{Point, Size};
use glassmere_testing::Harness;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Outer(UiEvent),
    Inner(UiEvent),
    Widget(UiEvent),
    Inside,
    Beside,
    WidgetClicked,
}

#[derive(Default)]
struct Page {
    outer: EventArea,
    inner: EventArea,
    /// A widget of the application's own that listens to this.
    widget: Option<EventArea>,
    /// Whether that widget also sends a message for a click.
    click: bool,
    heard: Vec<Msg>,
}

impl App for Page {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        self.heard.push(message);
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let outer = AreaBuilder::new(self.outer).on_event(|e| Some(Msg::Outer(e)));
        let inner = AreaBuilder::new(self.inner).on_event(|e| Some(Msg::Inner(e)));
        ui.event_area(Style::default().padding(20.0), outer, |ui| {
            ui.event_area(Style::default().padding(10.0), inner, |ui| {
                ui.button(Button::new("Inside").on_click(Msg::Inside));
                ui.label("Plain");
            });
            ui.button(Button::new("Beside").on_click(Msg::Beside));
            if let Some(input) = self.widget {
                let mut widget =
                    WidgetBuilder::new(move |_: &glassmere_core::WidgetInput| CustomWidget {
                        size: Size::new(60.0, 30.0),
                        semantics: Semantics {
                            role: Role::Button,
                            label: "Own".into(),
                            focusable: true,
                            ..Semantics::default()
                        },
                        primitives: Vec::new(),
                        input,
                        ..CustomWidget::default()
                    })
                    .on_event(|e| Some(Msg::Widget(e)));
                if self.click {
                    widget = widget.on_click(Msg::WidgetClicked);
                }
                ui.widget(Style::default(), widget);
            }
        });
    }
}

fn started(page: Page) -> Harness<Page> {
    let mut ui = Harness::app(Size::new(400.0, 300.0), page);
    ui.run();
    ui
}

fn inner_area(ui: &Harness<Page>) -> NodeId {
    // The area is the parent of the button.
    ui.context()
        .node(ui.by_label("Inside"))
        .unwrap()
        .parent
        .unwrap()
}

fn local(ui: &Harness<Page>, node: NodeId, x: f32, y: f32) -> Point {
    let b = ui.context().node(node).unwrap().bounds;
    Point {
        x: x - b.x,
        y: y - b.y,
    }
}

fn pointer(ui: &mut Harness<Page>, event: Event) {
    ui.event(event);
    ui.run();
}

fn inner(page: &Harness<Page>) -> Vec<UiEvent> {
    page.state()
        .heard
        .iter()
        .filter_map(|m| match m {
            Msg::Inner(e) => Some(e.clone()),
            _ => None,
        })
        .collect()
}

fn outer(page: &Harness<Page>) -> Vec<UiEvent> {
    page.state()
        .heard
        .iter()
        .filter_map(|m| match m {
            Msg::Outer(e) => Some(e.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn pointer_events_are_in_the_areas_own_coordinates() {
    let mut ui = started(Page {
        inner: EventArea::pointer(),
        ..Page::default()
    });
    let area = inner_area(&ui);
    let b = ui.context().node(area).unwrap().bounds;
    // Over the plain label, which takes no pointer of its own.
    let label = ui.context().node(ui.by_label("Plain")).unwrap().bounds;
    let (x, y) = (label.x + 3.0, label.y + 2.0);
    assert!(b.x > 0.0 && b.y > 0.0);
    pointer(&mut ui, Event::pointer_moved(Point { x, y }));
    pointer(&mut ui, Event::pointer_down());
    pointer(&mut ui, Event::pointer_up());
    let at = local(&ui, area, x, y);
    assert_eq!(inner(&ui), [heard_moved(at), heard_down(at), heard_up(at)]);
}

#[test]
fn a_press_on_a_control_holds_the_pointer_for_the_area_it_began_in() {
    let mut ui = started(Page {
        inner: EventArea::pointer(),
        ..Page::default()
    });
    let area = inner_area(&ui);
    let button = ui.by_label("Inside");
    let b = ui.context().node(button).unwrap().bounds;
    pointer(
        &mut ui,
        Event::pointer_moved(Point {
            x: b.x + 4.0,
            y: b.y + 4.0,
        }),
    );
    pointer(&mut ui, Event::pointer_down());
    ui.app_mut().heard.clear();
    // Far outside the area.
    pointer(&mut ui, Event::pointer_moved(Point { x: 390.0, y: 290.0 }));
    pointer(&mut ui, Event::pointer_up());
    let at = local(&ui, area, 390.0, 290.0);
    assert_eq!(inner(&ui), [heard_moved(at), heard_up(at)]);
}

#[test]
fn a_press_on_plain_content_does_not_hold_the_pointer() {
    let mut ui = started(Page {
        inner: EventArea::pointer(),
        ..Page::default()
    });
    let label = ui.context().node(ui.by_label("Plain")).unwrap().bounds;
    pointer(
        &mut ui,
        Event::pointer_moved(Point {
            x: label.x + 3.0,
            y: label.y + 2.0,
        }),
    );
    pointer(&mut ui, Event::pointer_down());
    ui.app_mut().heard.clear();
    pointer(&mut ui, Event::pointer_moved(Point { x: 390.0, y: 290.0 }));
    pointer(&mut ui, Event::pointer_up());
    assert_eq!(inner(&ui), []);
}

#[test]
fn keys_reach_an_area_only_while_the_focus_is_inside_it() {
    let mut ui = started(Page {
        inner: EventArea::keyboard(),
        ..Page::default()
    });
    let inside = ui.by_label("Inside");
    let beside = ui.by_label("Beside");
    ui.focus(beside);
    ui.press(Key::ArrowDown);
    assert_eq!(inner(&ui), []);
    ui.focus(inside);
    ui.press_shift(Key::ArrowDown);
    assert_eq!(
        inner(&ui),
        [UiEvent::Key {
            key: Key::ArrowDown,
            modifiers: Modifiers {
                shift: true,
                ..Modifiers::default()
            },
        }]
    );
}

#[test]
fn text_is_an_insertion_and_a_commit_from_an_input_method_is_not_reported() {
    let mut ui = started(Page {
        inner: EventArea::keyboard(),
        ..Page::default()
    });
    ui.focus(ui.by_label("Inside"));
    ui.type_text("ab");
    ui.event(Event::Text(TextEdit::Commit("cd".into())));
    ui.event(Event::Text(TextEdit::Backspace { word: false }));
    ui.run();
    assert_eq!(inner(&ui), [UiEvent::Text("ab".into())]);
}

#[test]
fn a_capturing_area_that_consumes_keeps_keys_from_the_widgets_but_not_tab_or_escape() {
    let mut ui = started(Page {
        inner: EventArea::keyboard().capturing().consuming(),
        ..Page::default()
    });
    let inside = ui.by_label("Inside");
    let beside = ui.by_label("Beside");
    ui.focus(inside);
    // Enter would press the focused button.
    ui.press(Key::Enter);
    assert!(!ui.state().heard.contains(&Msg::Inside));
    // Tab and Escape still reach the widgets: the focus moves on.
    ui.press(Key::Tab);
    assert_eq!(ui.context().focused(), Some(beside));
    ui.focus(inside);
    ui.press(Key::Escape);
    assert_eq!(
        inner(&ui),
        [
            UiEvent::Key {
                key: Key::Enter,
                modifiers: Modifiers::default(),
            },
            UiEvent::Key {
                key: Key::Tab,
                modifiers: Modifiers::default(),
            },
            UiEvent::Key {
                key: Key::Escape,
                modifiers: Modifiers::default(),
            },
        ]
    );
    // And without capturing, the button is pressed.
    let mut ui = started(Page {
        inner: EventArea::keyboard().consuming(),
        ..Page::default()
    });
    ui.focus(ui.by_label("Inside"));
    ui.press(Key::Enter);
    assert!(ui.state().heard.contains(&Msg::Inside));
}

#[test]
fn an_area_that_does_not_capture_keeps_the_event_from_areas_further_out_not_from_widgets() {
    let mut ui = started(Page {
        outer: EventArea::pointer(),
        inner: EventArea::pointer().consuming(),
        ..Page::default()
    });
    ui.click(ui.by_label("Inside"));
    assert!(ui.state().heard.contains(&Msg::Inside));
    assert!(!inner(&ui).is_empty());
    assert_eq!(outer(&ui), []);

    // Without consuming, the outer area hears it too.
    let mut ui = started(Page {
        outer: EventArea::pointer(),
        inner: EventArea::pointer(),
        ..Page::default()
    });
    ui.click(ui.by_label("Inside"));
    assert!(!outer(&ui).is_empty());
}

#[test]
fn a_capturing_area_that_consumes_keeps_pointer_events_from_the_widgets_inside() {
    let mut ui = started(Page {
        outer: EventArea::pointer(),
        inner: EventArea::pointer().capturing().consuming(),
        ..Page::default()
    });
    ui.click(ui.by_label("Inside"));
    assert!(!ui.state().heard.contains(&Msg::Inside));
    assert!(!inner(&ui).is_empty());
    assert_eq!(outer(&ui), []);
}

#[test]
fn a_widget_of_the_applications_own_cannot_keep_pointer_events_from_what_is_under_it() {
    let own = EventArea {
        pointer: true,
        capture: true,
        consume: true,
        ..EventArea::default()
    };
    // An area around it that listens, to see that it still hears the pointer.
    let mut ui = started(Page {
        outer: EventArea::pointer(),
        widget: Some(own),
        click: true,
        ..Page::default()
    });
    let node = ui.by_label("Own");
    ui.click(node);
    assert!(
        outer(&ui)
            .iter()
            .any(|event| matches!(event, UiEvent::PointerDown { .. })),
        "{:?}",
        ui.state().heard
    );
    // Its own click still came, along with the pointer events.
    assert!(ui.state().heard.contains(&Msg::WidgetClicked));
    let widget: Vec<_> = ui
        .state()
        .heard
        .iter()
        .filter(|m| matches!(m, Msg::Widget(_)))
        .collect();
    assert_eq!(widget.len(), 3, "move, down and up: {widget:?}");
}

#[test]
fn scrolling_reaches_an_area_only_with_the_pointer_over_it() {
    let mut ui = started(Page {
        inner: EventArea::scroll(),
        ..Page::default()
    });
    let label = ui.context().node(ui.by_label("Plain")).unwrap().bounds;
    pointer(
        &mut ui,
        Event::pointer_moved(Point {
            x: label.x + 2.0,
            y: label.y + 2.0,
        }),
    );
    let scroll = Event::scroll(-3.0, 5.0);
    pointer(&mut ui, scroll.clone());
    pointer(&mut ui, Event::pointer_moved(Point { x: 390.0, y: 290.0 }));
    pointer(&mut ui, scroll);
    assert_eq!(
        inner(&ui),
        [UiEvent::Scroll {
            delta_x: -3.0,
            delta_y: 5.0,
            modifiers: Modifiers::default(),
        }]
    );
}

#[test]
fn a_widget_hears_activate_for_the_keyboard_and_the_action_but_not_for_a_click() {
    let own = EventArea::default();
    let mut ui = started(Page {
        widget: Some(own),
        ..Page::default()
    });
    let node = ui.by_label("Own");
    ui.click(node);
    assert!(!ui.state().heard.contains(&Msg::Widget(UiEvent::Activate)));
    ui.focus(node);
    ui.press(Key::Enter);
    ui.action(node, Action::Activate);
    ui.run();
    let count = ui
        .state()
        .heard
        .iter()
        .filter(|m| **m == Msg::Widget(UiEvent::Activate))
        .count();
    assert_eq!(count, 2);
}

/// What an area hears of a press of the primary button with no modifier held.
fn heard_down(position: Point) -> UiEvent {
    UiEvent::PointerDown {
        position,
        button: PointerButton::Primary,
        modifiers: Modifiers::default(),
    }
}

/// What an area hears of the release of the primary button.
fn heard_up(position: Point) -> UiEvent {
    UiEvent::PointerUp {
        position,
        button: PointerButton::Primary,
        modifiers: Modifiers::default(),
    }
}

/// What an area hears of the pointer moving, with no modifier held.
fn heard_moved(position: Point) -> UiEvent {
    UiEvent::PointerMoved {
        position,
        modifiers: Modifiers::default(),
    }
}
