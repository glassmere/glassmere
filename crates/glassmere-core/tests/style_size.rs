//! `Style` is built, moved and compared for every node on every frame, so its
//! size is part of the speed of a frame. It was 776 bytes in 0.1.8 and 912 in
//! 0.1.9; the properties most nodes never set (animations, an image) sit
//! behind a `Box` so they cost a pointer, which brings it to 552. Raise the limit only with a
//! measurement of `form/one-row` and `form/memo` against it.

use glassmere_core::Style;

#[test]
fn style_stays_small() {
    let size = std::mem::size_of::<Style>();
    assert!(size <= 560, "Style is {size} bytes");
}
