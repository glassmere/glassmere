//! Drives the app with no window, no GPU and no fonts. Finders go by the
//! label a screen reader would announce.
use glassmere::{Key, Size};
use glassmere_testing::Harness;
use {{crate_name}}::Notes;

fn harness() -> Harness<Notes> {
    Harness::app(Size::new(520.0, 560.0), Notes::default())
}

#[test]
fn a_note_is_added_with_enter() {
    let mut ui = harness();

    let field = ui.by_label("New note");
    ui.focus(field);
    ui.type_text("Buy milk");
    ui.press(Key::Enter);

    assert_eq!(ui.state().notes, ["Buy milk"]);
    assert_eq!(ui.state().draft, "");
}

#[test]
fn the_state_survives_a_rebuild() {
    let saved = {
        let mut ui = harness();
        let field = ui.by_label("New note");
        ui.focus(field);
        ui.type_text("Keep me");
        ui.press(Key::Enter);
        glassmere::App::save_state(ui.state()).unwrap()
    };
    assert_eq!(Notes::restore(&saved).notes, ["Keep me"]);
}
