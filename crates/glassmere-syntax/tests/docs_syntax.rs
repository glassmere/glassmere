//! Pins what the `glassmere-syntax` documentation says about naming a
//! language and about the themes `new` picks.
use glassmere_syntax::SyntectHighlighter;

#[test]
fn languages_are_found_by_extension_or_name_without_regard_to_case() {
    for (text, language) in [
        ("rs", "Rust"),
        ("Rust", "Rust"),
        ("rust", "Rust"),
        ("RUST", "Rust"),
        ("json", "JSON"),
        ("nonsense", "Plain Text"),
        ("", "Plain Text"),
    ] {
        assert_eq!(SyntectHighlighter::new(text, false).language(), language);
    }
    let mut highlighter = SyntectHighlighter::new("rs", true);
    highlighter.set_language("json");
    assert_eq!(highlighter.language(), "JSON");
    let languages = SyntectHighlighter::languages();
    assert!(
        languages.contains(&"Plain Text")
            && languages.contains(&"Rust")
            && languages.contains(&"JSON")
    );
    let themes = SyntectHighlighter::themes();
    assert!(themes.contains(&"base16-ocean.dark") && themes.contains(&"InspiredGitHub"));
    assert!(SyntectHighlighter::with_theme("rs", "InspiredGitHub").is_some());
    assert!(SyntectHighlighter::with_theme("rs", "nope").is_none());
}
