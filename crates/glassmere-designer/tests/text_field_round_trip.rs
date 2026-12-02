//! Pins that the Text field of the designer shows the text as it stands in the file, that
//! `Msg::Text` writes what it is given between the quotes, and that selecting an element and
//! changing its text by one character leaves the other characters as they were.
use glassmere::Size;
use glassmere_designer::{Designer, Msg};
use glassmere_testing::Harness;
use std::path::PathBuf;

fn open(name: &str, text: &str) -> (Harness<Designer>, PathBuf) {
    let path = std::env::temp_dir().join(format!(
        "glassmere-designer-text-{}-{name}.glass",
        std::process::id()
    ));
    std::fs::write(&path, text).unwrap();
    let designer = Designer::open(&path).unwrap();
    (Harness::app(Size::new(1280.0, 800.0), designer), path)
}

fn saved(path: &PathBuf) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// What the Text field holds: the node that has the field's name and a value, not the caption
/// above it.
fn field(harness: &Harness<Designer>) -> String {
    harness
        .context()
        .snapshots()
        .into_iter()
        .find(|node| node.semantics.label == "Text" && node.value.is_some())
        .and_then(|node| node.value)
        .expect("the Text field")
}

/// The repro: a text with an escaped quote, selected and given one more character.
#[test]
fn a_quote_in_the_text_is_not_escaped_a_second_time() {
    let (mut harness, path) = open("quote", "label \"a\\\"b\"\n");
    harness.send(Msg::Select(0));
    assert_eq!(field(&harness), "a\\\"b");
    harness.send(Msg::Text("a\\\"bc".into()));
    assert_eq!(saved(&path), "label \"a\\\"bc\"\n");
    assert_eq!(field(&harness), "a\\\"bc");
    std::fs::remove_file(path).unwrap();
}

/// Quotes, backslashes, a newline, a tab, an escape the parser reads as its character, braces
/// and a value: each text is shown as written, and a character added to the end of it changes
/// nothing else in the file.
#[test]
fn adding_a_character_keeps_every_other_character_of_the_text() {
    let texts = [
        r#"say \"hi\""#,
        r"back\\slash and \\\\ two",
        r"line one\nline two",
        r"tab\there",
        r"odd \x escape and \{ brace",
        r"{{braces}} and {name}",
        r#"Hi {len("ab")}"#,
        "",
    ];
    for (index, text) in texts.iter().enumerate() {
        let source = format!("data {{ name: \"x\" }}\nlabel \"{text}\" {{ padding: 4 }}\n");
        let (mut harness, path) = open(&format!("round-{index}"), &source);
        harness.send(Msg::Select(0));
        assert_eq!(
            field(&harness),
            *text,
            "the field shows the text as written"
        );
        harness.send(Msg::Text(format!("{text}!")));
        assert_eq!(
            saved(&path),
            format!("data {{ name: \"x\" }}\nlabel \"{text}!\" {{ padding: 4 }}\n"),
            "{text}"
        );
        // The same message with the text as it is changes nothing.
        harness.send(Msg::Text((*text).to_owned()));
        assert_eq!(saved(&path), source, "{text}");
        std::fs::remove_file(path).unwrap();
    }
}

/// An element without text gets the text between quotes, as given.
#[test]
fn an_element_without_text_is_given_it_as_written() {
    let (mut harness, path) = open("none", "column {\n    label\n}\n");
    harness.send(Msg::Select(1));
    harness.send(Msg::Text("a\\\"b\\\\c\\nd".into()));
    assert_eq!(saved(&path), "column {\n    label \"a\\\"b\\\\c\\nd\"\n}\n");
    std::fs::remove_file(path).unwrap();
}

/// A quote that no backslash escapes would end the text, so it is not written: the file stays as
/// it is, and the field keeps what was typed.
#[test]
fn a_bare_quote_stays_in_the_field_and_out_of_the_file() {
    let source = "label \"a\"\n";
    let (mut harness, path) = open("bare", source);
    harness.send(Msg::Select(0));
    // The file would still parse, as a label with a property block and a comment.
    harness.send(Msg::Text("a\" { padding: 4 } //".into()));
    assert_eq!(saved(&path), source);
    assert_eq!(field(&harness), "a\" { padding: 4 } //");
    // A newline is not allowed inside the quotes either.
    harness.send(Msg::Text("a\nb".into()));
    assert_eq!(saved(&path), source);
    harness.send(Msg::Text("ab".into()));
    assert_eq!(saved(&path), "label \"ab\"\n");
    std::fs::remove_file(path).unwrap();
}
