//! The ops a click is made of can be built outside the crate: the types they
//! carry are exported.
use glassmere_core::{
    Granularity, RichDocument, RichGranularity, RichOp, RichPosition, TextDocument, TextOp,
};

#[test]
fn a_double_click_in_a_text_area_selects_the_word() {
    let mut document = TextDocument::from_text("alpha beta gamma");
    document.apply(TextOp::Pointer {
        line: 0,
        byte: 8,
        select: false,
        granularity: Granularity::Word,
        add: false,
    });
    assert_eq!(document.selected_text(), "beta");
}

#[test]
fn a_triple_click_in_a_text_area_selects_the_line() {
    let mut document = TextDocument::from_text("one\ntwo\nthree");
    document.apply(TextOp::Pointer {
        line: 1,
        byte: 1,
        select: false,
        granularity: Granularity::Line,
        add: false,
    });
    assert_eq!(document.selected_text(), "two\n");
}

#[test]
fn a_double_click_in_a_rich_editor_selects_the_word() {
    let mut document = RichDocument::from_markdown("alpha beta gamma");
    document.apply(RichOp::SetCursor {
        position: RichPosition {
            block: 0,
            offset: 8,
        },
        select: false,
        granularity: RichGranularity::Word,
    });
    assert_eq!(document.selected_text(), "beta");
}
