//! Toolbars and status bars: tool buttons are their commands' declarations,
//! icon buttons keep their label as their name, toggles report their state,
//! arrow keys move along a toolbar, and both bars say what they are.
mod support;

use glassmere_core::app::Action as Msg;
use glassmere_core::{
    Command, Event, FocusScope, Icon, Key, Label, Modifiers, Role, Shortcut, Style, TOOLTIP_DELAY,
    Ui,
};
use glassmere_scene::{Image, Primitive, Size};
use support::{Driven, act, center};

const ROOT: Size = Size::new(600.0, 400.0);

/// How many times each tool ran, and whether "Wrap" is on.
#[derive(Default)]
struct State {
    saved: u32,
    wrap: bool,
}

thread_local! {
    /// Made once: an image equals only itself.
    static ICON: Icon = Icon::new(Image::from_rgba8(2, 2, [255, 0, 0, 255].repeat(4)).unwrap());
}

fn icon() -> Icon {
    ICON.with(Clone::clone)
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
        });
    });
    ui.keyed("status", |ui| {
        ui.status_bar(|ui| {
            ui.label(Label::new(format!("Saved {} times", state.saved)));
        });
    });
}

fn node(app: &Driven<State>, path: &[&str]) -> glassmere_core::NodeSnapshot {
    let id = app.context.find(path).unwrap();
    app.context.node(id).unwrap()
}

