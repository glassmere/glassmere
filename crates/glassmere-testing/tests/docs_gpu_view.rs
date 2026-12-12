//! What the documentation of `GpuView` and `Ui::gpu_view` says a view does:
//! how it is sized, what it paints and in which order, what it hears and in
//! whose coordinates, and that its first declaration asks for another frame.
use glassmere_core::{
    App, Effects, Event, GpuView, Key, Length, Modifiers, NodeId, PointerButton, Role, Style,
    TextEdit, Ui, UiEvent,
};
use glassmere_scene::{Color, Point, Primitive, Rect, Size};
use glassmere_testing::Harness;
use std::cell::RefCell;
use std::rc::Rc;

const VIEW: u64 = 7;
const BACKDROP: Color = Color::rgb(1, 2, 3);
const MARK: Color = Color::rgb(9, 8, 7);

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Heard(UiEvent),
    /// Declares the view again, with nothing changed.
    Again,
    /// Changes what the underlay paints.
    Shade,
    /// Lets the view appear.
    Appear,
}

#[derive(Default)]
struct Page {
    heard: Vec<UiEvent>,
    listens: bool,
    keyboard: bool,
    backdrop: bool,
    underlay: bool,
    label: bool,
    /// Gives the view a style with a size, rather than its own default.
    sized_by_style: bool,
    /// How much redder than `MARK` the underlay paints.
    shade: u8,
    /// Gives the view's column a height and the view `flex(1.0)`.
    flex: bool,
    /// Declares the view only once `Msg::Appear` came, to see one appear late.
    wait: bool,
    /// Sizes the underlay was asked for.
    asked: Rc<RefCell<Vec<Size>>>,
    /// A scroll area around the view, with room to scroll.
    scrolling: bool,
}

impl App for Page {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match message {
            Msg::Heard(event) => self.heard.push(event),
            Msg::Again => {}
            Msg::Shade => self.shade = 100,
            Msg::Appear => self.wait = false,
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        if self.scrolling {
            ui.scroll(Style::default().height(Length::Px(200.0)), |ui| {
                ui.column(Style::default().padding(10.0), |ui| self.content(ui));
            });
        } else if self.flex {
            let column = Style::default().padding(10.0).height(Length::Px(400.0));
            ui.column(column, |ui| self.content(ui));
        } else {
            ui.column(Style::default().padding(10.0), |ui| self.content(ui));
        }
    }
}

impl Page {
    fn content(&self, ui: &mut Ui<'_, Msg>) {
        ui.label("Above");
        if self.wait {
            return;
        }
        let mut view = GpuView::new(VIEW);
        if self.label {
            view = view.label("Scene");
        }
        if self.backdrop {
            view = view.backdrop(BACKDROP);
        }
        if self.underlay {
            let asked = self.asked.clone();
            let shade = self.shade;
            view = view.underlay(move |size| {
                asked.borrow_mut().push(size);
                vec![Primitive::Quad {
                    rect: Rect {
                        x: 1.0,
                        y: 2.0,
                        width: 3.0,
                        height: 4.0,
                    },
                    color: Color::rgb(MARK.0 + shade, MARK.1, MARK.2),
                    radius: 0.0,
                }]
            });
        }
        view = view.keyboard(self.keyboard);
        if self.listens {
            view = view.on_event(|event| Some(Msg::Heard(event)));
        }
        let style = if self.flex {
            Style::default().flex(1.0)
        } else if self.sized_by_style {
            Style::default()
                .width(Length::Px(150.0))
                .height(Length::Px(60.0))
        } else {
            Style::default()
        };
        ui.gpu_view(style, view);
        if self.scrolling {
            ui.container(Style::default().height(Length::Px(600.0)), |ui| {
                ui.label("Below");
            });
        }
    }
}

fn holes(ui: &Harness<Page>) -> Vec<(u64, Rect)> {
    ui.context()
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Custom { rect, id } => Some((*id, *rect)),
            _ => None,
        })
        .collect()
}

