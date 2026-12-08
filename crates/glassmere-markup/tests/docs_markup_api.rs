//! Pins what the documentation of `glassmere-markup` says about the parsed
//! tree, values, events, the selection ring and `LiveMarkup`.
use glassmere_core::{App, AppDriver, Context, Effects, MonospaceMeasurer, Ui};
use glassmere_markup::{LiveMarkup, Markup, MarkupEvent, Node, ShowOptions, Value, Values};
use glassmere_scene::{Primitive, Size};
use glassmere_testing::Harness;
use std::path::Path;

struct Shown {
    view: Markup,
    values: Values,
    options: ShowOptions,
    events: Vec<MarkupEvent>,
}

impl App for Shown {
    type Message = MarkupEvent;

    fn update(&mut self, event: MarkupEvent, _: &mut Effects<'_, MarkupEvent>) {
        if !self.values.apply(&event) {
            self.events.push(event);
        }
    }

    fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
        self.view
            .show_with(ui, &self.values, &self.options, |event| event);
    }
}

fn shown(source: &str, options: ShowOptions) -> Harness<Shown> {
    let view = Markup::parse(source).unwrap();
    Harness::app(
        Size::new(480.0, 640.0),
        Shown {
            values: view.defaults().clone(),
            view,
            options,
            events: Vec::new(),
        },
    )
}

fn error(source: &str) -> String {
    Markup::parse(source).unwrap_err().to_string()
}

fn properties(source: &str) -> Vec<(String, String)> {
    let view = Markup::parse(source).unwrap();
    let Node::Element(element) = &view.nodes()[0] else {
        panic!("not an element");
    };
    element
        .properties
        .iter()
        .map(|property| (property.name.clone(), property.value.clone()))
        .collect()
}

/// Elements, `if` blocks and `for` blocks share one counter in the order the
/// parser meets them, `else if` is a single `If` in `otherwise`, and the lines
/// and spans are those of the source.
#[test]
fn ids_lines_and_spans() {
    let source = "column {\n    if a { label \"x\" } else if b { label \"y\" }\n    for item, index in items { label \"z\" }\n    label \"w\"\n}\n";
    let view = Markup::parse(source).unwrap();
    let Node::Element(column) = &view.nodes()[0] else {
        panic!("not an element");
    };
    assert_eq!((column.id, column.line), (0, 1));
    assert_eq!(column.body, Some(8..source.len() - 2));
    let [Node::If(first), Node::For(each), Node::Element(last)] = &column.children[..] else {
        panic!("unexpected children");
    };
    assert_eq!((first.condition.as_str(), first.line), ("a", 2));
    assert_eq!(
        &source[first.span.clone()],
        "if a { label \"x\" } else if b { label \"y\" }"
    );
    let [Node::Element(x)] = &first.then[..] else {
        panic!("unexpected then");
    };
    let [Node::If(second)] = &first.otherwise[..] else {
        panic!("else if is one If");
    };
    assert!(second.otherwise.is_empty());
    let [Node::Element(y)] = &second.then[..] else {
        panic!("unexpected then");
    };
    assert_eq!(
        (each.item.as_str(), each.index.as_deref()),
        ("item", Some("index"))
    );
    assert_eq!((each.list.as_str(), each.line), ("items", 3));
    let [Node::Element(z)] = &each.body[..] else {
        panic!("unexpected body");
    };
    // 0 column, 1 if, 2 x, 3 else-if, 4 y, 5 for, 6 z, 7 w.
    assert_eq!([column.id, x.id, y.id, z.id, last.id], [0, 2, 4, 6, 7]);
    assert_eq!(view.element(6).unwrap().kind, "label");
    assert!(view.element(5).is_none());
    assert!(view.element(8).is_none());
}

/// Components are numbered in file order with everything else, are found by
/// `Markup::element`, and are not among `Markup::nodes`.
#[test]
fn components_are_numbered_and_found() {
    let view = Markup::parse("component Card(a) { label \"{a}\" }\nrow\n").unwrap();
    assert_eq!(view.nodes().len(), 1);
    assert_eq!(view.element(0).unwrap().kind, "label");
    assert_eq!(view.element(1).unwrap().kind, "row");
}

