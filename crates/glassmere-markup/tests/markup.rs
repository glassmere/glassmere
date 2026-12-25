use glassmere_core::{App, Context, Effects, Role, Ui};
use glassmere_markup::{Markup, MarkupEvent, Node, Value, Values};
use glassmere_scene::{Image, MonospaceMeasurer, Point, Size};
use glassmere_testing::Harness;

const COUNTER: &str = r##"
// A counter, with the values it is previewed with.
data { count: 2, name: "Ada", agreed: false, items: [{ title: "One" }, { title: "Two" }] }

component Row(title, position) {
    label "{position}. {title}"
}

column { padding: 12; gap: 8
    label.title "Hello, {name}"
    label "Clicked {count} times"
    row { gap: 8
        button "Decrease" { on-click: decrease; enabled: count > 0 }
        button "Increase" { on-click: add(5, name); background: #16695f }
    }
    input "Name" { bind: name }
    checkbox "Agree" { bind: agreed }
    if agreed { label "Thank you." } else if count > 100 { label "Much." } else { label "Please agree." }
    for item, index in items {
        Row { title: item.title; position: index + 1 }
    }
}
"##;

struct Counter {
    view: Markup,
    values: Values,
    events: Vec<MarkupEvent>,
}

impl Counter {
    fn new(source: &str) -> Self {
        let view = Markup::parse(source).unwrap();
        Self {
            values: view.defaults().clone(),
            view,
            events: Vec::new(),
        }
    }
}

impl App for Counter {
    type Message = MarkupEvent;

    fn update(&mut self, event: MarkupEvent, _effects: &mut Effects<'_, MarkupEvent>) {
        if self.values.apply(&event) {
            return;
        }
        let count = self
            .values
            .get("count")
            .and_then(Value::number)
            .unwrap_or(0.0);
        match event.name.as_str() {
            "decrease" => self.values.set("count", count - 1.0),
            "add" => self
                .values
                .set("count", count + event.args[0].number().unwrap()),
            _ => &mut self.values,
        };
        self.events.push(event);
    }

    fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
        self.view.show(ui, &self.values, |event| event);
    }
}

fn harness(source: &str) -> Harness<Counter> {
    Harness::app(Size::new(480.0, 640.0), Counter::new(source))
}

#[test]
fn a_view_shows_its_values_and_sends_its_events() {
    let mut harness = harness(COUNTER);
    harness.by_label("Hello, Ada");
    harness.by_label("Clicked 2 times");
    harness.by_label("1. One");
    harness.by_label("2. Two");
    harness.by_label("Please agree.");

    let increase = harness.by_label("Increase");
    harness.click(increase);
    harness.by_label("Clicked 7 times");
    let event = harness.state().events.last().unwrap().clone();
    assert_eq!(event.name, "add");
    assert_eq!(event.args, [Value::Number(5.0), Value::Text("Ada".into())]);

    let decrease = harness.by_label("Decrease");
    for _ in 0..7 {
        harness.click(decrease);
    }
    harness.by_label("Clicked 0 times");
    // Disabled at zero: another click changes nothing.
    harness.click(decrease);
    harness.by_label("Clicked 0 times");
}

#[test]
fn bound_widgets_write_back_through_apply() {
    let mut harness = harness(COUNTER);
    let agree = harness.by_label("Agree");
    harness.click(agree);
    harness.by_label("Thank you.");
    assert_eq!(
        harness.state().values.get("agreed"),
        Some(&Value::Bool(true))
    );

    let name = harness.by_label("Name");
    harness.focus(name);
    harness.type_text("!");
    assert_eq!(
        harness.state().values.get("name"),
        Some(&Value::Text("Ada!".into()))
    );
    harness.by_label("Hello, Ada!");
    // Bound changes are stored, not handed to the application to handle.
    assert!(harness.state().events.is_empty());
}

#[test]
fn widgets_keep_their_identity_when_a_condition_changes_their_siblings() {
    let mut harness = harness(COUNTER);
    let before = harness.by_label("Increase");
    let agree = harness.by_label("Agree");
    harness.click(agree);
    assert_eq!(harness.by_label("Increase"), before);
    assert_eq!(harness.by_label("Agree"), agree);
}