fn started(page: Page) -> Harness<Page> {
    let mut ui = Harness::app(Size::new(800.0, 600.0), page);
    ui.run();
    ui
}

fn point_in(ui: &Harness<Page>, node: NodeId, dx: f32, dy: f32) -> Point {
    let b = ui.bounds(node);
    Point {
        x: b.x + dx,
        y: b.y + dy,
    }
}

/// Moves the pointer inside the view and returns the position it is at.
fn hover_at(ui: &mut Harness<Page>, node: NodeId, dx: f32, dy: f32) -> Point {
    let at = point_in(ui, node, dx, dy);
    ui.event(Event::pointer_moved(at));
    ui.run();
    at
}

#[test]
fn a_view_asks_for_320_by_240_unless_told_otherwise_and_its_style_wins() {
    let ui = started(Page {
        label: true,
        ..Page::default()
    });
    let b = ui.bounds(ui.by_label("Scene"));
    assert_eq!((b.width, b.height), (320.0, 240.0));

    let ui = started(Page {
        label: true,
        sized_by_style: true,
        ..Page::default()
    });
    let b = ui.bounds(ui.by_label("Scene"));
    assert_eq!((b.width, b.height), (150.0, 60.0));
}

#[test]
fn the_view_is_an_image_named_by_its_label() {
    let ui = started(Page {
        label: true,
        ..Page::default()
    });
    let semantics = ui.context().node(ui.by_label("Scene")).unwrap().semantics;
    assert_eq!(semantics.role, Role::Image);
    assert_eq!(semantics.label, "Scene");
    assert!(!semantics.focusable);
}

#[test]
fn the_hole_is_where_the_view_was_laid_out_in_window_coordinates() {
    let ui = started(Page {
        label: true,
        ..Page::default()
    });
    let b = ui.bounds(ui.by_label("Scene"));
    // The column pads by 10 and has a label above the view.
    assert!(b.x >= 10.0 && b.y > 10.0, "the view is not at the origin");
    assert_eq!(holes(&ui), [(VIEW, b)]);
}

#[test]
fn the_first_declaration_has_its_hole_and_asks_for_another_frame_for_the_underlay() {
    let page = Page {
        label: true,
        backdrop: true,
        underlay: true,
        ..Page::default()
    };
    let asked = page.asked.clone();
    let mut ui = Harness::app(Size::new(800.0, 600.0), page);
    // Declared once, at no size: the hole is the node's own bounds when the
    // scene is built, so it is there already. The underlay is made for the
    // size of the last layout, which there is not yet, so it was not asked,
    // and the host is asked for another frame.
    assert_eq!(holes(&ui).len(), 1);
    assert!(asked.borrow().is_empty(), "the underlay was not asked");
    assert!(ui.context().animating());

    ui.run();
    assert_eq!(holes(&ui).len(), 1);
    assert_eq!(*asked.borrow(), [Size::new(320.0, 240.0)]);
    // The view has its size now, so nothing asks again.
    assert!(!ui.context().animating());
}

#[test]
fn a_view_that_appears_later_asks_again() {
    let mut ui = started(Page {
        wait: true,
        ..Page::default()
    });
    assert!(!ui.context().animating());
    ui.send(Msg::Appear);
    assert_eq!(holes(&ui).len(), 1);
    assert!(ui.context().animating());
    ui.run();
    assert_eq!(holes(&ui).len(), 1);
    assert!(!ui.context().animating());
}

