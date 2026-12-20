//! A form whose fields are bound to the state: no message variant per
//! field and no arm in `update` for it. Only what has consequences beyond
//! the field, here Submit, is a message with a name.
use glassmere::UiWidgets;
use glassmere::app::{Action, bind, change};
use glassmere::{
    App, AppOptions, Button, Effects, Label, Length, NumberOptions, Style, TextInput, TextWrap, Ui,
    run,
};

#[derive(Clone)]
enum Msg {
    /// A change to the form, from a bound field or an unnamed button.
    Set(Action<Form>),
    Submit,
}

impl From<Action<Form>> for Msg {
    fn from(change: Action<Form>) -> Self {
        Self::Set(change)
    }
}

#[derive(Default)]
struct Form {
    name: String,
    email: String,
    seats: f64,
    newsletter: bool,
    submitted: Option<String>,
}

/// The default text field, which a window narrower than its 280 px may shrink.
fn field() -> Style {
    Style {
        width: Length::Px(280.0),
        height: Length::Px(44.0),
        padding: 10.0,
        max_width: Length::Percent(1.0),
        ..Style::button()
    }
}

impl App for Form {
    type Message = Msg;

    fn update(&mut self, message: Msg, _effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Set(change) => change(self),
            Msg::Submit => {
                self.submitted = Some(format!(
                    "{} <{}>, {} seat(s){}",
                    self.name,
                    self.email,
                    self.seats,
                    if self.newsletter { ", newsletter" } else { "" }
                ));
            }
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let page = Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Percent(1.0))
            .padding(24.0)
            .gap(12.0);
        // A scroll view, so that a window smaller than the form can reach all of it.
        ui.scroll(page, |ui| {
            ui.label("Name");
            ui.text_input(
                TextInput::new("Name").style(field()),
                &self.name,
                bind(|form: &mut Self, name| form.name = name),
            );
            ui.label("Email");
            ui.text_input(
                TextInput::new("Email").style(field()),
                &self.email,
                bind(|form: &mut Self, email| form.email = email),
            );
            ui.label("Seats");
            ui.number_input(
                "Seats",
                self.seats,
                NumberOptions::default().range(1.0, 8.0),
                bind(|form: &mut Self, seats| form.seats = seats),
            );
            ui.checkbox(
                "Send me the newsletter",
                self.newsletter,
                bind(|form: &mut Self, on| form.newsletter = on),
            );
            ui.row(Style::default().gap(8.0), |ui| {
                ui.button(Button::new("Submit").on_click(Msg::Submit));
                ui.button(Button::new("Clear").on_click(change(|form: &mut Self| {
                    *form = Form {
                        seats: 1.0,
                        ..Form::default()
                    };
                })));
            });
            if let Some(submitted) = &self.submitted {
                ui.label(
                    Label::new(format!("Submitted: {submitted}")).style(
                        Style::default()
                            .width(Length::Percent(1.0))
                            .wrap(TextWrap::Word),
                    ),
                );
            }
        });
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    run(
        AppOptions {
            title: "Glassmere / Bindings".into(),
            frame_limit: smoke.then_some(2),
            ..AppOptions::default()
        },
        Form {
            seats: 1.0,
            ..Form::default()
        },
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "support/small_window.rs"]
mod small_window;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::small_window::{SMALL, assert_page_reachable, page_scroll};
    use glassmere::Size;
    use glassmere_testing::Harness;

    /// A form that has been submitted, which is the longest the page gets.
    fn submitted(size: Size) -> Harness<Form> {
        Harness::app(
            size,
            Form {
                name: "Ada Lovelace".into(),
                email: "ada@analytical.example".into(),
                seats: 2.0,
                newsletter: true,
                submitted: Some(
                    "Ada Lovelace <ada@analytical.example>, 2 seat(s), newsletter".into(),
                ),
            },
        )
    }

    #[test]
    fn the_default_window_shows_the_whole_page() {
        assert_eq!(
            page_scroll(&submitted(AppOptions::default().size)).maximum,
            0.0
        );
    }

    #[test]
    fn a_small_window_scrolls_to_the_buttons_and_the_result() {
        assert_page_reachable(&mut submitted(SMALL), SMALL);
    }
}
