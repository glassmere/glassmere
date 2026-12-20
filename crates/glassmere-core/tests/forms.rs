//! Form fields: the label names the control, help and errors describe it,
//! an error outlines it and marks it invalid, and a required field says so.
mod support;

use glassmere_core::app::Action as Msg;
use glassmere_core::{Event, FormField, Role, Style, TextEdit, Ui};
use glassmere_scene::{Primitive, Size};
use glassmere_widgets::UiWidgets;
use support::{Driven, center, click, on, shows};

const ROOT: Size = Size::new(600.0, 400.0);

#[derive(Default)]
struct State {
    email: String,
    agreed: bool,
}

fn view(state: &State, ui: &mut Ui<'_, Msg<State>>) {
    let error = (!state.email.is_empty() && !state.email.contains('@'))
        .then(|| "Enter an email address".to_owned());
    ui.keyed("email", |ui| {
        ui.form_field(
            FormField::new("Email")
                .required(true)
                .help("Used to sign in")
                .error(error),
            |ui| {
                ui.keyed("input", |ui| {
                    ui.text_input("", &state.email, on(|s: &mut State, text| s.email = text))
                });
            },
        );
    });
    ui.keyed("terms", |ui| {
        ui.form_field(
            FormField::new("Terms")
                .required(true)
                .help("Needed to continue"),
            |ui| {
                ui.keyed("row", |ui| {
                    ui.row(Style::default(), |ui| {
                        ui.keyed("box", |ui| {
                            ui.checkbox(
                                "I agree",
                                state.agreed,
                                on(|s: &mut State, on| s.agreed = on),
                            )
                        });
                    });
                });
            },
        );
    });
}

fn node(app: &Driven<State>, path: &[&str]) -> glassmere_core::NodeSnapshot {
    let id = app.context.find(path).unwrap();
    app.context.node(id).unwrap()
}

/// Whether anything other than text is drawn in the theme's danger colour.
fn outlined(app: &Driven<State>) -> bool {
    let danger = format!("{:?}", app.context.theme().danger);
    app.context.scene().primitives.iter().any(|primitive| {
        !matches!(
            primitive,
            Primitive::Text { .. } | Primitive::StyledText { .. }
        ) && format!("{primitive:?}").contains(&danger)
    })
}

#[test]
fn the_label_names_the_control_and_the_help_describes_it() {
    let app = Driven::new(ROOT, State::default(), view);
    let input = node(&app, &["email", "input"]);
    assert_eq!(input.semantics.label, "Email");
    assert_eq!(input.description.as_deref(), Some("Used to sign in"));
    assert!(input.required);
    assert!(!input.invalid);
    assert!(shows(&app.context, "Email *"));
    assert!(shows(&app.context, "Used to sign in"));
    assert!(!outlined(&app));
}

#[test]
fn the_control_is_labelled_by_the_label_the_field_shows() {
    let app = Driven::new(ROOT, State::default(), view);
    let label = |path: &[&str]| node(&app, path).id;
    assert_eq!(
        node(&app, &["email", "input"]).labelled_by,
        Some(label(&["email", "$label"]))
    );
    // The check box is the control of its field, a level further in.
    assert_eq!(
        node(&app, &["terms", "row", "box"]).labelled_by,
        Some(label(&["terms", "$label"]))
    );
    // The label, the note and the field around them are labelled by nothing.
    for path in [&["email", "$label"][..], &["email", "$note"], &["email"]] {
        assert_eq!(node(&app, path).labelled_by, None, "{path:?}");
    }
}

