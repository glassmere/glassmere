//! `Effects::request_focus` aimed at a keyed container: a code editor, a
//! form or a panel focuses what it holds.
mod support;

use glassmere_core::{
    Button, CodeEditorOptions, DialogOptions, Event, FindState, FormField, Key, Length, Modifiers,
    Style, TextDocument, TextInput, TextOp, Ui, app::Action,
};
use glassmere_scene::{Point, Size};
use support::{Driven, on};

const ROOT: Size = Size::new(600.0, 400.0);

struct Page {
    document: TextDocument,
    find: FindState,
    text: String,
    hide_first: bool,
    disable_first: bool,
}

fn field(ui: &mut Ui<'_, Action<Page>>, label: &str, text: &str) {
    ui.text_input(
        TextInput::new(label),
        text,
        on(|s: &mut Page, text| s.text = text),
    );
}

fn page(state: &Page, ui: &mut Ui<'_, Action<Page>>) {
    ui.keyed("other", |ui| field(ui, "Other", &state.text));
    ui.keyed("code", |ui| {
        ui.code_editor(
            &state.document,
            CodeEditorOptions {
                label: "Source".into(),
                find: Some(&state.find),
                ..CodeEditorOptions::default()
            },
            on(|s: &mut Page, op: TextOp| s.document.apply(op)),
        );
    });
    ui.keyed("form", |ui| {
        ui.column(Style::default(), |ui| {
            ui.form_field(FormField::new("Name"), |ui| field(ui, "", &state.text));
        });
    });
    ui.keyed("panel", |ui| {
        ui.column(Style::default(), |ui| {
            ui.label("Panel");
            ui.keyed("first", |ui| {
                ui.column(Style::default().hidden(state.hide_first), |ui| {
                    ui.enabled(!state.disable_first, |ui| field(ui, "First", &state.text));
                });
            });
            field(ui, "Second", &state.text);
        });
    });
}

fn started(hide_first: bool, disable_first: bool, find_open: bool) -> Driven<Page> {
    let mut find = FindState::default();
    find.open = find_open;
    let page_state = Page {
        document: TextDocument::from_text("fn main() {}"),
        find,
        text: String::new(),
        hide_first,
        disable_first,
    };
    let mut driven = Driven::new(ROOT, page_state, page);
    driven.frame();
    driven.frame();
    driven
}

/// Asks for focus on `key` and returns the accessible name of what has it.
fn request(driven: &mut Driven<Page>, key: &'static str) -> Option<String> {
    driven.effects(move |_, effects| effects.request_focus(key));
    driven.frame();
    let focused = driven.context.focused()?;
    Some(driven.context.node(focused).unwrap().semantics.label)
}

#[test]
fn a_request_for_a_code_editor_focuses_its_text_even_with_the_find_bar_open() {
    for find_open in [false, true] {
        let mut driven = started(false, false, find_open);
        let area = driven.context.find(&["code", "$area"]).unwrap();
        let query = ["code", "$find", "$search", "$fields", "$query"];
        assert_eq!(driven.context.find(&query).is_some(), find_open);
        request(&mut driven, "code");
        assert_eq!(
            driven.context.focused(),
            Some(area),
            "find bar open: {find_open}"
        );
    }
}

#[test]
fn a_request_for_a_form_focuses_its_field() {
    let mut driven = started(false, false, false);
    assert_eq!(request(&mut driven, "form").as_deref(), Some("Name"));
}

#[test]
fn a_request_for_a_panel_focuses_its_first_focusable_widget() {
    let mut driven = started(false, false, false);
    assert_eq!(request(&mut driven, "panel").as_deref(), Some("First"));
}

#[test]
fn a_request_for_a_panel_skips_a_hidden_or_disabled_first_widget() {
    for (hide, disable) in [(true, false), (false, true)] {
        let mut driven = started(hide, disable, false);
        assert_eq!(
            request(&mut driven, "panel").as_deref(),
            Some("Second"),
            "hidden {hide}, disabled {disable}"
        );
    }
}

#[test]
fn a_request_for_a_key_that_names_nothing_focusable_leaves_the_focus() {
    let mut driven = started(true, false, false);
    assert_eq!(request(&mut driven, "other").as_deref(), Some("Other"));
    assert_eq!(
        request(&mut driven, "no such key").as_deref(),
        Some("Other")
    );
    assert_eq!(
        request(&mut driven, "first").as_deref(),
        Some("Other"),
        "a hidden container"
    );
}

#[test]
fn a_key_that_is_in_several_places_focuses_the_first_of_them() {
    let mut driven = Driven::new(ROOT, (), |(), ui| {
        for place in 0..8 {
            ui.keyed(format!("form{place}"), |ui| {
                ui.column(Style::default(), |ui| {
                    ui.keyed("name", |ui| {
                        let label = format!("Name {place}");
                        ui.text_input(TextInput::new(label), "", |_| support::act(|()| {}));
                    });
                });
            });
        }
    });
    driven.effects(|(), effects| effects.request_focus("name"));
    driven.frame();
    let focused = driven.context.focused().unwrap();
    assert_eq!(
        driven.context.node(focused).unwrap().semantics.label,
        "Name 0"
    );
}

