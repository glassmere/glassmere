//! `Ui::popup_effects`: what floats over the page appears and disappears with
//! the effects it was given, and at once without them.
mod support;

use glassmere_core::{
    Action, Command, Context, DialogOptions, Easing, Effect, Event, Key, Menu, MenuEntry, MenuItem,
    PopoverOptions, Style, Transition, Ui,
};
use glassmere_scene::{Point, Primitive, Rect, Size};
use std::time::Duration;
use support::{Driven, act, bounds, center, click, key, on, shows};

const ROOT: Size = Size::new(900.0, 500.0);

type Handler<S> = glassmere_core::app::Action<S>;

/// 100 ms in and 200 ms out, linear.
fn enter() -> Option<Effect> {
    Some(fade(100))
}

fn exit() -> Option<Effect> {
    Some(fade(200))
}

fn fade(milliseconds: u64) -> Effect {
    Effect {
        transition: Transition::new(milliseconds).easing(Easing::Linear),
        ..Effect::fade(milliseconds)
    }
}

/// How opaque each layer drawn over `rect` alone is, in the order they are drawn.
fn layers(context: &Context, rect: Rect) -> Vec<f32> {
    let holds = |outer: Rect| {
        outer.x <= rect.x
            && outer.y <= rect.y
            && outer.x + outer.width >= rect.x + rect.width
            && outer.y + outer.height >= rect.y + rect.height
            && outer.width < ROOT.width
    };
    let mut open: i32 = 0;
    let mut found = Vec::new();
    for primitive in &context.scene().primitives {
        match primitive {
            Primitive::PushLayer {
                bounds, opacity, ..
            } => {
                open += 1;
                if holds(*bounds) {
                    found.push((opacity * 100.0).round() / 100.0);
                }
            }
            Primitive::PopLayer => open -= 1,
            _ => {}
        }
    }
    assert_eq!(open, 0, "every layer is closed");
    found
}

fn frame<S: 'static>(app: &mut Driven<S>, milliseconds: u64) {
    app.context.set_now(Duration::from_millis(milliseconds));
    app.frame();
}

#[derive(Default)]
struct Page {
    chosen: usize,
    popover: bool,
    dialog: bool,
    picked: Vec<usize>,
}

fn combo(state: &Page, ui: &mut Ui<'_, Handler<Page>>) {
    ui.keyed("fruit", |ui| {
        ui.combo_box(
            "Fruit",
            state.chosen,
            &["Apple", "Pear", "Quince"],
            on(|page: &mut Page, index| page.chosen = index),
        );
    });
}

#[test]
fn a_drop_down_list_fades_in_and_out_and_answers_from_its_first_frame() {
    let mut app = Driven::new(ROOT, Page::default(), |state, ui| {
        ui.popup_effects(enter(), exit(), |ui| combo(state, ui));
    });
    let at = center(&app.context, &["fruit"]);
    click(&mut app.context, at);
    frame(&mut app, 1000);
    let list = bounds(&app.context, &["fruit", "$popup"]);
    assert_eq!(layers(&app.context, list), [0.0]);
    frame(&mut app, 1050);
    assert_eq!(layers(&app.context, list), [0.5]);
    assert!(app.context.animating());

    // Half way in, a row is picked.
    let at = center(&app.context, &["fruit", "$popup", "2"]);
    click(&mut app.context, at);
    frame(&mut app, 1050);
    assert_eq!(app.state().chosen, 2);
    assert!(app.context.find(&["fruit", "$popup"]).is_none());
    // It goes from what it had come to: the ghost's own layer around it.
    assert_eq!(layers(&app.context, list), [1.0, 0.5]);
    frame(&mut app, 1150);
    assert_eq!(layers(&app.context, list), [0.5, 0.5]);
    assert!(shows(&app.context, "Pear"), "still fading");

    // What is fading takes no input.
    click(&mut app.context, at);
    frame(&mut app, 1200);
    assert_eq!(app.state().chosen, 2);
    frame(&mut app, 1250);
    assert_eq!(layers(&app.context, list), [0.0; 0]);
    assert!(!shows(&app.context, "Pear"));
    assert!(!app.context.animating());
}

#[test]
fn without_effects_popups_come_and_go_at_once() {
    let mut app = Driven::new(ROOT, Page::default(), |state, ui| {
        ui.popup_effects(enter(), exit(), |ui| {
            // Given back for a part of the view.
            ui.popup_effects(None, None, |ui| combo(state, ui));
        });
    });
    let at = center(&app.context, &["fruit"]);
    click(&mut app.context, at);
    frame(&mut app, 1000);
    let list = bounds(&app.context, &["fruit", "$popup"]);
    assert_eq!(layers(&app.context, list), [0.0; 0]);
    assert!(!app.context.animating());
    key(&mut app.context, Key::Escape);
    frame(&mut app, 1000);
    assert!(!shows(&app.context, "Pear"));
    assert!(!app.context.animating());
}

#[test]
fn reduced_motion_leaves_popups_without_their_effects() {
    let mut app = Driven::new(ROOT, Page::default(), |state, ui| {
        ui.popup_effects(enter(), exit(), |ui| combo(state, ui));
    });
    app.context.set_reduced_motion(true);
    let at = center(&app.context, &["fruit"]);
    click(&mut app.context, at);
    frame(&mut app, 1000);
    let list = bounds(&app.context, &["fruit", "$popup"]);
    assert_eq!(layers(&app.context, list), [0.0; 0]);
    key(&mut app.context, Key::Escape);
    frame(&mut app, 1010);
    assert!(!shows(&app.context, "Pear"));
    assert!(!app.context.animating());
}

