//! A node declared as `Kind::Widget` is the same node only while it holds the
//! same type of widget: another type under one key replaces it.

mod support;

use glassmere_core::PopoverOptions;
use glassmere_core::kernel::{Control, Element, Kind, WidgetKind};
use glassmere_core::{
    Context, Event, FrameStats, Key, Length, Modifiers, MonospaceMeasurer, Style, Ui,
};
use glassmere_scene::Size;
use support::center;

/// Two widgets that differ only in their type, and that take focus.
#[derive(Clone, Debug, PartialEq)]
struct First(u32);

#[derive(Clone, Debug, PartialEq)]
struct Second(u32);

impl WidgetKind for First {
    fn focus_stop(&self) -> bool {
        true
    }
}

impl WidgetKind for Second {
    fn focus_stop(&self) -> bool {
        true
    }
}

fn first(value: u32) -> Control {
    Control::Widget(Box::new(First(value)))
}

fn second(value: u32) -> Control {
    Control::Widget(Box::new(Second(value)))
}

fn element(ui: &mut Ui<'_>, control: Control) -> Element {
    Element {
        style: Style::default()
            .width(Length::Px(120.0))
            .height(Length::Px(40.0)),
        control,
        ..Element::new(ui.next_key(), Kind::Widget)
    }
}

/// Declares one `Kind::Widget` element under the key `w`, and says whether
/// the view was told the pointer is over it.
fn declare(ui: &mut Ui<'_>, control: Control) -> bool {
    ui.keyed("w", |ui| {
        let element = element(ui, control);
        ui.push(element).hovered()
    })
}

/// The same with a button inside it, and whether the view was told that is
/// hovered.
fn container(ui: &mut Ui<'_>, control: Control) -> bool {
    let mut hovered = false;
    ui.keyed("w", |ui| {
        let element = element(ui, control);
        ui.declare_with(element, |ui| {
            hovered = ui.keyed("c", |ui| ui.button("Child")).hovered();
        });
    });
    hovered
}

/// The same with an open popover after it, and a button in that.
fn anchor(ui: &mut Ui<'_>, control: Control) -> bool {
    let mut hovered = false;
    declare(ui, control);
    ui.keyed("pop", |ui| {
        ui.popover(
            true,
            PopoverOptions::default(),
            |_| (),
            |ui| {
                hovered = ui.keyed("c", |ui| ui.button("Child")).hovered();
            },
        );
    });
    hovered
}

fn run(context: &mut Context, view: impl FnOnce(&mut Ui<'_>) -> bool) -> (FrameStats, bool) {
    let mut hovered = false;
    let stats = context.run(Size::new(200.0, 100.0), &mut MonospaceMeasurer, |ui| {
        hovered = view(ui);
    });
    (stats, hovered)
}

fn frame(context: &mut Context, control: Control) -> (FrameStats, bool) {
    run(context, |ui| declare(ui, control))
}

#[test]
fn the_same_type_of_widget_keeps_its_node() {
    let mut context = Context::new();
    frame(&mut context, first(1));
    let node = context.find(&["w"]).unwrap();
    // A new value of the same type is still the same node.
    let (stats, _) = frame(&mut context, first(2));
    assert_eq!(context.find(&["w"]), Some(node));
    assert_eq!((stats.created, stats.removed), (0, 0));
}

#[test]
fn another_type_of_widget_replaces_the_node_and_loses_its_focus() {
    let mut context = Context::new();
    frame(&mut context, first(1));
    let node = context.find(&["w"]).unwrap();
    context.event(Event::KeyDown {
        key: Key::Tab,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    assert_eq!(context.focused(), Some(node));
    let (stats, _) = frame(&mut context, second(1));
    assert_ne!(context.find(&["w"]), Some(node));
    assert_eq!((stats.created, stats.removed), (1, 1));
    assert_eq!(context.focused(), None);
    // And back again: the same rule in the other direction.
    let node = context.find(&["w"]).unwrap();
    let (stats, _) = frame(&mut context, first(1));
    assert_ne!(context.find(&["w"]), Some(node));
    assert_eq!((stats.created, stats.removed), (1, 1));
}

#[test]
fn the_view_is_not_told_that_the_old_widget_was_hovered() {
    let mut context = Context::new();
    frame(&mut context, first(1));
    context.event(Event::pointer_moved(center(&context, &["w"])));
    assert!(context.hovered().is_some());
    assert!(frame(&mut context, first(2)).1, "the same type is hovered");
    assert!(!frame(&mut context, second(2)).1, "another type is new");
}

#[test]
fn a_widget_element_without_a_widget_is_reused_and_one_with_it_is_not() {
    let mut context = Context::new();
    frame(&mut context, Control::None);
    let node = context.find(&["w"]).unwrap();
    let (stats, _) = frame(&mut context, Control::None);
    assert_eq!(context.find(&["w"]), Some(node));
    assert_eq!((stats.created, stats.removed), (0, 0));
    let (stats, _) = frame(&mut context, first(1));
    assert_ne!(context.find(&["w"]), Some(node));
    assert_eq!((stats.created, stats.removed), (1, 1));
    let node = context.find(&["w"]).unwrap();
    let (stats, _) = frame(&mut context, Control::None);
    assert_ne!(context.find(&["w"]), Some(node));
    assert_eq!((stats.created, stats.removed), (1, 1));
}

#[test]
fn a_widget_and_another_kind_under_one_key_replace_each_other() {
    let mut context = Context::new();
    frame(&mut context, first(1));
    let node = context.find(&["w"]).unwrap();
    let stats = context.run(Size::new(200.0, 100.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("w", |ui| ui.button("w"));
    });
    assert_ne!(context.find(&["w"]), Some(node));
    assert_eq!((stats.created, stats.removed), (1, 1));
}

/// What the button inside `view` is told about the pointer on the frame that
/// declares it again, in a widget of the same type and in one of another.
fn assert_child_is_not_hovered(view: fn(&mut Ui<'_>, Control) -> bool, button: &[&str]) {
    let mut context = Context::new();
    run(&mut context, |ui| view(ui, first(1)));
    context.event(Event::pointer_moved(center(&context, button)));
    assert!(
        run(&mut context, |ui| view(ui, first(2))).1,
        "the same type"
    );
    assert!(
        !run(&mut context, |ui| view(ui, second(2))).1,
        "another type"
    );
}

#[test]
fn the_content_of_a_replaced_widget_is_not_told_it_was_hovered() {
    assert_child_is_not_hovered(container, &["w", "c"]);
}

#[test]
fn the_popover_of_a_replaced_anchor_is_not_told_it_was_hovered() {
    assert_child_is_not_hovered(anchor, &["w", "pop", "c"]);
}
