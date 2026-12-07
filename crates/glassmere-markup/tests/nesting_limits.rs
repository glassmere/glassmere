//! Deeply nested markup is an error that names the limit, not a stack
//! overflow. An overflow aborts the whole process, so each parse runs on a
//! thread with a small stack, the 2 MiB of a thread from `std::thread`: a
//! parser without a limit takes the test run down instead of failing one test.
use glassmere_markup::Markup;

/// Parses `source` on a thread with a 2 MiB stack.
fn parse(source: String) -> Result<(), String> {
    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(move || {
            Markup::parse(&source)
                .map(drop)
                .map_err(|error| error.message)
        })
        .unwrap()
        .join()
        .unwrap()
}

/// A `label`, which takes no children, with `expression` as a property.
fn property(expression: String) -> String {
    format!("label \"x\" {{\n  enabled: {expression}\n}}\n")
}

/// Inputs nested `depth` levels deep, each ending in an error at the bottom
/// when `closed` is false and well formed when it is true.
fn shapes(depth: usize, closed: bool) -> Vec<(&'static str, String)> {
    let end = |text: String| if closed { text } else { String::new() };
    let else_if = if closed { "" } else { " else if" };
    vec![
        (
            "elements",
            format!("{}{}", "column {".repeat(depth), end("}".repeat(depth))),
        ),
        (
            "parentheses",
            property(format!(
                "{}1{}",
                "(".repeat(depth),
                if closed { ")" } else { "]" }.repeat(depth)
            )),
        ),
        (
            "lists",
            property(format!(
                "{}1{}",
                "[".repeat(depth),
                if closed { "]" } else { ")" }.repeat(depth)
            )),
        ),
        (
            "minus signs",
            property(format!("{}{}", "-".repeat(depth), end("1".into()))),
        ),
        (
            "not signs",
            property(format!("{}{}", "!".repeat(depth), end("1".into()))),
        ),
        ("operators", property(format!("{}1", "1+".repeat(depth)))),
        (
            "conditional expressions",
            property(format!("{}{}", "1?1:".repeat(depth), end("1".into()))),
        ),
        (
            "quoted texts",
            format!(
                "label {}{}\n",
                "\"{".repeat(depth),
                end(format!("x{}", "}\"".repeat(depth)))
            ),
        ),
        (
            "else if",
            format!("if a {{}}{}{else_if}\n", " else if a {}".repeat(depth)),
        ),
    ]
}

#[test]
fn nesting_past_the_limit_is_an_error_that_names_it() {
    for closed in [false, true] {
        for (what, source) in shapes(10_000, closed) {
            let message = parse(source).expect_err(what);
            assert!(
                message.contains("nested too deeply (limit 64)"),
                "{what}, closed {closed}: {message}"
            );
        }
    }
}

#[test]
fn nesting_just_below_the_limit_parses_on_a_small_stack() {
    for (what, source) in shapes(60, true) {
        parse(source).unwrap_or_else(|message| panic!("{what}: {message}"));
    }
}