/// A property ends at the end of its line, at `;`, at a `//` comment or at
/// the closing `}`, and an open bracket carries it over lines. Each property
/// carries its line, from 1, and the span of its value.
#[test]
fn property_ends() {
    let pair = |name: &str, value: &str| (name.to_owned(), value.to_owned());
    assert_eq!(
        properties("column { padding: 12 }"),
        [pair("padding", "12")]
    );
    assert_eq!(
        properties("column { padding: 12; gap: 3 }"),
        [pair("padding", "12"), pair("gap", "3")]
    );
    assert_eq!(
        properties("column { padding: 12 // note\n gap: 3 }"),
        [pair("padding", "12"), pair("gap", "3")]
    );
    assert_eq!(
        properties("label \"x\" { tooltip: len(\n[1]) }"),
        [pair("tooltip", "len(\n[1])")]
    );
    assert!(error("column { padding: 12 gap: 3 }").contains("invalid number"));
    assert!(error("label \"x\" { tooltip: \"a\nb\" }").contains("no closing quote"));

    let source = "column {\n  gap: 1\n  padding: 2;\n}";
    let view = Markup::parse(source).unwrap();
    let Node::Element(column) = &view.nodes()[0] else {
        panic!("not an element");
    };
    let [gap, padding] = &column.properties[..] else {
        panic!("two properties");
    };
    assert_eq!((gap.line, padding.line), (2, 3));
    assert_eq!(&source[padding.span.clone()], "padding: 2");
    assert_eq!(&source[padding.value_span.clone()], "2");
}

/// Style properties are read in the stylesheet's syntax, and a property that
/// is neither known to the element nor a style property is an error.
#[test]
fn unknown_properties_are_style_properties() {
    assert!(Markup::parse("column { hover.background: #22b0a0 }").is_ok());
    assert!(error("column { bogus: 1 }").contains("unknown property `bogus`"));
}

/// The documented behaviour of `Value` and `Values`.
#[test]
fn values() {
    let mut values = Values::new();
    assert_eq!(values.get("a"), None);
    assert_eq!(values.iter().count(), 0);
    values.set("a", Value::List(vec!["x".into(), "y".into()]));
    values.set("a.1", "z");
    values.set("a.5", "never");
    values.set("r.b", 1);
    values.set("r.a", 2);
    assert_eq!(values.get("a.0"), Some(&Value::Text("x".into())));
    assert_eq!(values.get("a.1"), Some(&Value::Text("z".into())));
    assert_eq!(values.get("a.5"), None);
    assert_eq!(values.get("r.c.d"), None);
    // A record is in order of name, and a whole number reads without a fraction.
    assert_eq!(values.get("r").unwrap().to_string(), "{a: 2, b: 1}");
    assert_eq!(Value::Number(3.0).to_string(), "3");
    assert_eq!(Value::Number(3.5).to_string(), "3.5");
    assert_eq!(Value::None.to_string(), "");
    assert!(!Value::None.truthy());
    assert!(Value::Text("x".into()).list().is_empty());
    assert_eq!(Value::Bool(true).number(), Some(1.0));
    assert_eq!(Value::Bool(false).number(), Some(0.0));
    assert_eq!(Value::Text(" 4 ".into()).number(), Some(4.0));
    assert_eq!(Value::Text("four".into()).number(), None);
    assert_eq!(Value::None.number(), None);
    assert_eq!(Value::List(Vec::new()).number(), None);
}

