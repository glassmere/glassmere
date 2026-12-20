//! Pins what docs/markup.md says: its example parses, errors read as quoted, and the
//! language features the page lists behave as described.
use glassmere_core::{App, DiagnosticKind, Effects, Style, Ui};
use glassmere_markup::{Element, Markup, MarkupEvent, Node, Values};
use glassmere_scene::Size;
use glassmere_testing::Harness;

const COUNTER: &str = r##"// counter.glass
data { count: 3, name: "Ada" }            // values to preview with

column { padding: 24; gap: 12
    label.title "Hello, {name}"
    label "Clicks: {count}"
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
    assert_eq!(
        markup
            .defaults()
            .get("count")
            .and_then(glassmere_markup::Value::number),
        Some(3.0)
    );
    assert_eq!(
        markup
            .defaults()
            .get("name")
            .map(std::string::ToString::to_string),
        Some("Ada".into())
    );
}

#[test]
fn the_error_of_the_page_is_what_the_parser_says() {
    let error = Markup::parse("column {\n    buton \"x\"\n}").unwrap_err();
    assert_eq!(
        error.to_string(),
        "line 2, column 5: unknown element `buton`; there are column, row, box, grid, scroll, \
         spacer, label, button, link, checkbox, switch, radio, slider, input, number, progress, \
         spinner, combo, image, tabs, tab, collapsible"
    );
}

#[test]
fn properties_end_at_a_newline_or_a_semicolon_and_components_take_text_or_properties() {
    let markup = Markup::parse(
        "component Card(title, body) {\n    column { label \"{title}\"; label \"{body}\" }\n}\n\
         column {\n    Card { title: \"Hello\"; body: text }\n    Card \"Hi\"\n    box { padding: 12\n gap: 3; radius: 4 }\n    box { padding: {n} 8; hover.background: #22b0a0 }\n}",
    );
    let markup = markup.unwrap();
    let Node::Element(column) = &markup.nodes()[0] else {
        panic!("not an element");
    };
    let elements: Vec<&Element> = column
        .children
        .iter()
        .map(|node| {
            let Node::Element(element) = node else {
                panic!("not an element");
            };
            element
        })
        .collect();
    let written = |element: &Element| -> Vec<(String, String)> {
        element
            .properties
            .iter()
            .map(|property| (property.name.clone(), property.value.clone()))
            .collect()
    };
    let pair = |name: &str, value: &str| (name.to_owned(), value.to_owned());
    // A component is used with properties, or with the text of its first value.
    assert_eq!(
        elements
            .iter()
            .map(|element| element.kind.as_str())
            .collect::<Vec<_>>(),
        ["Card", "Card", "box", "box"]
    );
    assert_eq!(
        written(elements[0]),
        [pair("title", "\"Hello\""), pair("body", "text")]
    );
    assert_eq!(
        elements[1].text.as_ref().map(|text| text.raw.as_str()),
        Some("Hi")
    );
    assert!(elements[1].properties.is_empty());
    // A newline and a semicolon both end a property.
    assert_eq!(
        written(elements[2]),
        [pair("padding", "12"), pair("gap", "3"), pair("radius", "4")]
    );
    assert_eq!(
        written(elements[3]),
        [
            pair("padding", "{n} 8"),
            pair("hover.background", "#22b0a0")
        ]
    );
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
    assert!(
        harness.query_label("Another heading").is_some(),
        "the new file is shown"
    );
    assert_eq!(
        harness.context().focused(),
        Some(harness.by_label("Name")),
        "same widget, still focused"
    );
    harness.type_text("X");
    assert_eq!(
        harness
            .app_mut()
            .values
            .get("name")
            .map(std::string::ToString::to_string),
        Some("aXb".into())
    );
}

