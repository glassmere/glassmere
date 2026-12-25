//! A font the application ships is shaped with like an installed one.
use glassmere_scene::{FontFamily, TextMeasurer, TextStyle};
use glassmere_text::cosmic_text::{FontSystem, fontdb::Database};
use glassmere_text::{Font, TextSystem};
use std::collections::HashMap;

static FIRA: &[u8] = include_bytes!("../fonts/FiraMono-Regular.ttf");

/// A text system with no fonts at all, so whatever it finds came from `add_font`.
fn empty() -> TextSystem {
    TextSystem {
        fonts: FontSystem::new_with_locale_and_db("en-US".into(), Database::new()),
        buffers: HashMap::new(),
    }
}

#[test]
fn an_added_font_is_found_and_shapes_text() {
    let mut system = empty();
    assert!(!system.has_family("Fira Mono"));
    assert_eq!(system.add_font(&Font::from_static(FIRA)), 1);
    assert!(system.has_family("Fira Mono"));
    let style = TextStyle {
        font_size: 20.0,
        family: FontFamily::Named("Fira Mono".into()),
        ..TextStyle::default()
    };
    // A cell of Fira Mono at 20 px is 12 wide.
    let width = system.measure_styled("abcd", &style, None).width;
    assert!((width - 48.0).abs() < 0.5, "{width}");
}

#[test]
fn a_block_shaped_before_the_font_was_added_is_shaped_again_with_it() {
    let mut system = TextSystem::with_fonts([FIRA.to_vec()]);
    let style = TextStyle {
        font_size: 20.0,
        ..TextStyle::default()
    };
    let before = system.measure_styled("abcd", &style, None);
    assert_eq!(system.buffers.len(), 1);
    // A face that was not there when the block was shaped may suit it better,
    // so what was shaped is dropped, and shaped again at the next use.
    assert_eq!(system.add_font(&Font::from_static(FIRA)), 1);
    assert!(system.buffers.is_empty());
    assert_eq!(system.measure_styled("abcd", &style, None), before);
    assert_eq!(system.buffers.len(), 1);
}

#[test]
fn bytes_that_are_not_a_font_add_no_face() {
    let mut system = empty();
    assert_eq!(
        system.add_font(&Font::from_bytes(b"not a font".to_vec())),
        0
    );
    assert!(!system.has_family("not a font"));
}

#[test]
fn clones_share_their_bytes() {
    let font = Font::from_static(FIRA);
    assert_eq!(font, font.clone());
    assert_ne!(font, Font::from_static(FIRA));
    assert_eq!(format!("{font:?}"), format!("Font({} bytes)", FIRA.len()));
}

/// Shaping finds a family by its exact name, so that is what is installed; a
/// name in another case is reported as missing rather than silently replaced.
#[test]
fn a_family_in_another_case_is_not_installed_as_it_is_not_shaped_with() {
    let system = TextSystem::with_fonts([include_bytes!("../fonts/FiraMono-Regular.ttf").to_vec()]);
    assert!(system.has_family("Fira Mono"));
    assert!(!system.has_family("fira mono"));
}
