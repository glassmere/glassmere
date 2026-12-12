//! Pins that `key` names an element by its value, scoped to the parent, so that focus and typed
//! text follow an item of a loop when the loop reorders, and that an element without `key` is
//! still told apart by its position.
use glassmere_core::{App, Effects, Ui};
use glassmere_markup::{Markup, MarkupEvent, Values};
use glassmere_scene::Size;
use glassmere_testing::Harness;

struct List {
    view: Markup,
    values: Values,
    edits: Vec<MarkupEvent>,
}

impl List {
    fn new(source: &str) -> Self {
        let view = Markup::parse(source).unwrap();
        Self {
            values: view.defaults().clone(),
            view,
            edits: Vec::new(),
        }
    }
}

impl App for List {
    type Message = MarkupEvent;

    fn update(&mut self, event: MarkupEvent, _: &mut Effects<'_, MarkupEvent>) {
        if !self.values.apply(&event) {
            self.edits.push(event);
        }
    }

    fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
        self.view.show(ui, &self.values, |event| event);
    }
}

fn order(ids: [&str; 3]) -> Values {
    let items: Vec<String> = ids.iter().map(|id| format!("{{id: \"{id}\"}}")).collect();
    Markup::parse(&format!("data {{ items: [{}] }}", items.join(", ")))
        .unwrap()
        .defaults()
        .clone()
}

fn source(keyed: bool) -> String {
    let key = if keyed { "key: item.id; " } else { "" };
    format!(
        "data {{ items: [{{id: \"a\"}}, {{id: \"b\"}}, {{id: \"c\"}}] }}\n\
         column {{ for item in items {{ input \"N-{{item.id}}\" {{ {key}value: item.id; \
         on-change: edited(item.id) }} }} }}"
    )
}

fn reorder(harness: &mut Harness<List>) {
    harness.app_mut().values = order(["c", "b", "a"]);
    harness.send(MarkupEvent::default());
}

/// With `key: item.id`, the field of item "a" keeps the focus when the loop is reordered, and
/// what is typed afterwards goes to item "a".
#[test]
fn a_key_makes_focus_and_typing_follow_the_item_through_a_reorder() {
    let mut harness = Harness::app(Size::new(400.0, 300.0), List::new(&source(true)));
    let field = harness.by_label("N-a");
    harness.focus(field);
    harness.type_text("1");
    reorder(&mut harness);
    let moved = harness.by_label("N-a");
    assert_eq!(harness.context().focused(), Some(moved));
    harness.type_text("2");
    let last = harness.state().edits.last().expect("typing sent an event");
    assert_eq!(last.name, "edited");
    assert_eq!(last.args[0].to_string(), "a");
}

/// The key of an element is the same whatever the element's position is.
#[test]
fn a_keyed_field_is_the_same_node_after_a_reorder() {
    let mut harness = Harness::app(Size::new(400.0, 300.0), List::new(&source(true)));
    let path = |harness: &Harness<List>, label: &str| harness.path(harness.by_label(label));
    let before = path(&harness, "N-a");
    reorder(&mut harness);
    assert_eq!(path(&harness, "N-a"), before);
}

/// Without `key`, the position names the element: the focus stays on the first field of the
/// loop, which now belongs to another item.
#[test]
fn without_a_key_the_position_keeps_the_focus() {
    let mut harness = Harness::app(Size::new(400.0, 300.0), List::new(&source(false)));
    let field = harness.by_label("N-a");
    harness.focus(field);
    reorder(&mut harness);
    assert_eq!(
        harness.context().focused(),
        Some(harness.by_label("N-c")),
        "the first field is still focused"
    );
}

/// A key that contains `gm` and digits does not make a point lead to another element.
#[test]
fn a_key_that_looks_like_an_element_number_does_not_confuse_picking() {
    let harness = Harness::app(
        Size::new(400.0, 300.0),
        List::new(
            "data { id: \"gm7\" }\ncolumn { label \"One\" { key: id }\n label \"Two\" { key: \"x-gm9\" } }",
        ),
    );
    let picked = |label: &str| {
        let bounds = harness
            .context()
            .node(harness.by_label(label))
            .unwrap()
            .bounds;
        Markup::pick(
            harness.context(),
            glassmere_scene::Point {
                x: bounds.x + 1.0,
                y: bounds.y + 1.0,
            },
        )
    };
    // The elements: 0 column, 1 the first label, 2 the second.
    assert_eq!(picked("One"), Some(1));
    assert_eq!(picked("Two"), Some(2));
}

fn nested(key: &str, outer: [&str; 2]) -> (Harness<List>, Values) {
    let source = format!(
        "data {{ groups: [{{id: \"x\", rows: [{{id: \"1\"}}, {{id: \"2\"}}]}}, \
         {{id: \"y\", rows: [{{id: \"1\"}}, {{id: \"2\"}}]}}] }}\n\
         column {{ for group in groups {{ for row in group.rows {{ \
         input \"{{group.id}}{{row.id}}\" {{ key: {key} }} }} }} }}"
    );
    let harness = Harness::app(Size::new(400.0, 400.0), List::new(&source));
    let [first, second] = outer;
    let order = Markup::parse(&format!(
        "data {{ groups: [{{id: \"{first}\", rows: [{{id: \"1\"}}, {{id: \"2\"}}]}}, \
         {{id: \"{second}\", rows: [{{id: \"1\"}}, {{id: \"2\"}}]}}] }}"
    ))
    .unwrap()
    .defaults()
    .clone();
    (harness, order)
}

/// In nested loops, a key made of both items keeps the focus with the item when the outer loop
/// reorders.
#[test]
fn a_key_of_both_items_follows_an_item_of_a_nested_loop() {
    let (mut harness, order) = nested("\"{group.id}-{row.id}\"", ["y", "x"]);
    let field = harness.by_label("x2");
    harness.focus(field);
    harness.app_mut().values = order;
    harness.send(MarkupEvent::default());
    assert_eq!(harness.context().focused(), Some(harness.by_label("x2")));
}

/// A key of the inner item alone is the same in both groups: two elements of one parent have
/// the same key, which a debug build reports by panicking and a release build as a diagnostic.
#[test]
fn the_same_key_twice_in_one_parent_is_reported() {
    let reported = match std::panic::catch_unwind(|| nested("row.id", ["x", "y"]).0) {
        Err(payload) => payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| {
                payload
                    .downcast_ref::<&str>()
                    .map(|text| (*text).to_owned())
            })
            .unwrap_or_default(),
        Ok(harness) => harness
            .context()
            .diagnostics()
            .iter()
            .find(|entry| entry.kind == glassmere_core::DiagnosticKind::Misuse)
            .map(|entry| entry.message.clone())
            .expect("a release build reports it"),
    };
    assert!(reported.contains("duplicate widget key"), "{reported}");
}
