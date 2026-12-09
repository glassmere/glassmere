//! A `Kind::Widget` whose role is pressed is pressed like a button: a click
//! and an activation from assistive technology send its handler's message. A
//! role that is not pressed leaves it alone.

mod support;

use glassmere_core::app::Action;
use glassmere_core::kernel::{Control, Element, Handler, Kind, WidgetKind};
use glassmere_core::{Event, Length, Role, Style, Ui};
use glassmere_scene::{Point, Size};
use support::{Driven, act, center};

const ROOT: Size = Size::new(400.0, 300.0);

/// A widget that states nothing but its role.
#[derive(Clone, Debug, PartialEq)]
struct Scratch(Role);

impl WidgetKind for Scratch {
    fn role(&self) -> Option<Role> {
        Some(self.0)
    }
}

/// One widget with `role` whose handler counts the messages it sends.
fn view(role: Role) -> impl Fn(&u32, &mut Ui<'_, Action<u32>>) {
    move |_, ui| {
        ui.keyed("w", |ui| {
            let key = ui.next_key();
            ui.push(Element {
                style: Style::default()
                    .width(Length::Px(80.0))
                    .height(Length::Px(30.0)),
                control: Control::Widget(Box::new(Scratch(role))),
                ..Element::new(key, Kind::Widget)
            });
            ui.set_handler(Handler::Message(act(|sent: &mut u32| *sent += 1)));
        });
    }
}

fn click(driven: &mut Driven<u32>, at: Point) {
    driven.context.event(Event::pointer_moved(at));
    driven.context.event(Event::pointer_down());
    driven.context.event(Event::pointer_up());
    driven.frame();
}

#[test]
fn a_widget_with_a_pressed_role_is_clicked_and_activated_like_a_button() {
    for role in [
        Role::Button,
        Role::Link,
        Role::Checkbox,
        Role::Radio,
        Role::Tab,
        Role::MenuButton,
        Role::MenuItem,
        Role::Option,
    ] {
        let mut driven = Driven::new(ROOT, 0, view(role));
        let at = center(&driven.context, &["w"]);
        click(&mut driven, at);
        assert_eq!(*driven.state(), 1, "a click on {role:?}");
        let id = driven.context.find(&["w"]).unwrap();
        driven.context.action(id, glassmere_core::Action::Activate);
        driven.frame();
        assert_eq!(*driven.state(), 2, "an activation of {role:?}");
    }
}

#[test]
fn a_widget_with_a_role_that_is_not_pressed_is_left_alone() {
    for role in [Role::Group, Role::Label, Role::Slider, Role::ProgressBar] {
        let mut driven = Driven::new(ROOT, 0, view(role));
        let at = center(&driven.context, &["w"]);
        click(&mut driven, at);
        let id = driven.context.find(&["w"]).unwrap();
        driven.context.action(id, glassmere_core::Action::Activate);
        driven.frame();
        assert_eq!(*driven.state(), 0, "{role:?}");
    }
}
