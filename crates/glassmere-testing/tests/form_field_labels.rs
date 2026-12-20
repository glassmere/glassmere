//! A form field shows a label that names its control, so two nodes carry one
//! label. The finders take the control; a label that only looks like another
//! node's name stays a second match.
use glassmere_core::{App, Effects, FormField, Role, TextInput, Ui};
use glassmere_scene::Size;
use glassmere_testing::Harness;

struct Page;

impl App for Page {
    type Message = String;

    fn update(&mut self, _: String, _: &mut Effects<'_, String>) {}

    fn view(&self, ui: &mut Ui<'_, String>) {
        // The control has no name of its own, so the label names it.
        ui.form_field("Name", |ui| {
            ui.text_input("", "", |text| text);
        });
        // The control has the label's text as its own name.
        ui.form_field("Nick", |ui| {
            ui.text_input(TextInput::new("Nick"), "", |text| text);
        });
        // A required field's label reads `Phone *`; its control `Phone`.
        ui.form_field(FormField::new("Phone").required(true), |ui| {
            ui.text_input("", "", |text| text);
        });
        // The control has another name: nothing here is named `Team` but the
        // label, and a field elsewhere that is.
        ui.form_field("Team", |ui| {
            ui.text_input(TextInput::new("Lead"), "", |text| text);
        });
        ui.text_input(TextInput::new("Team"), "", |text| text);
        // The outer field takes the second control of the one inside it.
        ui.form_field("Address", |ui| {
            ui.form_field("Street", |ui| {
                ui.text_input("", "", |text| text);
                ui.text_input("", "", |text| text);
            });
        });
        // Not in a form field: a label and a control with the same text.
        ui.label("Notes");
        ui.text_input(TextInput::new("Notes"), "", |text| text);
    }
}

fn harness() -> Harness<Page> {
    Harness::app(Size::new(400.0, 600.0), Page)
}

#[test]
fn the_control_of_a_form_field_is_the_match_for_the_fields_label() {
    let harness = harness();
    for label in ["Name", "Nick", "Phone"] {
        let control = harness.by_label(label);
        let node = harness.context().node(control).unwrap();
        assert_eq!(node.semantics.role, Role::TextInput, "{label}");
        assert_eq!(harness.query_label(label), Some(control), "{label}");
    }
}

#[test]
fn a_required_fields_label_is_found_by_its_own_text() {
    let harness = harness();
    let label = harness.by_label("Phone *");
    assert_eq!(
        harness.context().node(label).unwrap().semantics.role,
        Role::Label
    );
}

#[test]
fn a_label_that_names_no_match_stays_a_match() {
    let harness = harness();
    for label in ["Team", "Notes"] {
        assert_eq!(harness.query_label(label), None, "{label}");
        let message =
            *std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| harness.by_label(label)))
                .unwrap_err()
                .downcast::<String>()
                .unwrap();
        assert!(message.contains("ambiguous"), "{message}");
    }
}

#[test]
fn a_field_around_another_field_labels_the_control_it_took() {
    let harness = harness();
    for label in ["Address", "Street"] {
        let node = harness.context().node(harness.by_label(label)).unwrap();
        assert_eq!(node.semantics.role, Role::TextInput, "{label}");
        let shown = harness.context().node(node.labelled_by.unwrap()).unwrap();
        assert_eq!(shown.semantics.label, label);
    }
}
