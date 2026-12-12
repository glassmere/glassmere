//! Pins what the documentation of `Msg` says each message does to the file
//! and to the selection.
use glassmere::{Point, Size};
use glassmere_designer::{Designer, Msg};
use glassmere_testing::Harness;
use std::path::PathBuf;

const VIEW: &str = "data { name: \"Ada\" }\n\ncolumn { padding: 12\n    label \"Hello, {name}\"\n    if name { label \"Named\" }\n    button \"Go\" { on-click: go }\n    for item in items { label \"Item\" }\n}\n";

fn open(name: &str, text: &str) -> (Harness<Designer>, PathBuf) {
    let path = std::env::temp_dir().join(format!(
        "glassmere-designer-r8-{}-{name}.glass",
        std::process::id()
    ));
    std::fs::write(&path, text).unwrap();
    let designer = Designer::open(&path).unwrap();
    (Harness::app(Size::new(1280.0, 800.0), designer), path)
}

fn saved(path: &PathBuf) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// With nothing selected every edit message leaves the file as it is.
#[test]
fn edits_need_a_selection() {
    let (mut harness, path) = open("none", VIEW);
    harness.send(Msg::NewName("gap".into()));
    harness.send(Msg::NewValue("4".into()));
    harness.send(Msg::Palette(0));
    for message in [
        Msg::Text("x".into()),
        Msg::Class("x".into()),
        Msg::Property("gap".into(), "4".into()),
        Msg::RemoveProperty("padding".into()),
        Msg::AddProperty,
        Msg::Delete,
        Msg::Move(true),
        Msg::Move(false),
        Msg::Add(true),
        Msg::Add(false),
    ] {
        harness.send(message);
        assert_eq!(saved(&path), VIEW);
    }
    std::fs::remove_file(path).unwrap();
}

/// While the file does not parse its elements cannot be edited.
#[test]
fn edits_need_a_file_that_parses() {
    let broken = "column {\n    label \"x\"\n";
    let (mut harness, path) = open("broken", broken);
    harness.send(Msg::Select(0));
    harness.send(Msg::NewName("gap".into()));
    harness.send(Msg::NewValue("4".into()));
    for message in [
        Msg::Text("y".into()),
        Msg::Class("c".into()),
        Msg::Property("gap".into(), "4".into()),
        Msg::RemoveProperty("gap".into()),
        Msg::AddProperty,
        Msg::Delete,
        Msg::Move(true),
        Msg::Move(false),
        Msg::Add(true),
        Msg::Add(false),
    ] {
        harness.send(message);
        assert_eq!(saved(&path), broken);
    }
    std::fs::remove_file(path).unwrap();
}

/// A move stops at either end of its list, and does nothing where the
/// neighbour is an `if` or a `for`, or where the element is in a component.
#[test]
fn move_limits() {
    let (mut harness, path) = open("move", VIEW);
    // Elements: 0 column, 1 label, 2 if, 3 label in it, 4 button, 5 for, 6 label in it.
    harness.send(Msg::Select(1));
    harness.send(Msg::Move(true));
    assert_eq!(saved(&path), VIEW);
    harness.send(Msg::Move(false));
    assert_eq!(saved(&path), VIEW);
    harness.send(Msg::Select(4));
    harness.send(Msg::Move(true));
    assert_eq!(saved(&path), VIEW);
    harness.send(Msg::Move(false));
    assert_eq!(saved(&path), VIEW);
    harness.send(Msg::Select(0));
    harness.send(Msg::Move(true));
    harness.send(Msg::Move(false));
    assert_eq!(saved(&path), VIEW);
    std::fs::remove_file(path).unwrap();

    let source = "component Card {\n    label \"a\"\n    label \"b\"\n}\nCard\n";
    let (mut harness, path) = open("component", source);
    harness.send(Msg::Select(0));
    harness.send(Msg::Move(false));
    assert_eq!(saved(&path), source);
    std::fs::remove_file(path).unwrap();
}

/// Both fields have to be filled in, the message says so, and a property the
/// element has already is given the new value.
#[test]
fn add_property() {
    let (mut harness, path) = open("add", VIEW);
    harness.send(Msg::Select(0));
    // One field, or only spaces in either, is not enough.
    for (name, value) in [("", ""), ("gap", ""), ("", "4"), ("  ", "4"), ("gap", "  ")] {
        harness.send(Msg::NewName(name.into()));
        harness.send(Msg::NewValue(value.into()));
        harness.send(Msg::AddProperty);
        assert_eq!(saved(&path), VIEW, "{name:?} {value:?}");
    }
    harness.by_label("a property needs a name and a value");
    harness.send(Msg::NewName("padding".into()));
    harness.send(Msg::NewValue("20".into()));
    harness.send(Msg::AddProperty);
    assert!(saved(&path).contains("column { padding: 20\n"));
    // Spaces around a name and a value are not written.
    harness.send(Msg::NewName("  gap ".into()));
    harness.send(Msg::NewValue(" 4  ".into()));
    harness.send(Msg::AddProperty);
    assert!(saved(&path).contains("column { gap: 4; padding: 20\n"));
    std::fs::remove_file(path).unwrap();
}

