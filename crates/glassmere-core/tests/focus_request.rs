//! `Effects::request_focus` aimed at a keyed container: a code editor, a
//! form or a panel focuses what it holds.
mod support;

use glassmere_core::{
    CodeEditorOptions, FindState, FormField, Style, TextDocument, TextInput, TextOp, Ui,
    app::Action,
};
use glassmere_scene::Size;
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