/// The same holds for how far a scroll view is scrolled.
#[test]
fn a_reloaded_view_keeps_how_far_a_scroll_view_is_scrolled() {
    let source = |heading: &str| {
        let rows: String = (0..30)
            .map(|n| format!("        label \"row {n}\"\n"))
            .collect();
        format!("column {{\n    label \"{heading}\"\n    scroll {{ height: 100\n{rows}    }}\n}}")
    };
    let mut harness = Harness::app(
        Size::new(400.0, 300.0),
        View {
            markup: Markup::parse(&source("One")).unwrap(),
            values: Values::new(),
        },
    );
    // The column is the view's first element, and the scroll view its second child.
    let context = harness.context();
    let column = context.node(context.root()).unwrap().children[0];
    let scroll = context.node(column).unwrap().children[1];
    let center = harness.context().node(scroll).unwrap().bounds;
    harness.event(glassmere_core::Event::pointer_moved(
        glassmere_scene::Point {
            x: center.x + 20.0,
            y: center.y + 20.0,
        },
    ));
    harness.event(glassmere_core::Event::scroll(0.0, 120.0));
    harness.run();
    let offset = |harness: &Harness<View>| {
        harness
            .context()
            .snapshots()
            .into_iter()
            .find_map(|node| node.scroll.map(|scroll| scroll.offset))
            .unwrap()
    };
    let before = offset(&harness);
    assert!(before > 0.0, "{before}");
    harness.app_mut().markup = Markup::parse(&source("Another heading")).unwrap();
    harness.send(MarkupEvent::default());
    assert!(harness.query_label("Another heading").is_some());
    assert_eq!(offset(&harness), before);
}

struct Two {
    first: Markup,
    second: Markup,
    values: Values,
    boxed: bool,
}

impl App for Two {
    type Message = MarkupEvent;
    fn update(&mut self, event: MarkupEvent, _: &mut Effects<'_, MarkupEvent>) {
        self.values.apply(&event);
    }
    fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
        if self.boxed {
            ui.column(Style::default(), |ui| {
                self.first.show(ui, &self.values, |event| event);
            });
        } else {
            self.first.show(ui, &self.values, |event| event);
        }
        ui.label("A widget declared in Rust");
        if self.boxed {
            ui.column(Style::default(), |ui| {
                self.second.show(ui, &self.values, |event| event);
            });
        } else {
            self.second.show(ui, &self.values, |event| event);
        }
    }
}

/// Two files show beside a widget declared in Rust, each in a container of its own or both
/// directly under one parent: the keys of a view begin with the place that declared it.
#[test]
fn two_files_and_a_rust_widget_share_a_window() {
    for boxed in [true, false] {
        let harness = Harness::app(
            Size::new(400.0, 300.0),
            Two {
                first: Markup::parse("label \"from the first file\"").unwrap(),
                second: Markup::parse("label \"from the second file\"").unwrap(),
                values: Values::new(),
                boxed,
            },
        );
        for label in [
            "from the first file",
            "A widget declared in Rust",
            "from the second file",
        ] {
            assert!(
                harness.query_label(label).is_some(),
                "{label}, boxed: {boxed}"
            );
        }
        // A key that two places declared is a misuse, which a release build
        // reports and goes on, dropping one of the two.
        let misuse = harness
            .context()
            .diagnostics()
            .iter()
            .find(|entry| entry.kind == DiagnosticKind::Misuse)
            .map(|entry| entry.message.clone());
        assert_eq!(misuse, None, "boxed: {boxed}");
    }
}

/// The outline lists `Markup::nodes`, which leaves out the bodies of components; a click in
/// the preview still reaches an element of a component body.
#[test]
fn an_element_in_a_component_is_reached_by_picking_and_not_listed_among_the_nodes() {
    let markup = Markup::parse(
        "component Note(text) {\n    label \"{text}\"\n}\ncolumn {\n    Note \"inside\"\n}",
    )
    .unwrap();
    let listed: Vec<String> = markup
        .nodes()
        .iter()
        .filter_map(|node| match node {
            glassmere_markup::Node::Element(element) => Some(element.kind.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(listed, ["column"], "only the top level");
    let harness = Harness::app(
        Size::new(400.0, 300.0),
        View {
            markup,
            values: Values::new(),
        },
    );
    let label = harness.by_label("inside");
    let at = harness.context().node(label).unwrap().bounds;
    let picked = Markup::pick(
        harness.context(),
        glassmere_scene::Point {
            x: at.x + 2.0,
            y: at.y + 2.0,
        },
    )
    .expect("an element is under the point");
    let markup = &harness.state().markup;
    assert_eq!(markup.element(picked).unwrap().kind, "label");
}