#[test]
fn the_backdrop_then_the_underlay_are_painted_under_the_hole() {
    let page = Page {
        backdrop: true,
        underlay: true,
        ..Page::default()
    };
    let asked = page.asked.clone();
    let ui = started(page);
    let mut order = Vec::new();
    let mut positions = Vec::new();
    for primitive in &ui.context().scene().primitives {
        match primitive {
            Primitive::Quad { color, rect, .. } if *color == BACKDROP => {
                order.push("backdrop");
                positions.push(*rect);
            }
            Primitive::Quad { color, rect, .. } if *color == MARK => {
                order.push("underlay");
                positions.push(*rect);
            }
            Primitive::Custom { rect, .. } => {
                order.push("hole");
                positions.push(*rect);
            }
            _ => {}
        }
    }
    assert_eq!(order, ["backdrop", "underlay", "hole"]);
    // The backdrop covers the view, and the underlay's commands are in the
    // view's own coordinates: the view's corner plus what they say.
    let hole = positions[2];
    assert_eq!(positions[0], hole);
    assert_eq!(
        positions[1],
        Rect {
            x: hole.x + 1.0,
            y: hole.y + 2.0,
            width: 3.0,
            height: 4.0
        }
    );
    // And it was asked for the size the view was laid out at.
    assert_eq!(*asked.borrow(), [Size::new(320.0, 240.0)]);
}

#[test]
fn the_underlay_is_asked_each_time_the_view_is_declared() {
    let page = Page {
        underlay: true,
        ..Page::default()
    };
    let asked = page.asked.clone();
    let mut ui = started(page);
    assert_eq!(asked.borrow().len(), 1);
    ui.send(Msg::Again);
    ui.send(Msg::Again);
    assert_eq!(asked.borrow().len(), 3);
}

#[test]
fn pointer_events_arrive_in_the_views_own_coordinates() {
    let mut ui = started(Page {
        label: true,
        listens: true,
        ..Page::default()
    });
    let node = ui.by_label("Scene");
    hover_at(&mut ui, node, 30.0, 20.0);
    ui.event(Event::pointer_down());
    ui.run();
    ui.event(Event::pointer_up());
    ui.run();
    let at = Point { x: 30.0, y: 20.0 };
    assert_eq!(
        ui.state().heard,
        [heard_moved(at), heard_down(at), heard_up(at)]
    );
    assert!(ui.bounds(node).x > 0.0, "the view is not at the origin");
}

#[test]
fn the_wheel_over_a_view_without_a_handler_scrolls_what_it_is_in() {
    let mut ui = started(Page {
        label: true,
        scrolling: true,
        ..Page::default()
    });
    let node = ui.by_label("Scene");
    hover_at(&mut ui, node, 30.0, 20.0);
    ui.event(Event::scroll(0.0, 30.0));
    ui.run();
    ui.event(Event::pointer_down());
    ui.run();
    ui.event(Event::pointer_up());
    ui.run();
    // That the view hears nothing is not asserted: with no handler there is
    // nothing that could send a message, so `heard` is empty whatever the
    // view does with the events.
    assert_eq!(scrolled(&ui), 30.0);
}

/// How far the first scroll area of the page is scrolled.
fn scrolled(ui: &Harness<Page>) -> f32 {
    fn find(ui: &Harness<Page>, id: NodeId) -> Option<f32> {
        let node = ui.context().node(id)?;
        if let Some(scroll) = node.scroll {
            return Some(scroll.offset);
        }
        node.children.iter().find_map(|child| find(ui, *child))
    }
    find(ui, ui.context().root()).expect("a scroll area")
}

#[test]
fn the_wheel_over_a_view_with_a_handler_reaches_it() {
    let mut ui = started(Page {
        label: true,
        listens: true,
        scrolling: true,
        ..Page::default()
    });
    let node = ui.by_label("Scene");
    hover_at(&mut ui, node, 30.0, 20.0);
    ui.app_mut().heard.clear();
    ui.event(Event::scroll(4.0, -12.0));
    ui.run();
    assert_eq!(
        ui.state().heard,
        [UiEvent::Scroll {
            delta_x: 4.0,
            delta_y: -12.0,
            modifiers: Modifiers::default(),
        }]
    );
}

/// A view that listens has the wheel to itself: what it is in does not also
/// scroll, so a viewport that zooms on the wheel does not move the page.
#[test]
fn the_wheel_over_a_view_with_a_handler_does_not_scroll_what_it_is_in() {
    let mut ui = started(Page {
        label: true,
        listens: true,
        scrolling: true,
        ..Page::default()
    });
    let node = ui.by_label("Scene");
    hover_at(&mut ui, node, 30.0, 20.0);
    ui.event(Event::scroll(0.0, 30.0));
    ui.run();
    assert_eq!(scrolled(&ui), 0.0);
}

