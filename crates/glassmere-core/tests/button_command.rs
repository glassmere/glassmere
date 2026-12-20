//! `Button::command`: a button that takes its label, enabled state and
//! shortcut from a `Command` and keeps the caller's style.
mod support;

use glassmere_core::app::Action;
use glassmere_core::{
    Button, Command, Context, Event, MonospaceMeasurer, Role, Shortcut, Style, Ui,
};
use glassmere_scene::{Color, Size};
use support::{Driven, act, center, misuse_reported};

const ROOT: Size = Size::new(400.0, 300.0);

type Handler = Action<Page>;

#[derive(Default)]
struct Page {
    fired: Vec<&'static str>,
}

fn save() -> Command {
    Command::with_id("save", "Save", Some(Shortcut::primary('s')))
}

fn press(driven: &mut Driven<Page>, shortcut: Shortcut) -> bool {
    let used = driven.context.event(Event::Shortcut(shortcut));
    driven.frame();
    used
}

fn click(driven: &mut Driven<Page>, path: &[&str]) {
    let at = center(&driven.context, path);
    support::click(&mut driven.context, at);
    driven.frame();
}

fn node_named(context: &Context, label: &str) -> glassmere_core::NodeSnapshot {
    context
        .snapshots()
        .into_iter()
        .find(|node| node.semantics.label == label)
        .unwrap_or_else(|| panic!("no node named {label:?}"))
}

fn page(_: &Page, ui: &mut Ui<'_, Handler>) {
    ui.keyed("save", |ui| {
        ui.button(
            Button::new("Text that the command replaces")
                .command(&save())
                .on_click(act(|page: &mut Page| page.fired.push("save"))),
        );
    });
}

#[test]
fn a_button_takes_its_label_and_shortcut_from_the_command_and_keeps_the_style() {
    let styled = Style {
        background: Some(Color(10, 20, 30, 255)),
        padding: 3.0,
        ..Style::button()
    };
    let mut driven = Driven::new(ROOT, Page::default(), move |_, ui| {
        ui.keyed("save", |ui| {
            ui.button(
                Button::new("Text that the command replaces")
                    .command(&save())
                    .style(styled.clone())
                    .on_click(act(|page: &mut Page| page.fired.push("save"))),
            );
        });
    });
    let button = driven.context.snapshots();
    let button = button
        .iter()
        .find(|node| node.semantics.role == Role::Button)
        .unwrap();
    assert_eq!(button.semantics.label, "Save");
    assert_eq!(button.shortcut, Some(Shortcut::primary('s').describe()));
    let node = driven.context.find(&["save"]).unwrap();
    let details = driven.context.details(node).unwrap();
    assert_eq!(details.text, "Save", "the command's label is the text");
    assert_eq!(details.style.background, Some(Color(10, 20, 30, 255)));
    assert_eq!(
        details.style.padding, 3.0,
        "the caller's style, not Style::button()"
    );

    assert!(press(&mut driven, Shortcut::primary('s')));
    assert_eq!(driven.state().fired, ["save"]);
    click(&mut driven, &["save"]);
    assert_eq!(driven.state().fired, ["save", "save"]);
}

#[test]
fn the_user_s_binding_replaces_the_commands_shortcut() {
    let mut driven = Driven::new(ROOT, Page::default(), page);
    driven
        .context
        .set_binding("save", Some(Shortcut::primary('e')));
    driven.frame();
    assert!(!press(&mut driven, Shortcut::primary('s')));
    assert!(press(&mut driven, Shortcut::primary('e')));
    assert_eq!(driven.state().fired, ["save"]);
    assert_eq!(
        node_named(&driven.context, "Save").shortcut,
        Some(Shortcut::primary('e').describe())
    );
}

#[test]
fn a_menu_pick_of_the_command_activates_the_button() {
    let mut driven = Driven::new(ROOT, Page::default(), page);
    assert!(driven.context.event(Event::Command("save".into())));
    driven.frame();
    assert_eq!(driven.state().fired, ["save"]);
}

#[test]
fn enabled_false_disables_the_button_before_or_after_the_command_and_a_disabled_command_wins() {
    let make = |before: bool, command_enabled: bool, button_enabled: bool| {
        Driven::new(ROOT, Page::default(), move |_, ui: &mut Ui<'_, Handler>| {
            let command = save().enabled(command_enabled);
            let send = act(|page: &mut Page| page.fired.push("save"));
            let button = if before {
                Button::new("").enabled(button_enabled).command(&command)
            } else {
                Button::new("").command(&command).enabled(button_enabled)
            };
            ui.button(button.on_click(send));
        })
    };
    for before in [true, false] {
        for (command, button, enabled) in [
            (true, true, true),
            (true, false, false),
            (false, true, false),
            (false, false, false),
        ] {
            let mut driven = make(before, command, button);
            let node = node_named(&driven.context, "Save");
            assert_eq!(
                !node.semantics.disabled, enabled,
                "before {before}, command {command}, button {button}"
            );
            assert_eq!(press(&mut driven, Shortcut::primary('s')), enabled);
            assert_eq!(driven.state().fired.len(), usize::from(enabled));
        }
    }
}

#[test]
fn a_command_button_with_no_message_is_inert_but_still_takes_the_shortcut() {
    let mut driven = Driven::new(ROOT, Page::default(), |_, ui: &mut Ui<'_, Handler>| {
        ui.button(Button::new("").command(&save()));
    });
    assert!(press(&mut driven, Shortcut::primary('s')));
    assert!(driven.state().fired.is_empty());
}

#[test]
fn two_enabled_command_buttons_with_one_shortcut_are_a_misuse_and_both_stay() {
    let mut context = Context::new();
    context.set_misuse_panics(false);
    context.run(ROOT, &mut MonospaceMeasurer, |ui: &mut Ui<'_>| {
        ui.keyed("a", |ui| ui.button(Button::new("").command(&save())));
        ui.keyed("b", |ui| {
            ui.button(Button::new("").command(&Command::with_id(
                "other",
                "Other",
                Some(Shortcut::primary('s')),
            )));
        });
    });
    assert!(misuse_reported(
        &context,
        "duplicate enabled command shortcut"
    ));
    assert!(context.find(&["a"]).is_some() && context.find(&["b"]).is_some());
}

#[test]
fn command_button_is_the_same_declaration() {
    // Both spellings leave the same node, text, shortcut and style behind.
    let with_method = Driven::new(ROOT, Page::default(), |_, ui: &mut Ui<'_, Handler>| {
        ui.keyed("b", |ui| {
            ui.button(
                Button::new("")
                    .command(&save())
                    .on_click(act(|page: &mut Page| page.fired.push("save"))),
            );
        });
    });
    let with_helper = Driven::new(ROOT, Page::default(), |_, ui: &mut Ui<'_, Handler>| {
        ui.keyed("b", |ui| {
            ui.command_button(&save(), act(|page: &mut Page| page.fired.push("save")));
        });
    });
    let describe = |driven: &Driven<Page>| {
        let id = driven.context.find(&["b"]).unwrap();
        let details = driven.context.details(id).unwrap();
        let snapshot = driven.context.node(id).unwrap();
        (
            details.text,
            details.style,
            snapshot.semantics,
            snapshot.shortcut,
            snapshot.bounds,
        )
    };
    assert_eq!(describe(&with_method), describe(&with_helper));
}
