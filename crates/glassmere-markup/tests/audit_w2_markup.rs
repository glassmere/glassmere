//! Pins what docs/markup.md says: its example parses, errors read as quoted, and the
//! language features the page lists behave as described.
use glassmere_core::{App, Effects, Ui};
use glassmere_markup::{Markup, MarkupEvent, Values};
use glassmere_scene::Size;
use glassmere_testing::Harness;

const COUNTER: &str = r##"// counter.glass
data { count: 3, name: "Ada" }            // values to preview with

column { padding: 24; gap: 12
    label.title "Hello, {name}"
    label "Clicked {count} times"
    row { gap: 8
        button "Decrease" { on-click: decrease; enabled: count > 0 }
        button "Increase" { on-click: increase; background: #16695f }
    }
    input "Name" { bind: name; placeholder: "Who are you?" }
    if count >= 10 { label "That is a lot." } else { label "Keep going." }
    for item, index in items { label "{index + 1}. {item.title}" }
}
"##;

#[test]
fn the_example_of_the_page_parses_and_its_data_block_is_the_defaults() {
    let markup = Markup::parse(COUNTER).unwrap();
    assert_eq!(markup.defaults().get("count").and_then(|v| v.number()), Some(3.0));
    assert_eq!(markup.defaults().get("name").map(|v| v.to_string()), Some("Ada".into()));
}

#[test]
fn the_error_of_the_page_is_what_the_parser_says() {
    let error = Markup::parse("column {\n    buton \"x\"\n}").unwrap_err();
    assert!(
        error.to_string().starts_with("line 2, column 5: unknown element `buton`; there are column, row, box,"),
        "{error}"
    );
}

#[test]
fn properties_end_at_a_newline_or_a_semicolon_and_components_take_text_or_properties() {
    let markup = Markup::parse(
        "component Card(title, body) {\n    column { label \"{title}\"; label \"{body}\" }\n}\n\
         column {\n    Card { title: \"Hello\"; body: text }\n    Card \"Hi\"\n    box { padding: 12\n gap: 3; radius: 4 }\n    box { padding: {n} 8; hover.background: #22b0a0 }\n}",
    );
    assert!(markup.is_ok(), "{markup:?}");
}

struct View {
    markup: Markup,
    values: Values,
}

impl App for View {
    type Message = MarkupEvent;
    fn update(&mut self, event: MarkupEvent, _: &mut Effects<'_, MarkupEvent>) {
        self.values.apply(&event);
    }
    fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
        self.markup.show(ui, &self.values, |event| event);
    }
}

/// A file that is changed above a field and read again keeps the field's focus and caret:
/// the widgets are matched by the order the elements were written in.
#[test]
fn a_reloaded_view_keeps_the_focus_and_the_caret_of_a_field() {
    let source = |heading: &str| {
        format!(
            "column {{\n    label \"{heading}\"\n    input \"Name\" {{ bind: name }}\n    button \"Go\" {{ on-click: go }}\n}}"
        )
    };
    let mut values = Values::new();
    values.set("name", "");
    let mut harness = Harness::app(
        Size::new(400.0, 300.0),
        View {
            markup: Markup::parse(&source("One")).unwrap(),
            values,
        },
    );
    let field = harness.by_label("Name");
    harness.focus(field);
    harness.type_text("ab");
    harness.press(glassmere_core::Key::ArrowLeft);
    harness.app_mut().markup = Markup::parse(&source("Another heading")).unwrap();
    harness.send(MarkupEvent::default());
    assert!(harness.query_label("Another heading").is_some(), "the new file is shown");
    assert_eq!(harness.context().focused(), Some(harness.by_label("Name")), "same widget, still focused");
    harness.type_text("X");
    assert_eq!(harness.app_mut().values.get("name").map(|v| v.to_string()), Some("aXb".into()));
}