/// A press is taken only in pick mode, which it ends, and it clears the
/// selection when nothing of the file is under it.
#[test]
fn pick_mode() {
    let (mut harness, path) = open("pick", VIEW);
    let go = harness.by_label("Go");
    let bounds = harness.context().node(go).unwrap().bounds;
    let inside = Point {
        x: bounds.x + bounds.width / 2.0,
        y: bounds.y + bounds.height / 2.0,
    };
    harness.send(Msg::Select(0));
    harness.send(Msg::PickAt(inside));
    harness.run();
    assert_eq!(harness.state().selected(), Some(0));
    harness.send(Msg::TogglePick);
    harness.send(Msg::PickAt(inside));
    harness.run();
    assert_eq!(harness.state().selected(), Some(4));
    // The mode ended with that press.
    harness.send(Msg::Select(0));
    harness.send(Msg::PickAt(inside));
    harness.run();
    assert_eq!(harness.state().selected(), Some(0));
    harness.send(Msg::TogglePick);
    harness.send(Msg::PickAt(Point { x: 2.0, y: 2.0 }));
    harness.run();
    assert_eq!(harness.state().selected(), None);
    std::fs::remove_file(path).unwrap();
}

/// An empty class removes the class, and `Add` puts the chosen element last
/// inside the selection or next after it.
#[test]
fn class_and_add() {
    let (mut harness, path) = open("class", VIEW);
    harness.send(Msg::Select(1));
    harness.send(Msg::Class("title".into()));
    assert!(saved(&path).contains("label.title \"Hello, {name}\""));
    harness.send(Msg::Class(String::new()));
    assert_eq!(saved(&path), VIEW);

    harness.send(Msg::Select(0));
    harness.send(Msg::Palette(6));
    harness.send(Msg::Add(true));
    assert!(saved(&path).contains("    slider \"Value\"\n}\n"));
    harness.send(Msg::Select(4));
    harness.send(Msg::Palette(11));
    harness.send(Msg::Add(false));
    assert!(saved(&path).contains("button \"Go\" { on-click: go }\n    spacer\n"));
    std::fs::remove_file(path).unwrap();
}

/// Only events with a name that no `bind` stored are logged, and `ClearLog`
/// empties the log.
#[test]
fn event_log() {
    let source = "data { text: \"t\" }\ncolumn {\n    button \"Go\" { on-click: go }\n    input \"Field\" { bind: text; on-change: edited }\n    checkbox \"Box\" { on-toggle: toggled }\n}\n";
    let (mut harness, path) = open("log", source);
    let go = harness.by_label("Go");
    harness.click(go);
    harness.by_label("go()");
    let field = harness.by_label("Field");
    harness.focus(field);
    harness.type_text("!");
    let stored = harness
        .context()
        .snapshots()
        .into_iter()
        .any(|node| node.semantics.label == "text" && node.value.as_deref() == Some("t!"));
    assert!(stored);
    assert!(harness.query_label("edited() = t!").is_none());
    let checkbox = harness.by_label("Box");
    harness.click(checkbox);
    harness.by_label("toggled() = true");
    harness.send(Msg::ClearLog);
    assert!(harness.query_label("go()").is_none());
    assert!(harness.query_label("toggled() = true").is_none());
    std::fs::remove_file(path).unwrap();
}

/// An index past the end of the palette or of the preview sizes chooses the
/// last one; it does not stop the designer.
#[test]
fn a_palette_or_size_index_past_the_end_chooses_the_last() {
    let (mut harness, path) = open("clamp", VIEW);
    harness.send(Msg::Palette(40));
    harness.send(Msg::Size(40));
    // Adding with the palette choice and drawing the preview both read the
    // chosen entries.
    harness.send(Msg::Select(0));
    harness.send(Msg::Add(true));
    harness.run();
    // The last entry of the palette is a spacer, and of the sizes 390 x 844.
    assert!(saved(&path).contains("    spacer\n}\n"), "{}", saved(&path));
    let size = harness.by_label("Preview size");
    let size = harness.context().node(size).unwrap();
    assert_eq!(size.value.as_deref(), Some("390 x 844"));
    std::fs::remove_file(path).unwrap();
}
