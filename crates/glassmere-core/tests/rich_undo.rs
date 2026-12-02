//! Undo of a rich document: what one step takes back.
use glassmere_core::RichDocument;

/// Typing replaces what a select-all selected as a step of its own. It must
/// not join the typing that came before the selection, or undoing it takes
/// that typing back as well.
#[test]
fn typing_over_a_select_all_is_its_own_undo_step() {
    let mut document = RichDocument::new();
    document.insert_text("a");
    document.insert_text("b");
    assert_eq!(document.plain_text(), "ab");

    document.select_all();
    document.insert_text("c");
    assert_eq!(document.plain_text(), "c");

    assert!(document.undo());
    assert_eq!(document.plain_text(), "ab");
}
