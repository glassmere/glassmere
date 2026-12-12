//! Fields bound to the state: a widget writes the value it reports without
//! a message variant or an arm in `update` of its own.
use glassmere_core::app::{Action, bind, change};
use glassmere_core::{App, Button, Component, Effects, NumberOptions, Style, Ui};
use glassmere_scene::Size;
use glassmere_testing::Harness;
use glassmere_widgets::UiWidgets;

#[derive(Clone)]
enum Msg {
    /// Every bound field and every change that needs no name.
    Set(Action<Form>),
    /// What has consequences stays a message.
    Submit,
    Address(AddressMsg),
}

impl From<Action<Form>> for Msg {
    fn from(change: Action<Form>) -> Self {
        Self::Set(change)
    }
}

#[derive(Default)]
struct Form {
    name: String,
    subscribed: bool,
    seats: f64,
    resets: u32,
    submitted: Vec<String>,
    address: Address,
}

impl App for Form {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Set(change) => change(self),
            Msg::Submit => self.submitted.push(self.name.clone()),
            Msg::Address(message) => self.address.update(message, &mut effects.map(Msg::Address)),
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.text_input(
            "Name",
            &self.name,
            bind(|form: &mut Self, name| form.name = name),
        );
        ui.checkbox(
            "Subscribe",
            self.subscribed,
            bind(|form: &mut Self, on| form.subscribed = on),
        );
        ui.number_input(
            "Seats",
            self.seats,
            NumberOptions::default(),
            bind(|form: &mut Self, seats| form.seats = seats),
        );
        ui.button(Button::new("Reset").on_click(change(|form: &mut Self| {
            form.name.clear();
            form.resets += 1;
        })));
        ui.button(Button::new("Submit").on_click(Msg::Submit));
        ui.component(Style::default(), &self.address, Msg::Address);
    }
}

/// A component binds its own fields the same way, through its own message.
#[derive(Clone)]
struct AddressMsg(Action<Address>);

impl From<Action<Address>> for AddressMsg {
    fn from(change: Action<Address>) -> Self {
        Self(change)
    }
}

#[derive(Default)]
struct Address {
    city: String,
}

impl Component for Address {
    type Message = AddressMsg;

    fn update(&mut self, message: AddressMsg, _: &mut Effects<'_, AddressMsg>) {
        (message.0)(self);
    }

    fn view(&self, ui: &mut Ui<'_, AddressMsg>) {
        ui.text_input(
            "City",
            &self.city,
            bind(|address: &mut Self, city| address.city = city),
        );
    }
}

#[test]
fn bound_fields_write_the_state_without_messages_of_their_own() {
    let mut harness = Harness::app(Size::new(600.0, 600.0), Form::default());
    let name = harness.by_label("Name");
    harness.focus(name);
    harness.type_text("Ada");
    assert_eq!(harness.state().name, "Ada");

    harness.click(harness.by_label("Subscribe"));
    assert!(harness.state().subscribed);
    harness.click(harness.by_label("Subscribe"));
    assert!(!harness.state().subscribed);

    let seats = harness.by_label("Seats");
    harness.focus(seats);
    harness.press(glassmere_core::Key::ArrowUp);
    harness.press(glassmere_core::Key::ArrowUp);
    assert_eq!(harness.state().seats, 2.0);

    // A named message beside them reads what they wrote.
    harness.click(harness.by_label("Submit"));
    assert_eq!(harness.state().submitted, ["Ada"]);

    // A change that needs no name, on a button.
    harness.click(harness.by_label("Reset"));
    assert_eq!(
        (harness.state().name.as_str(), harness.state().resets),
        ("", 1)
    );
    harness.click(harness.by_label("Reset"));
    assert_eq!(harness.state().resets, 2);

    // A component's bound field changes the component, through the parent.
    let city = harness.by_label("City");
    harness.focus(city);
    harness.type_text("Brno");
    assert_eq!(harness.state().address.city, "Brno");
    assert_eq!(harness.state().name, "");
}

/// What `run_with` runs: the message is the change itself.
struct Closures(Form);

impl App for Closures {
    type Message = Action<Form>;

    fn update(&mut self, action: Action<Form>, _: &mut Effects<'_, Action<Form>>) {
        action(&mut self.0);
    }

    fn view(&self, ui: &mut Ui<'_, Action<Form>>) {
        ui.text_input(
            "Name",
            &self.0.name,
            bind(|form: &mut Form, name| form.name = name),
        );
        ui.button(Button::new("Reset").on_click(change(|form: &mut Form| form.name.clear())));
    }
}

#[test]
fn a_bound_field_works_where_the_message_is_the_change_itself() {
    let mut harness = Harness::app(Size::new(600.0, 600.0), Closures(Form::default()));
    let name = harness.by_label("Name");
    harness.focus(name);
    harness.type_text("Grace");
    assert_eq!(harness.state().0.name, "Grace");
    harness.click(harness.by_label("Reset"));
    assert_eq!(harness.state().0.name, "");
}

#[derive(Clone)]
enum RowMsg {
    Set(Action<Rows>),
}

impl From<Action<Rows>> for RowMsg {
    fn from(change: Action<Rows>) -> Self {
        Self::Set(change)
    }
}

struct Rows {
    names: Vec<String>,
}

impl App for Rows {
    type Message = RowMsg;

    fn update(&mut self, message: RowMsg, _: &mut Effects<'_, RowMsg>) {
        let RowMsg::Set(change) = message;
        change(self);
    }

    fn view(&self, ui: &mut Ui<'_, RowMsg>) {
        for (index, name) in self.names.iter().enumerate() {
            ui.keyed(index.to_string(), |ui| {
                ui.text_input(
                    format!("Row {index}"),
                    name,
                    bind(move |rows: &mut Self, name| rows.names[index] = name),
                );
            });
        }
    }
}

#[test]
fn a_setter_that_captures_an_index_writes_its_own_row() {
    let names = vec![String::new(); 3];
    let mut harness = Harness::app(Size::new(600.0, 600.0), Rows { names });
    for (label, text) in [("Row 2", "c"), ("Row 0", "a")] {
        let field = harness.by_label(label);
        harness.focus(field);
        harness.type_text(text);
    }
    assert_eq!(harness.state().names, ["a", "", "c"]);
}
