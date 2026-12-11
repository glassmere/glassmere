//! A view the application fills with its own GPU drawing: a hole in the
//! scene where the layout put it, and the events that reach it in its own
//! coordinates.
use glassmere_core::{
    App, Effects, Event, GpuView, Length, Modifiers, PointerButton, Style, TouchPhase, Ui, UiEvent,
};
use glassmere_scene::{Color, Point, Primitive, Size};
use glassmere_testing::Harness;

const VIEW: u64 = 42;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Heard(UiEvent),
}

#[derive(Default)]
struct Page {
    heard: Vec<UiEvent>,
    listens: bool,
    backdrop: bool,
}

impl App for Page {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        let Msg::Heard(event) = message;
        self.heard.push(event);
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.column(Style::default().padding(10.0), |ui| {
            ui.label("Above");
            let mut view = GpuView::new(VIEW)
                .label("Scene")
                .size(Size::new(200.0, 100.0));
            if self.backdrop {
                view = view.backdrop(Color::rgb(1, 2, 3));
            }
            if self.listens {
                view = view.on_event(|event| match event {
                    UiEvent::PointerDown { .. } | UiEvent::PointerUp { .. } => {
                        Some(Msg::Heard(event))
                    }
                    _ => None,
                });
            }
            ui.gpu_view(
                Style::default()
                    .width(Length::Px(200.0))
                    .height(Length::Px(100.0)),
                view,
            );
        });
    }
}

#[test]
fn a_view_without_a_handler_hears_nothing() {
    let mut ui = Harness::app(Size::new(400.0, 300.0), Page::default());
    let node = ui.by_label("Scene");
    ui.click(node);
    assert!(ui.state().heard.is_empty());
}

/// A view with no room, such as one in a collapsed section, asks for the one
/// frame a new view asks for, and then no more: it must not keep the window
/// redrawing for as long as it stays that size.
struct Collapsed;

impl App for Collapsed {
    type Message = ();

    fn update(&mut self, _: (), _: &mut Effects<'_, ()>) {}

    fn view(&self, ui: &mut Ui<'_, ()>) {
        ui.gpu_view(
            Style::default()
                .width(Length::Px(0.0))
                .height(Length::Px(0.0)),
            GpuView::new(VIEW).size(Size::new(0.0, 0.0)),
        );
    }
}

#[test]
fn a_view_with_no_room_does_not_keep_asking_for_frames() {
    let mut ui = Harness::app(Size::new(400.0, 300.0), Collapsed);
    assert!(ui.context().animating(), "a new view asks once");
    ui.run();
    assert!(!ui.context().animating(), "and not again");
    ui.run();
    assert!(!ui.context().animating());
    // Nothing to draw into: no hole in the scene.
    assert!(
        ui.context()
            .scene()
            .primitives
            .iter()
            .all(|primitive| !matches!(primitive, Primitive::Custom { .. }))
    );
}

/// A viewport with rows under it, in a column that scrolls.
struct Scrolled {
    heard: Vec<UiEvent>,
}

impl App for Scrolled {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        let Msg::Heard(event) = message;
        self.heard.push(event);
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.scroll(Style::default().height(Length::Px(200.0)), |ui| {
            ui.gpu_view(
                Style::default()
                    .width(Length::Px(200.0))
                    .height(Length::Px(100.0)),
                GpuView::new(VIEW)
                    .label("Scene")
                    .on_event(|event| Some(Msg::Heard(event))),
            );
            for row in 0..20 {
                ui.keyed(row.to_string(), |ui| ui.label("Row"));
            }
        });
    }
}

#[test]
fn a_finger_drives_a_view_that_listens_and_does_not_pan_around_it() {
    let mut ui = Harness::app(Size::new(400.0, 300.0), Scrolled { heard: Vec::new() });
    ui.run();
    let bounds = ui.context().node(ui.by_label("Scene")).unwrap().bounds;
    for (phase, y) in [
        (TouchPhase::Started, 80.0),
        (TouchPhase::Moved, 20.0),
        (TouchPhase::Ended, 20.0),
    ] {
        ui.event(Event::Touch {
            id: 1,
            phase,
            position: Point {
                x: bounds.x + 50.0,
                y: bounds.y + y,
            },
            force: None,
            pen: None,
        });
        ui.run();
    }
    assert_eq!(
        ui.context().node(ui.by_label("Scene")).unwrap().bounds,
        bounds
    );
    let heard = &ui.state().heard;
    assert!(
        heard.contains(&heard_down(Point { x: 50.0, y: 80.0 })),
        "{heard:?}"
    );
    assert!(
        heard.contains(&heard_up(Point { x: 50.0, y: 20.0 })),
        "{heard:?}"
    );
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