#[test]
fn keys_and_text_need_keyboard_and_a_handler() {
    // Off by default: the view is not a stop in the tab order, and a key
    // pressed with the focus elsewhere does not reach it.
    let mut ui = started(Page {
        label: true,
        listens: true,
        ..Page::default()
    });
    let node = ui.by_label("Scene");
    assert!(!ui.context().node(node).unwrap().semantics.focusable);
    ui.press(Key::Tab);
    assert_ne!(ui.context().focused(), Some(node));
    ui.press(Key::ArrowDown);
    ui.type_text("x");
    assert!(ui.state().heard.is_empty());

    // On: it takes the focus, and hears the keys and the text typed there.
    let mut ui = started(Page {
        label: true,
        listens: true,
        keyboard: true,
        ..Page::default()
    });
    let node = ui.by_label("Scene");
    assert!(ui.context().node(node).unwrap().semantics.focusable);
    ui.press(Key::Tab);
    assert_eq!(ui.context().focused(), Some(node));
    ui.press_shift(Key::ArrowDown);
    ui.type_text("x");
    ui.event(Event::Text(TextEdit::Insert("y".into())));
    ui.run();
    assert_eq!(
        ui.state().heard,
        [
            UiEvent::Key {
                key: Key::ArrowDown,
                modifiers: Modifiers {
                    shift: true,
                    ..Modifiers::default()
                },
            },
            UiEvent::Text("x".into()),
            UiEvent::Text("y".into()),
        ]
    );
}

#[test]
fn a_view_with_flex_takes_the_room_that_is_left() {
    let ui = started(Page {
        flex: true,
        label: true,
        ..Page::default()
    });
    let view = ui.by_label("Scene");
    let b = ui.bounds(view);
    let column = ui.bounds(ui.context().node(view).unwrap().parent.unwrap());
    assert_eq!(column.height, 400.0);
    // The label above it takes its height; the view has the rest, to the
    // column's padding.
    assert_eq!(b.y + b.height, column.y + column.height - 10.0);
    assert!(b.height > 300.0);
}

#[test]
fn a_press_on_a_view_holds_the_pointer_until_it_is_released() {
    let mut ui = started(Page {
        label: true,
        listens: true,
        ..Page::default()
    });
    let node = ui.by_label("Scene");
    hover_at(&mut ui, node, 30.0, 20.0);
    ui.event(Event::pointer_down());
    ui.run();
    ui.app_mut().heard.clear();
    // The press holds the pointer, so the release outside the view is the
    // view's too.
    ui.event(Event::pointer_moved(Point { x: 790.0, y: 590.0 }));
    ui.run();
    ui.event(Event::pointer_up());
    ui.run();
    assert!(
        ui.state()
            .heard
            .iter()
            .any(|event| matches!(event, UiEvent::PointerUp { .. })),
        "{:?}",
        ui.state().heard
    );
}

#[test]
fn changing_the_underlay_changes_the_scene_where_the_view_is() {
    let mut ui = started(Page {
        underlay: true,
        ..Page::default()
    });
    let view = holes(&ui)[0].1;
    // Nothing changed, nothing is damaged.
    ui.send(Msg::Again);
    assert!(ui.context().damage_regions().is_empty());
    ui.send(Msg::Shade);
    let damage = ui.context().damage_regions();
    assert!(!damage.is_empty());
    assert!(
        damage.iter().any(|region| region.x < view.x + view.width
            && view.x < region.x + region.width
            && region.y < view.y + view.height
            && view.y < region.y + region.height),
        "{damage:?} does not touch {view:?}"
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

/// What an area hears of the pointer moving, with no modifier held.
fn heard_moved(position: Point) -> UiEvent {
    UiEvent::PointerMoved {
        position,
        modifiers: Modifiers::default(),
    }
}
