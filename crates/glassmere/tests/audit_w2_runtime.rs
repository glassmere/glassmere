//! Scratch: runtime behaviour claimed by docs/text.md.
use glassmere::fluent::FluentMessages;
use glassmere::*;
use glassmere_testing::Harness;

#[derive(Clone, Debug)]
enum Msg {
    Number(f64),
    Text(String),
    Other,
}

struct Fields {
    number: f64,
    numbers: Vec<f64>,
    text: String,
}

impl App for Fields {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match message {
            Msg::Number(n) => {
                self.number = n;
                self.numbers.push(n);
            }
            Msg::Text(t) => self.text = t,
            Msg::Other => {}
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.keyed("n", |ui| {
            ui.number_input("Amount", self.number, NumberOptions::default(), Msg::Number);
        });
        ui.keyed("other", |ui| {
            ui.button(Button::new("Other").on_click(Msg::Other));
        });
        ui.keyed("pw", |ui| {
            ui.text_input(
                TextInput::new("Pw").password_with_reveal(),
                &self.text,
                Msg::Text,
            );
        });
    }
}

#[test]
fn number_input_commits() {
    let mut h = Harness::app(
        Size::new(400.0, 400.0),
        Fields {
            number: 1.0,
            numbers: vec![],
            text: "secret".into(),
        },
    );
    let field = h.find(&["n", "$field"]);
    h.focus(field);
    h.press(Key::Home);
    // Enter
    h.type_text("7");
    println!("after typing 7: number={} log={:?}", h.state().number, h.state().numbers);
    h.press(Key::Enter);
    println!("after Enter: number={} log={:?}", h.state().number, h.state().numbers);
    // leaving the field
    h.focus(field);
    h.press(Key::End);
    h.type_text("3");
    println!("typed 3: log={:?}", h.state().numbers);
    let other = h.find(&["other"]);
    h.focus(other);
    println!("after leaving: number={} log={:?}", h.state().number, h.state().numbers);
    // stepper
    let more = h.find(&["n", "$more"]);
    h.click(more);
    println!("after stepper: number={} log={:?}", h.state().number, h.state().numbers);
    h.focus(field);
    h.press(Key::ArrowUp);
    println!("after Up: number={} log={:?}", h.state().number, h.state().numbers);
    h.press(Key::ArrowDown);
    println!("after Down: number={} log={:?}", h.state().number, h.state().numbers);
    h.press(Key::PageUp);
    println!("after PageUp: number={} log={:?}", h.state().number, h.state().numbers);
    h.event(Event::Scroll {
        delta_x: 0.0,
        delta_y: -10.0,
    });
    h.run();
    println!("after wheel up: number={} log={:?}", h.state().number, h.state().numbers);
    // Escape does not revert a draft
    h.press(Key::End);
    h.type_text("5");
    let before = h.state().numbers.len();
    h.press(Key::Escape);
    println!(
        "after typing 5 and Escape: log grew {} ; focused {:?}",
        h.state().numbers.len() - before,
        h.context().focused() == Some(field)
    );
    let node = h.context().node(field).unwrap();
    println!("field value after Escape: {:?}", node.value);
    h.press(Key::Enter);
    println!("after Enter: number={}", h.state().number);
}

#[test]
fn password_and_reveal() {
    let mut h = Harness::app(
        Size::new(400.0, 400.0),
        Fields {
            number: 1.0,
            numbers: vec![],
            text: "secret".into(),
        },
    );
    let field = h.find(&["pw", "$field"]);
    h.focus(field);
    h.event(Event::Text(TextEdit::SelectAll));
    println!("masked: selected {:?}", h.context().selected_text());
    for node in h.context().snapshots() {
        if node.semantics.label == "Pw" {
            println!("masked node {:?} {:?}", node.semantics.role, node.value);
        }
    }
    let reveal = h.find(&["pw", "$reveal"]);
    h.click(reveal);
    h.focus(field);
    h.event(Event::Text(TextEdit::SelectAll));
    println!("revealed: selected {:?}", h.context().selected_text());
    for node in h.context().snapshots() {
        println!(
            "node {:?} {:?} {:?}",
            node.semantics.role, node.semantics.label, node.value
        );
    }
}

#[test]
fn find_matches() {
    let doc = TextDocument::from_text("a\nb\nax\nb\n");
    println!("plain a\\nb: {:?}", doc.find_all("a\nb", true, false));
    println!("regex a\\nb: {:?}", doc.find_all_regex("a\\nb", true));
    println!("regex ^b$: {:?}", doc.find_all_regex("^b$", true));
    println!("regex ^a: {:?}", doc.find_all_regex("^a", true));
}

#[test]
fn fluent_numbers() {
    let mut messages = FluentMessages::new("cs", "en").unwrap();
    messages
        .add(
            "en",
            "files = { $count ->\n    [one] { $count } file\n   *[other] { $count } files\n}\nbig = { $n }\nname = Hello { $who }!",
        )
        .unwrap();
    let mut context = Context::new();
    context.set_messages(Some(Box::new(messages)));
    println!("1: {}", context.tr("files", &[("count", 1.into())]));
    println!("3: {}", context.tr("files", &[("count", 3.into())]));
    println!("big: {}", context.tr("big", &[("n", 1234567.5.into())]));
    println!("big int: {}", context.tr("big", &[("n", 1234567.into())]));
    println!("name: {:?}", context.tr("name", &[("who", "Ada".into())]));
    println!("missing: {:?}", context.tr("nope", &[]));
    println!("missing list: {:?}", context.missing_messages());
    let isolating = FluentMessages::new("en", "en").unwrap().isolating(true);
    let mut isolating = isolating;
    isolating.add("en", "name = Hello { $who }!").unwrap();
    let mut context = Context::new();
    context.set_messages(Some(Box::new(isolating)));
    println!("isolating: {:?}", context.tr("name", &[("who", "Ada".into())]));
    context.set_messages(None);
    println!("none: {:?} {:?}", context.tr("glassmere-close", &[]), context.tr("files", &[]));
}

#[test]
fn syntect_loads_at_new() {
    let start = std::time::Instant::now();
    let _first = glassmere::syntax::SyntectHighlighter::new("rs", true);
    let first = start.elapsed();
    let start = std::time::Instant::now();
    let _second = glassmere::syntax::SyntectHighlighter::new("rs", true);
    let second = start.elapsed();
    println!("first new: {first:?}, second new: {second:?}");
}
