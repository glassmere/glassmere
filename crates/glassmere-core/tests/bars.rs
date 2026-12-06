//! Toolbars and status bars: tool buttons are their commands' declarations,
//! icon buttons keep their label as their name, toggles report their state,
//! arrow keys move along a toolbar, and both bars say what they are.
mod support;

use glassmere_core::app::Action as Msg;
use glassmere_core::{Command, Event, Icon, Key, Label, Role, Shortcut, Ui};
use glassmere_scene::{Image, Primitive, Size};
use support::{Driven, act};

const ROOT: Size = Size::new(600.0, 400.0);

/// How many times each tool ran, and whether "Wrap" is on.
#[derive(Default)]
struct State {
    saved: u32,
    wrap: bool,
}

fn icon() -> Icon {
    Icon::new(Image::from_rgba8(2, 2, [255, 0, 0, 255].repeat(4)).unwrap())
}

fn view(state: &State, ui: &mut Ui<'_, Msg<State>>) {
    ui.keyed("tools", |ui| {
        ui.toolbar(|ui| {
            let save = Command::with_id("save", "Save", Some(Shortcut::primary('s'))).icon(icon());
            ui.keyed("save", |ui| {
                ui.tool_button(&save, act(|s: &mut State| s.saved += 1))
            });
            ui.tool_separator();
            let wrap = Command::with_id("wrap", "Wrap", None).checked(state.wrap);
            ui.keyed("wrap", |ui| {
                ui.tool_button(&wrap, act(|s: &mut State| s.wrap = !s.wrap))
            });
        })
    });
    ui.keyed("status", |ui| {
        ui.status_bar(|ui| {
            ui.label(Label::new(format!("Saved {} times", state.saved)));
        })
    });
}

fn node(app: &Driven<State>, path: &[&str]) -> glassmere_core::NodeSnapshot {
    let id = app.context.find(path).unwrap();
    app.context.node(id).unwrap()
}

fn key(app: &mut Driven<State>, key: Key) {
    app.context.event(Event::KeyDown {
        key,
        shift: false,
        repeat: false,
    });
    app.context.event(Event::KeyUp(key));
    app.frame();
}

#[test]
fn the_bars_say_what_they_are() {
    let app = Driven::new(ROOT, State::default(), view);
    let toolbar = node(&app, &["tools"]);
    assert_eq!(toolbar.semantics.role, Role::Toolbar);
    let status = node(&app, &["status"]);
    assert_eq!(status.semantics.role, Role::StatusBar);
}

#[test]
fn an_icon_tool_button_draws_its_icon_alone_and_keeps_its_label_as_its_name() {
    let app = Driven::new(ROOT, State::default(), view);
    let save = node(&app, &["tools", "$row", "save"]);
    assert_eq!(save.semantics.role, Role::Button);
    assert_eq!(save.semantics.label, "Save");
    let drawn = |needle: &str| {
        app.context.scene().primitives.iter().any(|primitive| {
            matches!(primitive, Primitive::Text { text, .. } | Primitive::StyledText { text, .. } if text == needle)
        })
    };
    assert!(!drawn("Save"), "the icon stands for the label");
    assert!(drawn("Wrap"), "a command without an icon shows its label");
    let images = app
        .context
        .scene()
        .primitives
        .iter()
        .filter(|primitive| matches!(primitive, Primitive::Image { .. }))
        .count();
    assert_eq!(images, 1);
}

#[test]
fn a_tool_button_is_its_commands_declaration() {
    let mut app = Driven::new(ROOT, State::default(), view);
    assert!(app.context.event(Event::Shortcut(Shortcut::primary('s'))));
    app.frame();
    assert_eq!(app.state().saved, 1, "the shortcut");
    assert!(app.context.event(Event::Command("save".into())));
    app.frame();
    assert_eq!(app.state().saved, 2, "a menu pick of the command");
}

#[test]
fn a_toggle_reports_its_state_and_follows_the_app() {
    let mut app = Driven::new(ROOT, State::default(), view);
    assert_eq!(node(&app, &["tools", "$row", "wrap"]).checked, Some(false));
    let wrap = app.context.find(&["tools", "$row", "wrap"]).unwrap();
    assert!(app.context.action(wrap, glassmere_core::Action::Activate));
    app.frame();
    app.frame();
    assert!(app.state().wrap);
    assert_eq!(node(&app, &["tools", "$row", "wrap"]).checked, Some(true));
}

#[test]
fn arrow_keys_move_along_the_toolbar() {
    let mut app = Driven::new(ROOT, State::default(), view);
    let save = app.context.find(&["tools", "$row", "save"]).unwrap();
    let wrap = app.context.find(&["tools", "$row", "wrap"]).unwrap();
    assert!(app.context.action(save, glassmere_core::Action::Focus));
    app.frame();
    key(&mut app, Key::ArrowRight);
    assert_eq!(app.context.focused(), Some(wrap));
    key(&mut app, Key::ArrowLeft);
    assert_eq!(app.context.focused(), Some(save));
}