/// An event carries no name and no value for a widget that has neither a
/// handler nor a value, and `bind` and the handler's name travel together.
#[test]
fn event_fields() {
    let source = r#"
        data { n: 1, on: false, text: "t" }
        column {
            button "Plain" { on-click: plain }
            button "Args" { on-click: pick(n, "x") }
            checkbox "Box" { bind: on; on-toggle: toggled }
            input "Field" { bind: text }
        }
    "#;
    let mut harness = shown(source, ShowOptions::default());
    let plain = harness.by_label("Plain");
    harness.click(plain);
    let event = harness.state().events.last().unwrap().clone();
    assert_eq!(
        event,
        MarkupEvent {
            name: "plain".into(),
            args: Vec::new(),
            value: Value::None,
            bind: None,
        }
    );
    let args = harness.by_label("Args");
    harness.click(args);
    assert_eq!(
        harness.state().events.last().unwrap().args,
        [Value::Number(1.0), Value::Text("x".into())]
    );
    // A widget with a handler and a `bind` is stored by `apply`, so the
    // application is not handed its event.
    let checkbox = harness.by_label("Box");
    harness.click(checkbox);
    assert_eq!(harness.state().values.get("on"), Some(&Value::Bool(true)));
    assert_eq!(harness.state().events.len(), 2);
}

/// `ShowOptions::selected` gives the element a ring, which is a shadow in its
/// style, and no other element gets one.
#[test]
fn selected_element_is_ringed() {
    let source = "column {\n    button \"One\"\n    button \"Two\"\n}\n";
    let harness = shown(source, ShowOptions::default().selected(Some(2)));
    let ringed = |label: &str| {
        let id = harness.by_label(label);
        harness
            .context()
            .details(id)
            .unwrap()
            .style
            .shadow
            .is_some()
    };
    assert!(!ringed("One"));
    assert!(ringed("Two"));
    let none = shown(source, ShowOptions::default().selected(None));
    let id = none.by_label("Two");
    assert!(none.context().details(id).unwrap().style.shadow.is_none());
}

struct Live {
    view: LiveMarkup,
}

impl App for Live {
    type Message = MarkupEvent;

    fn update(&mut self, _: MarkupEvent, _: &mut Effects<'_, MarkupEvent>) {}

    fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
        self.view.show(ui, &Values::new(), |event| event);
    }
}

/// A `LiveMarkup` reads nothing until the host delivers the file, keeps the
/// last version that parsed when a later one does not, and says what is wrong.
#[test]
fn live_markup() {
    let path = Path::new("audit-r8-live.glass");
    let mut app = Live {
        view: LiveMarkup::new(path),
    };
    assert_eq!(app.view.path(), path);
    assert!(app.view.markup().is_none() && app.view.error().is_none());
    let mut context = Context::new();
    let mut driver = AppDriver::<MarkupEvent>::new(|| true);
    let size = Size::new(400.0, 300.0);
    let mut frame = |app: &mut Live, context: &mut Context| {
        driver.invalidate();
        driver.frame(app, context, size, &mut MonospaceMeasurer);
    };
    frame(&mut app, &mut context);
    assert!(app.view.markup().is_none() && app.view.error().is_none());

    context.set_watched_file(path, Ok(b"label \"first\"".to_vec()));
    frame(&mut app, &mut context);
    assert!(app.view.markup().is_some() && app.view.error().is_none());

    context.set_watched_file(path, Ok(b"label \"second\" {".to_vec()));
    frame(&mut app, &mut context);
    let error = app.view.error().unwrap();
    assert!(app.view.markup().is_some());
    let labels: Vec<String> = context
        .snapshots()
        .into_iter()
        .map(|node| node.semantics.label)
        .collect();
    assert_eq!(labels[1], format!("audit-r8-live.glass: {error}"));
    assert_eq!(labels[2], "first");
}

