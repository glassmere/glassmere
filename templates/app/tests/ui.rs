//! Drives the app with no window, no GPU and no fonts. Finders go by the
//! label a screen reader would announce.
use glassmere::{Key, Size};
use glassmere_testing::Harness;
use {{crate_name}}::{Msg, Notes};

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

    assert_eq!(ui.state().texts(), ["Buy milk"]);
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
    assert_eq!(Notes::restore(&saved).texts(), ["Keep me"]);
}

/// The same note twice is two rows. Rows are named by id, not by text; named
/// by text, the second would share its key with the first, which panics in a
/// debug build.
#[test]
fn the_same_note_can_be_added_twice_and_removed_one_at_a_time() {
    let mut ui = harness();
    let field = ui.by_label("New note");
    ui.focus(field);
    for _ in 0..2 {
        ui.type_text("a");
        ui.press(Key::Enter);
    }
    assert_eq!(ui.state().texts(), ["a", "a"]);

    let first = ui.state().notes[0].id;
    ui.send(Msg::Remove(first));
    assert_eq!(ui.state().notes.len(), 1);
    assert_ne!(ui.state().notes[0].id, first);
}

/// The field fills the row the Add button sits in; in an auto-width row its
/// `flex` has nothing to grow into and it collapses to the padding.
#[test]
fn the_field_fills_the_row() {
    let ui = harness();
    assert!(ui.bounds(ui.by_label("New note")).width > 300.0);
}