#[test]
fn a_context_menu_fades_where_it_was_opened() {
    let mut app = Driven::new(ROOT, Page::default(), |_, ui| {
        ui.popup_effects(enter(), exit(), |ui| {
            let items = [MenuItem::new("Copy"), MenuItem::new("Delete")];
            let pick = on(|page: &mut Page, index| page.picked.push(index));
            let area = Style::default().padding(80.0);
            ui.keyed("row", |ui| {
                ui.context_menu(&items, area, pick, |ui| {
                    ui.label("A row");
                });
            });
        });
    });
    let at = center(&app.context, &["row"]);
    app.context.event(Event::ContextMenu(at));
    frame(&mut app, 1000);
    let menu = bounds(&app.context, &["row", "$popup"]);
    assert_eq!(layers(&app.context, menu), [0.0]);
    frame(&mut app, 1100);
    assert_eq!(layers(&app.context, menu), [0.0; 0], "there");
    key(&mut app.context, Key::Escape);
    frame(&mut app, 1200);
    frame(&mut app, 1300);
    assert_eq!(layers(&app.context, menu), [0.5]);
    frame(&mut app, 1400);
    assert!(!shows(&app.context, "Copy"));
}

/// The submenu is drawn over the window and not in the menu it is opened
/// from, whose copy therefore does not hold it.
#[test]
fn a_submenu_fades_out_with_its_menu() {
    let mut app = Driven::new(ROOT, Page::default(), |_, ui| {
        let command = |id: &str| MenuEntry::Command(Command::with_id(id, id, None));
        let menu = Menu::new([
            command("New"),
            MenuEntry::submenu("Recent", [command("a.txt"), command("b.txt")]),
        ]);
        ui.popup_effects(enter(), exit(), |ui| {
            ui.keyed("file", |ui| ui.command_menu("File", &menu));
        });
        for id in ["New", "a.txt", "b.txt"] {
            ui.keyed(id, |ui| {
                ui.command_button(&Command::with_id(id, "x", None), act(|_: &mut Page| {}));
            });
        }
    });
    let button = app.context.find(&["file"]).unwrap();
    assert!(app.context.action(button, Action::Expand));
    frame(&mut app, 1000);
    let at = center(&app.context, &["file", "$popup", "1"]);
    click(&mut app.context, at);
    frame(&mut app, 2000);
    frame(&mut app, 2100);
    let menu = bounds(&app.context, &["file", "$popup"]);
    let submenu = bounds(&app.context, &["file", "$popup", "1", "$popup"]);
    assert_eq!(layers(&app.context, submenu), [0.0; 0], "there");

    // A press beside them closes both.
    click(&mut app.context, Point { x: 880.0, y: 480.0 });
    frame(&mut app, 3000);
    assert!(app.context.find(&["file", "$popup"]).is_none());
    frame(&mut app, 3100);
    assert_eq!(layers(&app.context, menu), [0.5]);
    assert_eq!(layers(&app.context, submenu), [0.5]);
    assert!(shows(&app.context, "a.txt") && shows(&app.context, "Recent"));
    frame(&mut app, 3200);
    assert!(!shows(&app.context, "a.txt") && !shows(&app.context, "Recent"));
    assert!(!app.context.animating());
}

#[test]
fn a_popover_takes_the_effects_it_has_none_of_itself() {
    let mut app = Driven::new(ROOT, Page::default(), |state: &Page, ui| {
        ui.popup_effects(enter(), exit(), |ui| {
            ui.keyed("anchor", |ui| ui.button("Options"));
            let options = PopoverOptions {
                style: Style::default().exit(fade(400)),
                ..PopoverOptions::default()
            };
            ui.keyed("panel", |ui| {
                ui.popover(
                    state.popover,
                    options,
                    on(|page: &mut Page, open| page.popover = open),
                    |ui| {
                        ui.label("Sort by name");
                    },
                );
            });
        });
    });
    app.state_mut().popover = true;
    frame(&mut app, 1000);
    frame(&mut app, 1050);
    let panel = bounds(&app.context, &["anchor", "panel"]);
    assert_eq!(layers(&app.context, panel), [0.5], "the one given to it");
    frame(&mut app, 1100);
    app.state_mut().popover = false;
    frame(&mut app, 2000);
    frame(&mut app, 2100);
    assert_eq!(layers(&app.context, panel), [0.75], "its own");
}

#[test]
fn a_list_open_in_a_dialog_fades_out_with_it() {
    let mut app = Driven::new(ROOT, Page::default(), |state: &Page, ui| {
        ui.popup_effects(enter(), exit(), |ui| {
            ui.dialog(
                "order",
                state.dialog,
                DialogOptions::new("Order").style(Style::default().exit(fade(200))),
                on(|page: &mut Page, open| page.dialog = open),
                |ui| combo(state, ui),
            );
        });
    });
    app.state_mut().dialog = true;
    frame(&mut app, 1000);
    let field = support::labelled(&app.context, glassmere_core::Role::ComboBox, "Fruit");
    click(
        &mut app.context,
        Point {
            x: field.x + 8.0,
            y: field.y + 8.0,
        },
    );
    frame(&mut app, 2000);
    frame(&mut app, 2100);
    assert!(shows(&app.context, "Quince"));
    app.state_mut().dialog = false;
    frame(&mut app, 3000);
    frame(&mut app, 3100);
    assert!(shows(&app.context, "Quince"), "both are fading");
    frame(&mut app, 3200);
    assert!(!shows(&app.context, "Quince"));
    assert!(!app.context.animating());
}