/// A file saved as UTF-16 is not text to read: the last good version stays and
/// the line over it says why, until a UTF-8 save comes.
#[test]
fn live_markup_says_when_the_file_is_not_utf8() {
    let path = Path::new("audit-r8-live-utf16.glass");
    let mut app = Live {
        view: LiveMarkup::new(path),
    };
    let mut context = Context::new();
    let mut driver = AppDriver::<MarkupEvent>::new(|| true);
    let size = Size::new(400.0, 300.0);
    let mut frame = |app: &mut Live, context: &mut Context| {
        driver.invalidate();
        driver.frame(app, context, size, &mut MonospaceMeasurer);
    };
    context.set_watched_file(path, Ok(b"label \"first\"".to_vec()));
    frame(&mut app, &mut context);
    assert!(app.view.markup().is_some() && app.view.error().is_none());

    // The byte order mark of a UTF-16 file, then `l`.
    context.set_watched_file(path, Ok(vec![0xff, 0xfe, b'l', 0]));
    frame(&mut app, &mut context);
    let error = app.view.error().expect("the file is not UTF-8");
    assert!(error.message.contains("UTF-8"), "{error}");
    assert!(app.view.markup().is_some(), "the last good version stays");

    context.set_watched_file(path, Ok(b"label \"second\"".to_vec()));
    frame(&mut app, &mut context);
    assert!(app.view.error().is_none());
}

/// A path that cannot be read, or a file that cannot be read again, is shown as
/// the line over the view, in the theme's `danger` colour; the last good version
/// stays, and the next good read clears the line.
#[test]
fn live_markup_says_when_the_file_cannot_be_read() {
    let path = Path::new("audit-r8-live-locked.glass");
    let mut app = Live {
        view: LiveMarkup::new(path),
    };
    let mut context = Context::new();
    let mut driver = AppDriver::<MarkupEvent>::new(|| true);
    let size = Size::new(400.0, 300.0);
    let mut frame = |app: &mut Live, context: &mut Context| {
        driver.invalidate();
        driver.frame(app, context, size, &mut MonospaceMeasurer);
    };
    context.set_watched_file(path, Err("no such file".to_owned()));
    frame(&mut app, &mut context);
    let error = app.view.error().expect("the file cannot be read");
    assert!(error.message.contains("no such file"), "{error}");
    assert!(app.view.markup().is_none());
    let danger = context.theme().danger;
    assert!(
        context.scene().primitives.iter().any(
            |primitive| matches!(primitive, Primitive::Quad { color, .. } if *color == danger)
        ),
        "the line is drawn on `danger`"
    );

    context.set_watched_file(path, Ok(b"label \"first\"".to_vec()));
    frame(&mut app, &mut context);
    assert!(app.view.markup().is_some() && app.view.error().is_none());

    context.set_watched_file(path, Err("locked".to_owned()));
    frame(&mut app, &mut context);
    assert!(app.view.error().expect("locked").message.contains("locked"));
    assert!(app.view.markup().is_some(), "the last good version stays");

    context.set_watched_file(path, Ok(b"label \"second\"".to_vec()));
    frame(&mut app, &mut context);
    assert!(app.view.error().is_none());
}

/// `enabled` and `tooltip` reach the node of every kind of element that
/// takes them.
#[test]
fn enabled_and_tooltip_reach_every_kind() {
    let kinds = [
        "column",
        "row",
        "box",
        "grid",
        "scroll",
        "spacer",
        "label",
        "button",
        "link",
        "checkbox",
        "switch",
        "radio",
        "slider",
        "input",
        "number",
        "progress",
        "spinner",
        "combo",
        "image",
        "collapsible",
        "tabs",
    ];
    for kind in kinds {
        let text = if matches!(
            kind,
            "column" | "row" | "box" | "grid" | "scroll" | "spacer" | "tabs"
        ) {
            ""
        } else {
            " \"t\""
        };
        let source = format!("{kind}{text} {{ enabled: false; tooltip: \"tip\" }}");
        let harness = shown(&source, ShowOptions::default());
        let nodes: Vec<_> = harness
            .context()
            .snapshots()
            .into_iter()
            .filter(|node| node.description.as_deref() == Some("tip"))
            .collect();
        let disabled: Vec<bool> = nodes.iter().map(|node| node.semantics.disabled).collect();
        assert_eq!(disabled, [true], "{kind}");
    }
}
