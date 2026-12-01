//! Pins what the `glassmere-fluent` documentation says about the chain of
//! locales, isolates, `add` and `load_dir`.
use glassmere_core::{MessageArg, Messages};
use glassmere_fluent::FluentMessages;

fn chain(locale: &str, fallback: &str) -> Vec<String> {
    FluentMessages::new(locale, fallback)
        .unwrap()
        .chain()
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_chain_is_the_locale_its_language_and_the_fallback_without_repeats() {
    assert_eq!(chain("cs_CZ", "en"), ["cs-CZ", "cs", "en"]);
    assert_eq!(chain("cs", "cs"), ["cs"]);
    assert_eq!(chain("en-US", "EN-us"), ["en-US", "en"]);
    let error = FluentMessages::new("not a tag!", "en").err().unwrap();
    assert_eq!((error.line, error.file), (0, None));
    assert_eq!(error.locale, "not a tag!");
}

#[test]
fn isolates_are_off_until_asked_for_and_add_reports_what_it_did() {
    let name = [("n", MessageArg::from("Ada"))];
    let mut messages = FluentMessages::new("cs", "en").unwrap();
    // A locale outside the chain adds nothing.
    assert_eq!(messages.add("fr", "a = b"), Ok(false));
    assert_eq!(messages.add("cs", "a = { $n } x"), Ok(true));
    assert_eq!(messages.text("a", &name).as_deref(), Some("Ada x"));
    // A catalog that does not parse is an error and adds nothing.
    let error = messages.add("cs", "b = { ").unwrap_err();
    assert_eq!((error.locale.as_str(), error.line), ("cs", 1));
    assert_eq!(messages.text("b", &[]), None);
    let mut isolating = FluentMessages::new("cs", "en").unwrap().isolating(true);
    isolating.add("cs", "a = { $n } x").unwrap();
    assert_eq!(
        isolating.text("a", &name).as_deref(),
        Some("\u{2068}Ada\u{2069} x")
    );
    // The framework's own texts for the languages of the chain are in.
    assert_eq!(
        messages
            .text("glassmere-grid-hide", &[("name", MessageArg::from("X"))])
            .as_deref(),
        Some("Skrýt sloupec X")
    );
    // A missing folder is not an error.
    assert_eq!(messages.load_dir("/nonexistent/audit-r10"), Ok(0));
}
