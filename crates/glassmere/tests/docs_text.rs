//! Pins what `docs/text.md` says about the number field, the password field, the find bar's
//! matches, Fluent arguments and the framework's own texts.
#![cfg(all(feature = "fluent", feature = "regex"))]
use glassmere::fluent::FluentMessages;
use glassmere::{
    App, Button, Context, Effects, Event, Key, NumberOptions, Size, TextDocument, TextEdit,
    TextInput, Ui,
};
use glassmere_testing::Harness;

#[derive(Clone, Debug)]
enum Msg {
    Number(f64),
    Text(String),
    Other,
}

struct Fields {
    number: f64,
    sent: Vec<f64>,
    text: String,
}

impl App for Fields {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match message {
            Msg::Number(number) => {
                self.number = number;
                self.sent.push(number);
            }
            Msg::Text(text) => self.text = text,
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

fn fields() -> Harness<Fields> {
    Harness::app(
        Size::new(400.0, 400.0),
        Fields {
            number: 1.0,
            sent: Vec::new(),
            text: "secret".into(),
        },
    )
}

#[test]
fn a_number_is_sent_on_enter_on_leaving_on_a_stepper_and_on_the_arrow_and_page_keys() {
    let mut harness = fields();
    let field = harness.find(&["n", "$field"]);
    harness.focus(field);
    harness.press(Key::Home);
    harness.type_text("7");
    assert!(
        harness.state().sent.is_empty(),
        "typing alone sends nothing"
    );
    harness.press(Key::Enter);
    assert_eq!(harness.state().sent, [71.0], "Enter");

    harness.focus(field);
    harness.press(Key::End);
    harness.type_text("3");
    harness.focus(harness.find(&["other"]));
    assert_eq!(harness.state().number, 713.0, "leaving the field");

    harness.click(harness.find(&["n", "$more"]));
    assert_eq!(harness.state().number, 714.0, "a stepper click");
    harness.focus(field);
    harness.press(Key::ArrowUp);
    assert_eq!(harness.state().number, 715.0);
    harness.press(Key::ArrowDown);
    assert_eq!(harness.state().number, 714.0);
    harness.press(Key::PageUp);
    assert_eq!(harness.state().number, 724.0, "ten steps");
    harness.press(Key::PageDown);
    assert_eq!(harness.state().number, 714.0);
}

#[test]
fn escape_does_not_revert_a_draft_in_a_number_field() {
    let mut harness = fields();
    let field = harness.find(&["n", "$field"]);
    harness.focus(field);
    harness.press(Key::End);
    harness.type_text("5");
    harness.press(Key::Escape);
    assert!(harness.state().sent.is_empty());
    assert_eq!(
        harness.context().node(field).unwrap().value.as_deref(),
        Some("15"),
        "the draft is still in the field"
    );
    harness.press(Key::Enter);
    assert_eq!(harness.state().number, 15.0);
}

#[test]
fn a_password_does_not_copy_until_it_is_shown_and_then_reads_as_text() {
    let mut harness = fields();
    let field = harness.find(&["pw", "$field"]);
    let value = |harness: &Harness<Fields>| {
        harness
            .context()
            .node(harness.find(&["pw", "$field"]))
            .unwrap()
            .value
            .clone()
    };
    harness.focus(field);
    harness.event(Event::Text(TextEdit::SelectAll));
    assert_eq!(
        harness.context().selected_text(),
        None,
        "nothing to copy or cut"
    );
    assert_eq!(value(&harness).as_deref(), Some("••••••"));
    harness.click(harness.find(&["pw", "$reveal"]));
    harness.focus(field);
    harness.event(Event::Text(TextEdit::SelectAll));
    assert_eq!(harness.context().selected_text(), Some("secret"));
    assert_eq!(value(&harness).as_deref(), Some("secret"));
}

#[test]
fn a_match_may_cross_a_line_break_and_caret_and_dollar_match_at_the_edges_of_lines() {
    let document = TextDocument::from_text("a\nb\nax\nb\n");
    let crossing = std::iter::once(0..3).collect::<Vec<_>>();
    assert_eq!(document.find_all("a\nb", true, false), crossing);
    assert_eq!(document.find_all_regex("a\\nb", true).unwrap(), crossing);
    assert_eq!(document.find_all_regex("^b$", true).unwrap(), [2..3, 7..8]);
    assert_eq!(document.find_all_regex("^a", true).unwrap(), [0..1, 4..5]);
}

#[test]
fn fluent_numbers_pick_plural_forms_are_written_plainly_and_isolating_is_opt_in() {
    let mut messages = FluentMessages::new("cs", "en").unwrap();
    messages
        .add(
            "en",
            "files = { $count ->\n    [one] { $count } file\n   *[other] { $count } files\n}\nbig = { $n }\nname = Hello { $who }!",
        )
        .unwrap();
    let mut context = Context::new();
    context.set_messages(Some(Box::new(messages)));
    assert_eq!(context.tr("files", &[("count", 1.into())]), "1 file");
    assert_eq!(context.tr("files", &[("count", 3.into())]), "3 files");
    assert_eq!(context.tr("big", &[("n", 1234567.5.into())]), "1234567.5");
    assert_eq!(context.tr("name", &[("who", "Ada".into())]), "Hello Ada!");
    assert_eq!(context.tr("nope", &[]), "nope");
    assert_eq!(context.missing_messages(), ["nope"]);

    let mut isolating = FluentMessages::new("en", "en").unwrap().isolating(true);
    isolating.add("en", "name = Hello { $who }!").unwrap();
    context.set_messages(Some(Box::new(isolating)));
    assert_eq!(
        context.tr("name", &[("who", "Ada".into())]),
        "Hello \u{2068}Ada\u{2069}!"
    );

    context.set_messages(None);
    assert_eq!(
        context.tr("glassmere-close", &[]),
        "Close",
        "the built-in English"
    );
    assert_eq!(context.tr("files", &[]), "files", "the key itself");
}
