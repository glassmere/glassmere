//! Compiles and runs the Rust snippets of docs/extending.md as they are written
//! there, and pins the catalogue line the guide shows.
use glassmere::{BUILTIN_MESSAGES, Context, Style};

#[test]
fn z_index_is_a_field_a_setter_and_a_stylesheet_property() {
    assert_eq!(Style::default().z_index, 0);
    assert_eq!(Style::default().z_index(3).z_index, 3);
    let mut style = Style::default();
    style.set_property("z-index", "-2").unwrap();
    assert_eq!(style.z_index, -2);
    assert!(Style::is_property("z-index"));
    assert!(style.set_property("z-index", "high").is_err());
}

#[test]
fn the_catalogue_line_of_the_guide_is_a_built_in_message() {
    assert!(BUILTIN_MESSAGES.contains(&("glassmere-palette-empty", "No command matches.")));
    assert_eq!(
        Context::new().tr("glassmere-palette-empty", &[]),
        "No command matches."
    );
}
