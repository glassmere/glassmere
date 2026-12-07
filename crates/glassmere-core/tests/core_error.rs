use core::error::Error as _;
use glassmere_core::{CoreError, Style};

fn is_send_sync<T: Send + Sync + 'static>() {}

#[test]
fn a_core_error_shows_its_message_and_has_no_cause() {
    is_send_sync::<CoreError>();
    for (error, text) in [
        (
            CoreError::Property("unknown property `x`".into()),
            "unknown property `x`",
        ),
        (
            CoreError::Pattern("unclosed group".into()),
            "unclosed group",
        ),
        (
            CoreError::Cell("A name is required.".into()),
            "A name is required.",
        ),
    ] {
        assert_eq!(error.to_string(), text);
        assert!(error.source().is_none());
    }
}

#[test]
fn set_property_says_property() {
    let error = Style::default()
        .set_property("no-such-property", "1")
        .unwrap_err();
    assert!(matches!(error, CoreError::Property(_)), "{error:?}");
}

#[cfg(feature = "std")]
#[test]
fn find_all_regex_says_pattern() {
    let document = glassmere_core::TextDocument::from_text("abc");
    let error = document.find_all_regex("(", true).unwrap_err();
    assert!(matches!(error, CoreError::Pattern(_)), "{error:?}");
}
