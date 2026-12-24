use glassmere::markup::{Markup, Node};
use glassmere::{NodeId, Point, Role, Size};
use glassmere_designer::{Designer, Msg};
use glassmere_testing::Harness;
use std::path::PathBuf;

const VIEW: &str = "data { name: \"Ada\" }\n\ncolumn { padding: 12; gap: 8\n    label \"Hello, {name}\"\n    button \"Go\" { on-click: go }\n}\n";

/// A designer on its own copy of `VIEW`.
fn open(name: &str) -> (Harness<Designer>, PathBuf) {
    let path = std::env::temp_dir().join(format!(
        "glassmere-designer-{}-{name}.glass",
        std::process::id()
    ));
    std::fs::write(&path, VIEW).unwrap();
    let designer = Designer::open(&path).unwrap();
    (Harness::app(Size::new(1280.0, 800.0), designer), path)
}

fn saved(path: &PathBuf) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn a_pick_in_the_preview_selects_the_element_and_edits_reach_the_file() {
    let (mut harness, path) = open("pick");
    harness.by_label("Hello, Ada");
    let go = harness.by_label("Go");
    let bounds = harness.context().node(go).unwrap().bounds;
    harness.send(Msg::TogglePick);
    harness.send(Msg::PickAt(Point {
        x: bounds.x + bounds.width / 2.0,
        y: bounds.y + bounds.height / 2.0,
    }));
    harness.run();
    harness.by_label("button, line 5");

    harness.send(Msg::Text("Start".into()));
    harness.by_label("Start");
    assert!(saved(&path).contains("button \"Start\" { on-click: go }"));

    harness.send(Msg::Property("background".into(), "#16695f".into()));
    assert!(saved(&path).contains("{ background: #16695f; on-click: go }"));

    // A value that does not parse stays in its field and out of the file.
    harness.send(Msg::Property("background".into(), "#16".into()));
    assert!(saved(&path).contains("background: #16695f"));
    harness.send(Msg::Property("background".into(), "#166534".into()));
    assert!(saved(&path).contains("background: #166534;"));

    harness.send(Msg::RemoveProperty("background".into()));
    assert!(saved(&path).contains("button \"Start\" { on-click: go }"));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn elements_are_added_moved_and_deleted() {
    let (mut harness, path) = open("arrange");
    let label = harness.by_label("label  \"Hello, {name}\"");
    harness.click(label);
    harness.by_label("label, line 4");

    harness.send(Msg::Move(false));
    assert!(
        saved(&path).contains("    button \"Go\" { on-click: go }\n    label \"Hello, {name}\"\n")
    );
    // The selection follows the element it moved.
    harness.by_label("label, line 5");
    harness.send(Msg::Move(true));
    assert_eq!(saved(&path), VIEW);
    harness.by_label("label, line 4");

    harness.send(Msg::Palette(0));
    harness.send(Msg::Add(false));
    assert!(saved(&path).contains("    label \"Hello, {name}\"\n    label \"Text\"\n"));
    harness.send(Msg::Delete);
    assert!(!saved(&path).contains("Hello"));
    assert_eq!(harness.state().selected(), None);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn the_preview_runs_on_the_data_of_the_file() {
    let (mut harness, path) = open("data");
    harness.send(Msg::Data("name".into(), "Grace".into()));
    harness.by_label("Hello, Grace");
    let go = harness.by_label("Go");
    harness.click(go);
    harness.by_label("go()");
    harness.send(Msg::ResetData);
    harness.by_label("Hello, Ada");
    std::fs::remove_file(path).unwrap();
}

/// A file that cannot be read is named in the error, as the command line prints it.
#[test]
fn a_file_that_cannot_be_opened_is_named_in_the_error() {
    let path = std::env::temp_dir().join(format!(
        "glassmere-designer-{}-not-there.glass",
        std::process::id()
    ));
    let error = Designer::open(&path).err().unwrap();
    assert!(error.to_string().contains("not-there.glass"), "{error}");
}

/// A designer on `source`, with its first element of `kind` selected.
fn selected(name: &str, source: &str, kind: &str) -> (Harness<Designer>, PathBuf) {
    fn find(nodes: &[Node], kind: &str) -> Option<usize> {
        nodes.iter().find_map(|node| match node {
            Node::Element(element) if element.kind == kind => Some(element.id),
            Node::Element(element) => find(&element.children, kind),
            _ => None,
        })
    }
    let path = std::env::temp_dir().join(format!(
        "glassmere-designer-{}-{name}.glass",
        std::process::id()
    ));
    std::fs::write(&path, source).unwrap();
    let mut harness = Harness::app(Size::new(1280.0, 800.0), Designer::open(&path).unwrap());
    let id = find(Markup::parse(source).unwrap().nodes(), kind).unwrap();
    harness.send(Msg::Select(id));
    (harness, path)
}

/// The text field labelled `label`, beside the label of the same name.
fn field(harness: &Harness<Designer>, label: &str) -> NodeId {
    let context = harness.context();
    let mut pending = vec![context.root()];
    while let Some(id) = pending.pop() {
        let node = context.node(id).unwrap();
        if node.semantics.role == Role::TextInput && node.semantics.label == label {
            return id;
        }
        pending.extend(node.children.iter().copied());
    }
    panic!("no field {label}")
}

/// The file takes a value without the spaces around it, and the field must
/// still keep them, or `count > 0` cannot be typed.
#[test]
fn a_property_field_keeps_the_space_that_is_typed() {
    let (mut harness, path) = selected("space", "label \"x\" { enabled: 1 }\n", "label");
    let field = field(&harness, "enabled");
    harness.focus(field);
    harness.type_text(" > 0");
    assert_eq!(saved(&path), "label \"x\" { enabled: 1 > 0 }\n");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_value_that_would_not_be_read_back_is_not_written() {
    let source = "row {\n    button \"Go\" { on-click: go }\n}\n";
    let (mut harness, path) = selected("back", source, "button");
    for value in ["go } label { ", "go; enabled: false", "go // note"] {
        harness.send(Msg::Property("on-click".into(), value.into()));
        assert_eq!(saved(&path), source, "{value}");
    }
    harness.send(Msg::Class("big { } label".into()));
    assert_eq!(saved(&path), source);
    harness.send(Msg::NewName("enabled: false; gap".into()));
    harness.send(Msg::NewValue("1".into()));
    harness.send(Msg::AddProperty);
    assert_eq!(saved(&path), source);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_property_written_twice_is_edited_where_it_counts() {
    let source = "label \"x\" { padding: 1; padding: 2 }\n";
    let (mut harness, path) = selected("twice", source, "label");
    harness.send(Msg::Property("padding".into(), "3".into()));
    assert_eq!(saved(&path), "label \"x\" { padding: 1; padding: 3 }\n");
    harness.send(Msg::RemoveProperty("padding".into()));
    assert_eq!(saved(&path), "label \"x\" { }\n");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn an_edit_keeps_line_breaks_tabs_and_comments() {
    let source = "column {\r\n\tlabel \"a\"   // about a\r\n}\r\n";
    let (mut harness, path) = selected("crlf", source, "label");
    harness.send(Msg::Palette(0));
    harness.send(Msg::Add(false));
    assert_eq!(
        saved(&path),
        "column {\r\n\tlabel \"a\"   // about a\r\n\tlabel \"Text\"\r\n}\r\n"
    );
    std::fs::write(&path, source).unwrap();

    let (mut harness, path) = selected("crlf-inside", source, "column");
    harness.send(Msg::Palette(0));
    harness.send(Msg::Add(true));
    harness.send(Msg::Property("gap".into(), "2".into()));
    assert!(harness.state().source().contains("gap"));
    harness.send(Msg::NewName("gap".into()));
    harness.send(Msg::NewValue("2".into()));
    harness.send(Msg::AddProperty);
    assert_eq!(
        saved(&path),
        "column {\r\n\tgap: 2\r\n\tlabel \"a\"   // about a\r\n\tlabel \"Text\"\r\n}\r\n"
    );
    std::fs::remove_file(path).unwrap();
}

#[test]
fn removing_the_first_element_leaves_no_blank_line_after_a_byte_order_mark() {
    let (mut harness, path) = selected("bom", "\u{feff}label \"a\"\nlabel \"b\"\n", "label");
    harness.send(Msg::Delete);
    assert_eq!(saved(&path), "\u{feff}label \"b\"\n");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn the_selection_follows_a_move_past_a_component() {
    let source = "label \"a\"\ncomponent C() { spacer }\nlabel \"b\"\n";
    let (mut harness, path) = selected("component", source, "label");
    harness.send(Msg::Move(false));
    harness.by_label("label, line 3");
    harness.send(Msg::Move(true));
    harness.by_label("label, line 1");
    assert_eq!(saved(&path), source);
    std::fs::remove_file(path).unwrap();
}

/// The watcher takes a moment, and an edit made meanwhile must not undo what
/// another program saved.
#[test]
fn an_edit_does_not_overwrite_a_change_that_was_not_delivered_yet() {
    let (mut harness, path) = selected("race", "label \"a\"\n", "label");
    for theirs in [&b"label \"theirs\"\n"[..], b"\xff\xfel\0"] {
        std::fs::write(&path, theirs).unwrap();
        harness.send(Msg::Text("mine".into()));
        assert_eq!(std::fs::read(&path).unwrap(), theirs);
    }
    std::fs::remove_file(path).unwrap();
}