#[test]
fn a_point_on_screen_leads_back_to_its_element() {
    let harness = harness(COUNTER);
    let increase = harness.by_label("Increase");
    let bounds = harness.context().node(increase).unwrap().bounds;
    let picked = Markup::pick(
        harness.context(),
        Point {
            x: bounds.x + bounds.width / 2.0,
            y: bounds.y + bounds.height / 2.0,
        },
    )
    .unwrap();
    let element = harness.state().view.element(picked).unwrap();
    assert_eq!(element.kind, "button");
    assert_eq!(element.text.as_ref().unwrap().raw, "Increase");
    assert_eq!(&COUNTER[element.span.clone()][..17], "button \"Increase\"");
    let background = element
        .properties
        .iter()
        .find(|property| property.name == "background")
        .unwrap();
    assert_eq!(&COUNTER[background.value_span.clone()], "#16695f");
}

#[test]
fn a_file_says_which_values_it_reads() {
    let view = Markup::parse(COUNTER).unwrap();
    let names: Vec<_> = view.references().into_iter().collect();
    assert_eq!(names, ["agreed", "count", "items", "name"]);
    assert_eq!(
        view.defaults().get("items.1.title"),
        Some(&Value::Text("Two".into()))
    );
    assert!(matches!(view.nodes(), [Node::Element(root)] if root.kind == "column"));
}

#[test]
fn expressions() {
    let source = r#"
        data { a: 3, b: 4, word: "hi", list: [1, 2, 3] }
        column {
            label "{a + b * 2} {(a + b) * 2} {a - b} {b / 2} {b % 3}"
            label "{a < b && !(a == b) ? "less" : "more"} {word + a} {len(list)} {len(word)}"
            label "{{braces}} and \"quotes\" {list.1} {missing}{none}."
            label "{a >= 3 || missing} {-a} {word == "hi"} {list}"
        }
    "#;
    let harness = harness(source);
    harness.by_label("11 14 -1 2 1");
    harness.by_label("less hi3 3 2");
    harness.by_label("{braces} and \"quotes\" 2 .");
    harness.by_label("true -3 true [1, 2, 3]");
}

/// A position counts characters in its line, not bytes, and lines from the top.
#[test]
fn error_positions_count_characters_and_lines() {
    let error = Markup::parse(
        "column {

  label \"日本語\" { padding: wide }
}",
    )
    .unwrap_err();
    assert_eq!((error.line, error.column), (3, 26));
}

#[test]
fn errors_name_the_line_and_what_is_wrong() {
    let error = |source: &str| Markup::parse(source).unwrap_err();
    let unknown = error("column {\n    buton \"Go\"\n}");
    assert_eq!((unknown.line, unknown.column), (2, 5));
    assert!(
        unknown.message.starts_with("unknown element `buton`"),
        "{unknown}"
    );

    let style = error("column {\n  padding: wide\n}");
    assert_eq!((style.line, style.column), (2, 12));

    assert!(
        error("label \"x\" { on-click: go }")
            .message
            .contains("sends no events")
    );
    assert!(
        error("button \"x\" { on-press: go }")
            .message
            .contains("it has on-click")
    );
    assert!(
        error("column {\n label \"x\"")
            .message
            .contains("never closed")
    );
    assert!(error("label \"x").message.contains("no closing quote"));
    assert!(error("label \"{a\"").message.contains("no closing"));
    assert!(
        error("label { bind: a }")
            .message
            .contains("no value to bind")
    );
    assert!(
        error("Card \"x\"")
            .message
            .contains("unknown component `Card`")
    );
    assert!(
        error("component Card(a) { label \"{a}\" }\nCard { b: 1 }")
            .message
            .contains("no parameter `b`")
    );
    assert!(error("tab \"x\"").message.contains("inside `tabs`"));
    assert!(
        error("label \"x\" { label \"y\" }")
            .message
            .contains("holds no elements")
    );
    assert!(
        error("if a { padding: 2 }")
            .message
            .contains("is a property")
    );
    assert!(
        error("label \"{a +}\"")
            .message
            .contains("expected a value")
    );
    assert_eq!(error("column {\n\n  row { gap: 1 } }\n}").line, 4);
}