/// The request is answered once the frame is painted, and after a tap no input
/// follows that would paint another.
#[test]
fn a_field_that_was_asked_to_take_the_focus_shows_it_without_more_input() {
    let mut driven = started(false, false, false);
    let without = driven.context.scene().primitives.clone();
    request(&mut driven, "code");
    while driven.context.animating() {
        driven.frame();
    }
    let shown = driven.context.scene().primitives.clone();
    assert_ne!(shown, without, "the ring and the caret");
}

#[test]
fn a_view_that_reads_the_focus_hears_of_one_it_was_asked_to_move() {
    let mut driven = Driven::new(ROOT, (), |(), ui| {
        let mut focused = false;
        ui.keyed("name", |ui| {
            let input = TextInput::new("Name");
            focused = ui
                .text_input(input, "", |_| support::act(|()| {}))
                .focused();
        });
        ui.keyed("state", |ui| {
            ui.label(if focused { "in" } else { "out" });
        });
    });
    driven.effects(|(), effects| effects.request_focus("name"));
    driven.frame();
    assert!(driven.context.animating(), "another frame is asked for");
    driven.frame();
    assert!(support::shows(&driven.context, "in"));
}

/// A key that arrives before the next frame is the dialog's.
#[test]
fn a_request_for_a_field_beneath_a_modal_dialog_waits_until_it_closes() {
    let mut driven = Driven::new(ROOT, true, |open: &bool, ui| {
        ui.keyed("beneath", |ui| ui.button("Beneath"));
        let options = DialogOptions::new("Working");
        ui.dialog("busy", *open, options, on(|_, _| ()), |ui| {
            ui.keyed("stop", |ui| ui.button("Stop"));
        });
    });
    let beneath = driven.context.find(&["beneath"]);
    let stop = driven.context.find(&["$dialog:busy", "$panel", "stop"]);
    assert_eq!(driven.context.focused(), stop);
    driven.effects(|_, effects| effects.request_focus("beneath"));
    driven.frame();
    assert_eq!(driven.context.focused(), stop);
    *driven.state_mut() = false;
    driven.frame();
    assert_eq!(driven.context.focused(), beneath);
}

/// An application that keeps the keyboard in one field asks in every update.
#[test]
fn a_request_for_what_has_the_focus_costs_no_further_frame() {
    let mut driven = started(false, false, false);
    request(&mut driven, "other");
    while driven.context.animating() {
        driven.frame();
    }
    request(&mut driven, "other");
    assert!(!driven.context.animating(), "nothing is left to show");
}

#[test]
fn a_request_for_a_button_that_a_key_holds_down_leaves_it_its_click() {
    let mut driven = Driven::new(ROOT, 0, |_: &u32, ui| {
        let go = Button::new("Go").on_click(support::act(|clicks: &mut u32| *clicks += 1));
        ui.keyed("go", |ui| ui.button(go));
    });
    driven.effects(|_, effects| effects.request_focus("go"));
    driven.frame();
    driven.context.event(Event::KeyDown {
        key: Key::Space,
        repeat: false,
        modifiers: Modifiers::default(),
    });
    driven.effects(|_, effects| effects.request_focus("go"));
    driven.frame();
    driven.context.event(Event::KeyUp(Key::Space));
    driven.frame();
    assert_eq!(*driven.state(), 1);
}

#[test]
fn a_request_for_a_focused_field_that_was_scrolled_away_shows_it_again() {
    let mut driven = Driven::new(ROOT, (), |(), ui| {
        ui.scroll(Style::default().height(Length::Px(200.0)), |ui| {
            ui.keyed("name", |ui| {
                ui.text_input(TextInput::new("Name"), "", |_| support::act(|()| {}));
            });
            for _ in 0..40 {
                ui.label("Row");
            }
        });
    });
    let settle = |driven: &mut Driven<()>| {
        driven.frame();
        while driven.context.animating() {
            driven.frame();
        }
    };
    let at = Point { x: 50.0, y: 100.0 };
    driven.context.event(Event::pointer_moved(at));
    driven.effects(|(), effects| effects.request_focus("name"));
    settle(&mut driven);
    let shown = driven.context.scene().primitives.clone();
    driven.context.event(Event::Scroll {
        delta_x: 0.0,
        delta_y: 300.0,
        modifiers: Modifiers::default(),
    });
    settle(&mut driven);
    assert_ne!(
        driven.context.scene().primitives,
        shown,
        "it is out of sight"
    );
    driven.effects(|(), effects| effects.request_focus("name"));
    settle(&mut driven);
    assert_eq!(driven.context.scene().primitives, shown);
}
