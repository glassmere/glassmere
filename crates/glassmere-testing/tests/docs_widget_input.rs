//! What `WidgetInput` tells a widget of the application's own as it is built:
//! its size, and when it is hovered, pressed, focused and enabled.
use glassmere_core::{
    App, CustomWidget, Effects, Event, Key, NodeId, Role, Semantics, Style, Ui, WidgetBuilder,
    WidgetInput,
};
use glassmere_scene::{Point, Size};
use glassmere_testing::Harness;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Debug)]
enum Msg {
    Clicked,
    Again,
}

struct Probe {
    role: Role,
    focusable: bool,
    /// Declared inside `Ui::enabled(false, ..)`.
    disabled_scope: bool,
    seen: Rc<RefCell<Vec<WidgetInput>>>,
}

impl App for Probe {
    type Message = Msg;

    fn update(&mut self, _: Msg, _: &mut Effects<'_, Msg>) {}

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let (role, focusable, seen) = (self.role, self.focusable, self.seen.clone());
        let mut widget = WidgetBuilder::new(move |input: &WidgetInput| {
            seen.borrow_mut().push(input.clone());
            CustomWidget {
                size: Size::new(60.0, 30.0),
                semantics: Semantics {
                    role,
                    label: "Probe".into(),
                    focusable,
                    ..Semantics::default()
                },
                ..CustomWidget::default()
            }
        });
        // A role that is pressed needs a message for its click.
        if matches!(role, Role::Button) {
            widget = widget.on_click(Msg::Clicked);
        }
        ui.enabled(!self.disabled_scope, |ui| {
            ui.widget(Style::default(), widget);
        });
    }
}

fn probe(role: Role, focusable: bool, disabled_scope: bool) -> Harness<Probe> {
    let mut ui = Harness::app(
        Size::new(300.0, 200.0),
        Probe {
            role,
            focusable,
            disabled_scope,
            seen: Rc::default(),
        },
    );
    ui.run();
    ui
}

fn last(ui: &Harness<Probe>) -> WidgetInput {
    ui.state().seen.borrow().last().cloned().expect("built")
}

fn middle(ui: &Harness<Probe>, node: NodeId) -> Point {
    let b = ui.context().node(node).unwrap().bounds;
    Point {
        x: b.x + b.width / 2.0,
        y: b.y + b.height / 2.0,
    }
}

#[test]
fn the_size_is_zero_the_frame_the_widget_appears_and_what_it_was_laid_out_at_after() {
    let mut ui = probe(Role::Button, true, false);
    let seen = ui.state().seen.borrow().clone();
    assert_eq!(seen[0].size, Size::new(0.0, 0.0));
    // It is told what it was laid out at when it is next declared.
    ui.send(Msg::Again);
    assert_eq!(last(&ui).size, Size::new(60.0, 30.0));
}

#[test]
fn a_pressed_role_is_hovered_pressed_and_focused_by_the_pointer() {
    let mut ui = probe(Role::Button, false, false);
    let node = ui.by_label("Probe");
    assert!(!last(&ui).hovered && !last(&ui).pressed && !last(&ui).focused);
    ui.event(Event::pointer_moved(middle(&ui, node)));
    ui.run();
    assert!(last(&ui).hovered && !last(&ui).pressed);
    ui.event(Event::pointer_down());
    ui.run();
    assert!(last(&ui).hovered && last(&ui).pressed);
    ui.event(Event::pointer_up());
    ui.run();
    assert!(!last(&ui).pressed);
}

#[test]
fn focus_and_the_keyboard_press_are_told_to_a_focusable_widget() {
    let mut ui = probe(Role::Button, true, false);
    let node = ui.by_label("Probe");
    ui.focus(node);
    assert!(last(&ui).focused);
    ui.event(Event::KeyDown {
        key: Key::Enter,
        shift: false,
        repeat: false,
    });
    ui.run();
    assert!(last(&ui).pressed, "held by Enter");
}

#[test]
fn a_widget_that_takes_no_pointer_is_never_hovered() {
    let mut ui = probe(Role::Image, false, false);
    let node = ui.by_label("Probe");
    ui.event(Event::pointer_moved(middle(&ui, node)));
    ui.run();
    ui.event(Event::pointer_down());
    ui.run();
    assert!(!last(&ui).hovered && !last(&ui).pressed);

    // Focusable semantics make it take the pointer.
    let mut ui = probe(Role::Image, true, false);
    let node = ui.by_label("Probe");
    ui.event(Event::pointer_moved(middle(&ui, node)));
    ui.run();
    assert!(last(&ui).hovered);
}

#[test]
fn enabled_is_false_inside_a_disabled_scope() {
    assert!(last(&probe(Role::Button, true, false)).enabled);
    assert!(!last(&probe(Role::Button, true, true)).enabled);
}