#[test]
fn the_other_widgets_declare() {
    let source = r#"
        data { volume: 30, choice: 1, page: 0, open: true, level: 0.5, size: 2, colours: ["Red", "Green"] }
        scroll { height: 100%
            tabs { bind: page
                tab "First" {
                    slider "Volume" { bind: volume; max: 50 }
                    number "Size" { bind: size; min: 0; max: 10; suffix: " px" }
                    radio "Left" { bind: choice; option: 0 }
                    radio "Right" { bind: choice; option: 1 }
                    switch "Dark" { checked: open; on-toggle: dark }
                    combo "Colour" { items: colours; bind: choice }
                    progress "Loading" { value: level }
                    spinner "Working"
                    link "More" { on-click: more; tooltip: "Opens more" }
                    collapsible "Details" { bind: open
                        grid { columns: 1fr 1fr
                            box { background: #223344; width: {volume}% }
                            spacer
                        }
                    }
                }
                tab "Second" { label "Second page" }
            }
        }
    "#;
    let mut harness = harness(source);
    let context = harness.context();
    let node = |label: &str| context.node(harness.by_label(label)).unwrap();
    let volume = node("Volume");
    assert_eq!(volume.semantics.role, Role::Slider);
    assert_eq!(
        volume.numeric.map(|n| (n.value, n.min, n.max)),
        Some((30.0, 0.0, 50.0))
    );
    let size = node("Size");
    assert_eq!(size.semantics.role, Role::SpinButton);
    assert_eq!(size.value.as_deref(), Some("2 px"));
    assert_eq!(node("Right").selected, Some(true));
    assert_eq!(node("Dark").checked, Some(true));
    let colour = node("Colour");
    assert_eq!(colour.semantics.role, Role::ComboBox);
    assert_eq!(colour.value.as_deref(), Some("Green"));
    let loading = node("Loading");
    assert_eq!(loading.semantics.role, Role::ProgressBar);
    assert_eq!(loading.value.as_deref(), Some("50%"));
    let working = node("Working");
    assert_eq!(working.semantics.role, Role::ProgressBar);
    assert!(working.semantics.busy);
    let more = node("More");
    assert_eq!(more.semantics.role, Role::Link);
    assert_eq!(more.description.as_deref(), Some("Opens more"));
    // The collapsible is open, and holds the grid with its box and its spacer.
    let details = node("Details");
    assert_eq!(details.expanded, Some(true));
    let column = context.node(details.parent.unwrap()).unwrap();
    let content = context.node(column.children[1]).unwrap();
    let grid = context.node(content.children[0]).unwrap();
    assert_eq!(grid.children.len(), 2);
    let left = harness.by_label("Left");
    harness.click(left);
    assert_eq!(
        harness.state().values.get("choice"),
        Some(&Value::Number(0.0))
    );
    let dark = harness.by_label("Dark");
    harness.click(dark);
    assert_eq!(harness.state().events.last().unwrap().name, "dark");
    assert_eq!(
        harness.state().events.last().unwrap().value,
        Value::Bool(false)
    );
    let second = harness.by_label("Second");
    harness.click(second);
    harness.by_label("Second page");
    assert_eq!(
        harness.state().values.get("page"),
        Some(&Value::Number(1.0))
    );
}

#[test]
fn a_file_may_start_with_a_byte_order_mark() {
    let view = Markup::parse(&format!("\u{feff}{COUNTER}")).unwrap();
    assert!(matches!(view.nodes(), [Node::Element(root)] if root.kind == "column"));
}

#[test]
fn a_number_whose_maximum_is_below_its_minimum_declares() {
    // A range as it stands halfway through typing `max: 50`.
    let harness = harness(
        r#"
        data { size: 7 }
        column { number "Size" { bind: size; min: 10; max: 5 } }
    "#,
    );
    harness.by_label("Size");
}

#[test]
fn a_bound_widget_in_a_loop_or_a_component_writes_where_it_reads() {
    let mut harness = harness(
        "data { todos: [{ title: \"A\", done: false }, { title: \"B\", done: false }], user: { name: \"Ada\" } }\n\
         component Field(value) { input \"Name\" { bind: value } }\n\
         column {\n\
             for todo in todos { checkbox \"{todo.title}\" { bind: todo.done; key: todo.title } }\n\
             Field { value: user.name }\n\
         }",
    );
    let second = harness.by_label("B");
    harness.click(second);
    assert_eq!(
        harness.state().values.get("todos.1.done"),
        Some(&Value::Bool(true))
    );
    assert_eq!(harness.state().values.get("todo"), None);
    let name = harness.by_label("Name");
    harness.focus(name);
    harness.type_text("!");
    assert_eq!(
        harness.state().values.get("user.name"),
        Some(&Value::Text("Ada!".into()))
    );
    assert_eq!(harness.state().values.get("value"), None);
}

#[test]
fn the_column_of_an_error_does_not_count_a_byte_order_mark() {
    let error = Markup::parse("\u{feff}buton").unwrap_err();
    assert_eq!((error.line, error.column), (1, 1));
}

#[test]
fn a_data_block_may_open_on_the_next_line() {
    let markup = Markup::parse("data\n{ a: 1 }\nlabel \"{a}\"").unwrap();
    assert_eq!(markup.defaults().get("a"), Some(&Value::Number(1.0)));
}

#[test]
fn a_property_written_twice_takes_the_last() {
    let mut harness = harness(
        "column { button \"Go\" { enabled: false; enabled: true; on-click: go }\n\
         checkbox \"C\" { bind: a; bind: b }\n\
         label \"{b}\" }",
    );
    let go = harness.by_label("Go");
    harness.click(go);
    assert_eq!(harness.state().events.len(), 1);
    let check = harness.by_label("C");
    harness.click(check);
    harness.click(check);
    assert_eq!(harness.state().values.get("b"), Some(&Value::Bool(false)));
    assert_eq!(harness.state().values.get("a"), None);
}

#[test]
fn a_radio_group_with_a_negative_selection_has_none_chosen() {
    let harness = harness("data { a: -1 }\nradio \"First\" { bind: a; option: 0 }");
    let first = harness.by_label("First");
    let node = harness.context().node(first).unwrap();
    assert_ne!(node.selected, Some(true));
    assert_ne!(node.checked, Some(true));
}

#[test]
fn a_spacer_keeps_the_grow_it_is_given() {
    let harness = harness("row { width: 200; spacer { grow: 0; width: 20; height: 10 } }");
    let root = harness.context().node(harness.context().root()).unwrap();
    let row = harness.context().node(root.children[0]).unwrap();
    let spacer = harness.context().node(row.children[0]).unwrap();
    assert_eq!(spacer.bounds.width, 20.0);
}

#[test]
fn an_image_fit_may_be_written_without_quotes() {
    fn drawn(image: &Image, data: &str, written: &str) -> String {
        let source =
            format!("{data}\nimage {{ src: \"x\"; width: 60; height: 30; fit: {written} }}");
        let view = Markup::parse(&source).unwrap();
        let mut context = Context::new();
        context.set_image_file(std::path::Path::new("x"), Ok(image.clone()));
        let mut frame = || {
            context.run(Size::new(200.0, 200.0), &mut MonospaceMeasurer, |ui| {
                view.show(ui, view.defaults(), |_| ());
            });
        };
        frame();
        frame();
        format!("{:?}", context.scene().primitives)
    }
    let image = Image::from_rgba8(2, 3, vec![255; 24]).unwrap();
    let drawn = |data: &str, written: &str| drawn(&image, data, written);
    for word in ["contain", "cover", "fill", "none"] {
        let quoted = drawn("", &format!("\"{word}\""));
        assert_eq!(drawn("", word), quoted, "{word}");
    }
    assert_ne!(drawn("", "cover"), drawn("", "contain"));
    // A value of that name is read, as before.
    assert_eq!(
        drawn("data { cover: \"fill\" }", "cover"),
        drawn("", "\"fill\"")
    );
}

/// A file that loaded keeps loading: what has no effect is reported, not
/// refused.
#[test]
fn what_is_ignored_is_reported_when_the_view_is_shown() {
    for (source, warning) in [
        (
            "component C() { spacer }\nC { label \"x\" }",
            "holds no elements",
        ),
        ("component C() { spacer }\nC.big", "takes no class"),
        ("component C(a) { spacer }\nC \"x\" { a: 1 }", "given twice"),
        ("tabs { tab \"A\" { key: 1 } }", "`tab` takes no `key`"),
        (
            "tabs { tab \"A\" { enabled: false } }",
            "`tab` takes no `enabled`",
        ),
        (
            "tabs { tab \"A\" { tooltip: \"x\" } }",
            "`tab` takes no `tooltip`",
        ),
    ] {
        let harness = harness(source);
        let warnings = harness.context().style_warnings();
        assert!(
            warnings.len() == 1 && warnings[0].contains(warning),
            "{source:?}: {warnings:?}"
        );
        assert!(warnings[0].starts_with("markup line 2: ") || !source.contains('\n'));
    }
}

#[test]
fn a_backslash_before_a_line_break_joins_the_lines_of_a_crlf_file_too() {
    for source in ["label \"a\\\nb\"", "label \"a\\\r\nb\""] {
        harness(source).by_label("a\nb");
    }
}

#[test]
fn style_properties_apply_in_the_order_written() {
    let harness = harness(
        "data { p: 20 }\ncolumn { align-items: start\n\
         box { padding: {p}; padding-left: 3; box { width: 10; height: 10 } } }",
    );
    let context = harness.context();
    let node = |id| context.node(id).unwrap();
    let outer = node(node(context.root()).children[0]);
    let padded = node(outer.children[0]);
    let inner = node(padded.children[0]);
    assert_eq!(inner.bounds.x - padded.bounds.x, 3.0);
    assert_eq!(inner.bounds.y - padded.bounds.y, 20.0);
}
