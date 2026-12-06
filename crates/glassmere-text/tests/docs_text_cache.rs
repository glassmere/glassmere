//! Pins what the `glassmere-text` documentation says about `ensure_styled`
//! and `retain`: a width is ignored unless the style wraps, equal requests
//! share a buffer, and `retain` keeps only the keys it is given.
use glassmere_scene::{TextStyle, TextWrap};
use glassmere_text::TextSystem;
use std::collections::HashSet;

#[test]
fn width_matters_only_to_wrapped_text_and_retain_drops_the_rest() {
    let mut system = TextSystem::default();
    let plain = TextStyle::default();
    let wrapped = TextStyle {
        wrap: TextWrap::Word,
        ..TextStyle::default()
    };
    let unwrapped = system.ensure_styled("hello world", &plain, None);
    assert_eq!(
        system.ensure_styled("hello world", &plain, Some(30.0)),
        unwrapped
    );
    assert_eq!(system.ensure("hello world", 16.0), unwrapped);
    assert_eq!(system.buffers.len(), 1);
    // A size under 1 is shaped as 1, and one that is not finite as 16.
    assert_eq!(
        system.ensure("hello world", 0.25),
        system.ensure("hello world", 1.0)
    );
    assert_eq!(system.ensure("hello world", f32::NAN), unwrapped);
    assert_eq!(system.ensure("hello world", f32::INFINITY), unwrapped);
    assert_eq!(system.buffers.len(), 2);
    let narrow = system.ensure_styled("hello world", &wrapped, Some(30.0));
    assert_ne!(narrow, system.ensure_styled("hello world", &wrapped, None));
    assert_eq!(system.buffers.len(), 4);
    system.retain(&HashSet::from([narrow.clone()]));
    assert_eq!(system.buffers.len(), 1);
    assert!(system.buffers.contains_key(&narrow));
}
