//! A `Kind::Widget` whose role is pressed is pressed like a button: a click
//! and an activation from assistive technology send its handler's message. A
//! role that is not pressed leaves it alone. One with `Role::Radio` is a
//! radio button of the set it is declared in.

mod support;

use glassmere_core::app::Action;
use glassmere_core::kernel::{Control, Element, Handler, Kind, WidgetKind};
use glassmere_core::{Event, Key, Length, Role, Style, Ui};
use glassmere_scene::{Point, Size};
use support::{Driven, act, center, key};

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

/// A radio button that no kind names: its role and what it says is selected
/// make it one, as a built-in radio's do.
#[derive(Clone, Debug, PartialEq)]
struct Dot(bool);

impl WidgetKind for Dot {
    fn role(&self) -> Option<Role> {
        Some(Role::Radio)
    }

    fn selected(&self) -> Option<bool> {
        Some(self.0)
    }

    fn focus_stop(&self) -> bool {
        true
    }
}

/// Three dots side by side with the one at `chosen` selected; choosing another
/// one makes it the chosen.
fn dots(chosen: &u32, ui: &mut Ui<'_, Action<u32>>) {
    for index in 0..3 {
        ui.keyed(format!("dot{index}"), |ui| {
            let key = ui.next_key();
            ui.push(Element {
                style: Style::default()
                    .width(Length::Px(80.0))
                    .height(Length::Px(30.0)),
                control: Control::Widget(Box::new(Dot(*chosen == index))),
                ..Element::new(key, Kind::Widget)
            });
            if *chosen != index {
                ui.set_handler(Handler::Message(act(move |chosen: &mut u32| {
                    *chosen = index;
                })));
            }
        });
    }
}

#[test]
fn a_widget_with_the_radio_role_is_a_radio_button_of_its_set() {
    let mut driven = Driven::new(ROOT, 1, dots);
    let dot = |driven: &Driven<u32>, index: u32| {
        let name = format!("dot{index}");
        driven.context.find(&[name.as_str()]).unwrap()
    };
    // Tab stops at the selected one only, not at the first.
    key(&mut driven.context, Key::Tab);
    driven.frame();
    assert_eq!(driven.context.focused(), Some(dot(&driven, 1)));
    // An arrow key chooses and focuses the next, and wraps around.
    key(&mut driven.context, Key::ArrowDown);
    driven.frame();
    assert_eq!(*driven.state(), 2);
    assert_eq!(driven.context.focused(), Some(dot(&driven, 2)));
    key(&mut driven.context, Key::ArrowRight);
    driven.frame();
    assert_eq!(*driven.state(), 0);
    assert_eq!(driven.context.focused(), Some(dot(&driven, 0)));
}