fn key(app: &mut Driven<State>, key: Key) {
    app.context.event(Event::KeyDown {
        key,
        modifiers: Modifiers::default(),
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

/// A status bar too long for a narrow window: about 600 px of items.
fn crowded(_: &State, ui: &mut Ui<'_, Msg<State>>) {
    ui.keyed("status", |ui| {
        ui.status_bar(|ui| {
            let items = [
                "Ln 120, byte 4096",
                "3 cursors",
                "12 problems",
                "modified",
                "last link: https://example.org/docs",
            ];
            for (index, item) in items.into_iter().enumerate() {
                ui.keyed(format!("item-{index}"), |ui| ui.label(item));
            }
        });
    });
}

#[test]
fn a_status_bar_wraps_its_items_in_a_narrow_window_instead_of_cutting_them() {
    let item =
        |app: &Driven<State>, index: usize| node(app, &["status", &format!("item-{index}")]).bounds;
    let wide = Driven::new(Size::new(900.0, 240.0), State::default(), crowded);
    let one_line = item(&wide, 0).y;
    for index in 0..5 {
        assert_eq!(
            item(&wide, index).y,
            one_line,
            "item {index} in a wide window"
        );
    }
    let one_line_height = node(&wide, &["status"]).bounds.height;

    let narrow = Driven::new(Size::new(320.0, 240.0), State::default(), crowded);
    for index in 0..5 {
        let bounds = item(&narrow, index);
        assert!(
            bounds.x + bounds.width <= 320.0,
            "item {index} is cut: {bounds:?}"
        );
    }
    let bar = node(&narrow, &["status"]).bounds;
    assert!(
        bar.height > one_line_height,
        "the bar has a second line: {bar:?}"
    );
    assert!(item(&narrow, 4).y > one_line, "the longest item moved down");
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
fn a_tool_buttons_tooltip_is_its_label_and_adds_its_shortcut() {
    let mut app = Driven::new(ROOT, State::default(), view);
    let drawn = |app: &Driven<State>, needle: &str| {
        app.context
            .scene()
            .primitives
            .iter()
            .filter(|primitive| {
                matches!(primitive, Primitive::Text { text, .. } | Primitive::StyledText { text, .. } if text == needle)
            })
            .count()
    };
    let save = format!("Save ({})", Shortcut::primary('s').describe());
    for (key, tooltip) in [("save", save.as_str()), ("wrap", "Wrap")] {
        // A fresh pointer position and the time of a dwell on it.
        app.context.set_now(std::time::Duration::ZERO);
        app.context
            .event(Event::pointer_moved(glassmere_scene::Point {
                x: 590.0,
                y: 390.0,
            }));
        app.frame();
        let before = drawn(&app, tooltip);
        let at = center(&app.context, &["tools", "$row", key]);
        app.context.event(Event::pointer_moved(at));
        app.context.set_now(TOOLTIP_DELAY);
        app.frame();
        assert_eq!(drawn(&app, tooltip), before + 1, "the tooltip of {key}");
    }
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

/// A command in a toolbar belongs to what holds the toolbar: a scoped one
/// fires while the focus is anywhere in its panel, and the same shortcut
/// twice in one panel is still reported.
fn panel(_: &State, ui: &mut Ui<'_, Msg<State>>) {
    ui.keyed("panel", |ui| {
        ui.focus_scope(FocusScope::default(), Style::default(), |ui| {
            ui.keyed("tools", |ui| {
                ui.toolbar(|ui| {
                    let save = Command {
                        scoped: true,
                        ..Command::with_id("save", "Save", Some(Shortcut::primary('s')))
                    };
                    ui.tool_button(&save, act(|s: &mut State| s.saved += 1));
                });
            });
            ui.keyed("other", |ui| ui.button("Other"));
        });
    });
    ui.keyed("outside", |ui| ui.button("Outside"));
}

#[test]
fn a_toolbar_command_belongs_to_the_panel_around_it() {
    let mut app = Driven::new(ROOT, State::default(), panel);
    let save = Shortcut::primary('s');
    // Nothing has the focus, and then what is outside the panel has it.
    assert!(!app.context.event(Event::Shortcut(save.clone())));
    let outside = app.context.find(&["outside"]).unwrap();
    assert!(app.context.action(outside, glassmere_core::Action::Focus));
    app.frame();
    assert!(!app.context.event(Event::Shortcut(save.clone())));
    app.frame();
    assert_eq!(app.state().saved, 0, "outside the panel");
    let other = app.context.find(&["panel", "other"]).unwrap();
    assert!(app.context.action(other, glassmere_core::Action::Focus));
    app.frame();
    assert!(app.context.event(Event::Shortcut(save)));
    app.frame();
    assert_eq!(app.state().saved, 1);
}

/// Two toolbars with `s` in two panels, or twice in one.
fn panels(count: usize) -> impl Fn(&State, &mut Ui<'_, Msg<State>>) {
    move |_, ui| {
        for index in 0..count {
            ui.keyed(format!("panel-{index}"), |ui| {
                ui.focus_scope(FocusScope::default(), Style::default(), |ui| {
                    ui.toolbar(|ui| {
                        let save = Command {
                            scoped: true,
                            ..Command::with_id("save", "Save", Some(Shortcut::primary('s')))
                        };
                        ui.tool_button(&save, act(|s: &mut State| s.saved += 1));
                    });
                    ui.keyed("other", |ui| ui.button("Other"));
                });
            });
        }
    }
}

#[test]
fn two_panels_may_bind_the_same_keys_and_each_hears_its_own() {
    let mut app = Driven::new(ROOT, State::default(), panels(2));
    for (index, expected) in [(0, 1), (1, 2)] {
        let other = app
            .context
            .find(&[&format!("panel-{index}"), "other"])
            .unwrap();
        assert!(app.context.action(other, glassmere_core::Action::Focus));
        app.frame();
        assert!(app.context.event(Event::Shortcut(Shortcut::primary('s'))));
        app.frame();
        assert_eq!(app.state().saved, expected, "panel {index}");
    }
    assert!(!support::misuse_reported(&app.context, "duplicate"));
}

#[test]
#[cfg_attr(
    debug_assertions,
    should_panic(expected = "duplicate enabled command shortcut in one scope")
)]
fn the_same_shortcut_twice_in_one_panel_is_reported() {
    // Two toolbars, one panel: both commands answer to it.
    let twice = |_: &State, ui: &mut Ui<'_, Msg<State>>| {
        ui.focus_scope(FocusScope::default(), Style::default(), |ui| {
            for name in ["first", "second"] {
                ui.keyed(name, |ui| {
                    ui.toolbar(|ui| {
                        let save = Command::with_id(name, "Save", Some(Shortcut::primary('s')));
                        ui.tool_button(&save, act(|s: &mut State| s.saved += 1));
                    });
                });
            }
        });
    };
    let app = Driven::new(ROOT, State::default(), twice);
    // With its own message: the source of the assertion, which a failure
    // prints otherwise, holds the text `should_panic` looks for.
    assert!(
        support::misuse_reported(&app.context, "duplicate enabled command shortcut"),
        "not reported"
    );
}