#[test]
fn an_error_replaces_the_help_outlines_the_control_and_marks_it_invalid() {
    let mut app = Driven::new(ROOT, State::default(), view);
    let point = center(&app.context, &["email", "input"]);
    click(&mut app.context, point);
    app.frame();
    app.context
        .event(Event::Text(TextEdit::Insert("tomas".into())));
    app.frame();
    assert_eq!(app.state().email, "tomas");
    let input = node(&app, &["email", "input"]);
    assert!(input.invalid);
    assert_eq!(input.description.as_deref(), Some("Enter an email address"));
    assert!(shows(&app.context, "Enter an email address"));
    assert!(!shows(&app.context, "Used to sign in"));
    // The field kept the keyboard while the error came.
    assert!(input.focused);
    // The focus ring takes the outline's place while the field has focus,
    // in the same colour.
    assert!(outlined(&app));
    app.context
        .event(Event::pointer_moved(glassmere_scene::Point {
            x: 590.0,
            y: 390.0,
        }));
    app.context.event(Event::pointer_down());
    app.context.event(Event::pointer_up());
    app.frame();
    assert!(outlined(&app));

    app.send(|s| s.email = "tomas@example.com".into());
    app.frame();
    let input = node(&app, &["email", "input"]);
    assert!(!input.invalid);
    assert_eq!(input.description.as_deref(), Some("Used to sign in"));
    assert!(!outlined(&app));
}

#[test]
fn an_error_that_arrives_while_the_control_is_declared_as_it_was_outlines_it() {
    // Only the error changes: the control keeps its value, its style and its
    // focus, so nothing else makes it paint again.
    let view = |state: &State, ui: &mut Ui<'_, Msg<State>>| {
        let error = state.agreed.then(|| "Not an address".to_owned());
        ui.keyed("email", |ui| {
            ui.form_field(FormField::new("Email").error(error), |ui| {
                ui.keyed("input", |ui| {
                    ui.text_input("", "ada@", on(|_: &mut State, _: String| {}))
                });
            });
        });
    };
    let mut app = Driven::new(ROOT, State::default(), view);
    assert!(!outlined(&app));
    app.send(|s| s.agreed = true);
    app.frame();
    assert!(node(&app, &["email", "input"]).invalid);
    assert!(outlined(&app));
    app.send(|s| s.agreed = false);
    app.frame();
    assert!(!node(&app, &["email", "input"]).invalid);
    assert!(!outlined(&app));
}

#[test]
fn a_control_with_a_name_of_its_own_keeps_it_and_is_found_inside_rows() {
    let app = Driven::new(ROOT, State::default(), view);
    let check = node(&app, &["terms", "row", "box"]);
    assert_eq!(check.semantics.role, Role::Checkbox);
    assert_eq!(check.semantics.label, "I agree");
    // The field's note reached the control through the row around it.
    assert!(check.required);
    assert_eq!(check.description.as_deref(), Some("Needed to continue"));
    assert!(!check.invalid);
    assert!(shows(&app.context, "Terms *"));
}

#[test]
fn an_inner_field_keeps_its_control_and_a_valid_field_takes_none() {
    let view = |_: &State, ui: &mut Ui<'_, Msg<State>>| {
        ui.keyed("address", |ui| {
            ui.form_field(FormField::new("Address").required(true), |ui| {
                ui.keyed("street", |ui| {
                    ui.form_field(
                        FormField::new("Street").error("Enter a street".to_owned()),
                        |ui| {
                            ui.keyed("input", |ui| {
                                ui.text_input("", "", on(|_: &mut State, _: String| {}))
                            });
                        },
                    );
                });
                ui.keyed("city", |ui| {
                    ui.form_field(FormField::new("").required(true).error(None), |ui| {
                        ui.keyed("input", |ui| {
                            ui.text_input("City", "", on(|_: &mut State, _: String| {}))
                        });
                    });
                });
            });
        });
    };
    let app = Driven::new(ROOT, State::default(), view);
    let street = node(&app, &["address", "street", "input"]);
    assert_eq!(street.semantics.label, "Street");
    assert!(street.invalid);
    assert!(!street.required);
    let city = node(&app, &["address", "city", "input"]);
    assert_eq!(city.semantics.label, "City");
    assert!(city.required);
    assert!(!city.invalid);
    // A field with no label draws no lone mark.
    assert!(!shows(&app.context, " *"));
    assert!(!shows(&app.context, "*"));
}
