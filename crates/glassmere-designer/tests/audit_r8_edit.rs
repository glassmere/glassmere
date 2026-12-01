//! Pins what the documentation of `glassmere_designer::edit` says about the
//! text each function returns.
use glassmere::markup::{Element, Markup, Node};
use glassmere_designer::edit;

fn first(source: &str) -> Element {
    let markup = Markup::parse(source).unwrap();
    let Some(Node::Element(element)) = markup.nodes().first() else {
        panic!("no element");
    };
    element.clone()
}

fn child(source: &str, index: usize) -> Element {
    let column = first(source);
    let Node::Element(element) = &column.children[index] else {
        panic!("no element");
    };
    element.clone()
}

/// A property that is alone on its line takes the line with it, and a `;`
/// after it goes too; a property with others on its line leaves them.
#[test]
fn audit_r8_remove_property_takes_its_line_when_alone() {
    let source = "column {\n    padding: 12;\n    gap: 2\n}\n";
    let text = edit::remove_property(source, &first(source), "padding");
    assert_eq!(text, "column {\n    gap: 2\n}\n");

    let source = "column { padding: 12; gap: 2 }\n";
    let text = edit::remove_property(source, &first(source), "padding");
    assert_eq!(text, "column { gap: 2 }\n");

    let source = "column { gap: 2 }\n";
    assert_eq!(
        edit::remove_property(source, &first(source), "padding"),
        source
    );
}

/// An element that is alone on its line takes the line with it.
#[test]
fn audit_r8_remove_element_takes_its_line_when_alone() {
    let source = "column {\n    label \"a\"\n    label \"b\"\n}\n";
    let text = edit::remove_element(source, &child(source, 0));
    assert_eq!(text, "column {\n    label \"b\"\n}\n");

    let source = "column {\n    label \"a\";\n    label \"b\"\n}\n";
    let text = edit::remove_element(source, &child(source, 0));
    assert_eq!(text, "column {\n    label \"b\"\n}\n");
}

/// The text is written between the quotes as it is given, escapes and `{x}` included, so the
/// text of an element as the file has it (`Text::raw`) leaves the file as it was.
#[test]
fn audit_r8_set_text_writes_what_it_is_given() {
    let source = "label \"a\"\n";
    let element = first(source);
    assert_eq!(
        edit::set_text(source, &element, "q\\\" b\\\\ n\\n {x}"),
        "label \"q\\\" b\\\\ n\\n {x}\"\n"
    );
    let source = "label \"q\\\" b\\\\ n\\n {x}\" { gap: 1 }\n";
    let element = first(source);
    let raw = element.text.as_ref().unwrap().raw.clone();
    assert_eq!(edit::set_text(source, &element, &raw), source);
}
