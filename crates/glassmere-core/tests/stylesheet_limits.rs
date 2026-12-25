//! A stylesheet is a file a person edits, so text that nests too deep or
//! expands too far is an error with a line, not a stack overflow or gigabytes
//! of values; and a byte order mark that an editor saved is not part of it.
use glassmere_core::{StyleSheet, StyleSheetError};
use std::fmt::Write as _;

/// Parses on a thread with a 1 MiB stack, the smallest main thread of the
/// platforms. A stack overflow aborts the process, so a missing limit fails
/// the whole test run loudly.
fn parse(text: String) -> Result<StyleSheet, StyleSheetError> {
    std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || StyleSheet::parse(&text))
        .unwrap()
        .join()
        .unwrap()
}

fn error(text: String) -> String {
    let error = parse(text).expect_err("the sheet was accepted");
    format!("line {}: {}", error.line, error.message)
}

const SHEET: &str = "class card { padding: 4 }";

#[test]
fn a_byte_order_mark_before_the_first_line_is_skipped() {
    for first in [
        "class card { padding: 4 }",
        "// header",
        "--gap: 4",
        "theme dark",
    ] {
        let text = format!("{first}\nclass other {{ padding: var(--gap, 2) }}\n");
        assert!(parse(text.clone()).is_ok(), "control: {first}");
        let sheet = parse(format!("\u{feff}{text}")).unwrap_or_else(|_| panic!("{first}"));
        assert!(sheet.class("other").is_some(), "{first}");
    }
    let crlf = format!("\u{feff}theme dark\r\n{SHEET}\r\n");
    assert!(parse(crlf).unwrap().class("card").is_some());
}

#[test]
fn a_byte_order_mark_that_is_not_first_is_still_an_error() {
    assert!(error(format!("{SHEET}\n\u{feff}{SHEET}")).starts_with("line 2:"));
}

/// `class a { padding: var(--m, var(--m, ... 1 ...)) }` with `levels` fallbacks.
fn fallbacks(levels: usize) -> String {
    let value = format!("{}1{}", "var(--m, ".repeat(levels), ")".repeat(levels));
    format!("class a {{\n    padding: {value}\n}}\n")
}

#[test]
fn nested_var_fallbacks_are_limited_to_16_levels() {
    assert!(parse(fallbacks(16)).unwrap().class("a").is_some());
    assert_eq!(
        error(fallbacks(17)),
        "line 2: var() fallbacks are nested more than 16 levels deep"
    );
    assert!(error(fallbacks(20_000)).contains("nested more than 16 levels"));
}

/// `class a { &.b { &.b { ... } } }` with `levels` nested rules.
fn rules(levels: usize) -> String {
    format!(
        "class a {{\n{}{}}}\n",
        "&.b {\n".repeat(levels),
        "}\n".repeat(levels)
    )
}

#[test]
fn nested_rules_are_limited_to_16_levels() {
    let sheet = parse(rules(16)).unwrap();
    assert!(sheet.class(&format!("a{}", ".b".repeat(16))).is_some());
    assert_eq!(
        error(rules(17)),
        "line 18: rules are nested more than 16 levels deep"
    );
    assert!(error(rules(20_000)).contains("nested more than 16 levels"));
}

#[test]
fn state_rules_inside_variants_count_toward_the_nesting_limit() {
    let deep = format!(
        "class a {{\n{}&:hover {{ opacity: 1 }}\n}}\n",
        "&.b {\n".repeat(16)
    );
    assert!(error(deep).contains("nested more than 16 levels"));
}

/// `--v0: x`, then `--vN: var(--vN-1) var(--vN-1)` for N in 1..=levels. The
/// value of `--vN` is 2^(N+1) - 1 bytes long.
fn doubling(levels: u32, separator: &str) -> String {
    let mut text = String::from("--v0: x");
    for n in 1..=levels {
        write!(text, "{separator}--v{n}: var(--v{0}) var(--v{0})", n - 1).unwrap();
    }
    text
}

#[test]
fn a_value_is_limited_to_64_kib_once_var_is_replaced() {
    // 2^16 - 1 bytes fit; 2^17 - 1 do not.
    assert!(parse(doubling(15, "; ")).is_ok());
    for separator in ["; ", "\n"] {
        let message = error(doubling(24, separator));
        assert!(message.ends_with("a value is longer than 65536 bytes once var() is replaced"));
    }
    // A property and a token use the same limit as a variable.
    let property = format!(
        "{}\nclass a {{ padding: var(--v15) var(--v15) }}\n",
        doubling(15, "\n")
    );
    assert!(error(property).starts_with("line 17:"));
    let token = format!(
        "{}\ntoken accent var(--v15) var(--v15)\n",
        doubling(15, "\n")
    );
    assert!(error(token).starts_with("line 17:"));
}

#[test]
fn a_long_value_without_var_is_limited_too() {
    let text = format!("class a {{ font-family: \"{}\" }}\n", "x".repeat(70_000));
    assert!(error(text).contains("longer than 65536 bytes"));
}

#[test]
fn all_the_variables_together_are_limited_to_1_mib() {
    // `--v15` is 64 KiB, and each `--wN` line stores a copy of it.
    let copies = |lines: usize| {
        let mut text = doubling(15, "\n");
        for n in 0..lines {
            write!(text, "\n--w{n}: var(--v15)").unwrap();
        }
        text
    };
    assert!(parse(copies(14)).is_ok());
    assert_eq!(
        error(copies(3_000)),
        "line 31: the variables hold more than 1048576 bytes once var() is replaced"
    );
}

#[test]
fn a_variable_declared_again_replaces_its_old_value_in_the_count() {
    let mut text = doubling(15, "\n");
    for _ in 0..100 {
        text.push_str("\n--w: var(--v15)");
    }
    assert!(parse(text).is_ok());
}

#[test]
#[cfg(feature = "std")]
fn a_line_full_of_slashes_is_read_in_linear_time() {
    let slashes = "/".repeat(400_000);
    let started = std::time::Instant::now();
    for text in [
        format!("class a {{ font-family: \"{slashes}\" }}"),
        format!("class a {{ area: ({slashes})"),
    ] {
        let _sheet = StyleSheet::parse(&text);
    }
    assert!(started.elapsed().as_secs() < 3);
}
