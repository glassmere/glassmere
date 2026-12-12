//! Deeply nested markup is an error that names the limit, not a stack
//! overflow. An overflow aborts the whole process, so each parse runs on a
//! thread with a small stack, the 2 MiB of a thread from `std::thread`: a
//! parser without a limit takes the test run down instead of failing one test.
use glassmere_core::{App, Effects, Ui};
use glassmere_markup::{Markup, MarkupEvent, Values};
use glassmere_scene::Size;
use glassmere_testing::Harness;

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

struct View(Markup);

impl App for View {
    type Message = MarkupEvent;
    fn update(&mut self, _: MarkupEvent, _: &mut Effects<'_, MarkupEvent>) {}
    fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
        self.0.show(ui, &Values::new(), |event| event);
    }
}

/// Shows `source` as an application does, declaring, laying out and reading
/// the tree, on a thread with a 1 MiB stack, the main thread of a Windows
/// program, and returns the style warnings. A stack overflow aborts the
/// process, so a view that needs more takes the whole run down. `bottom` says
/// that the label `x` at the bottom of the nesting has to be there.
fn show(source: String, bottom: bool) -> Vec<String> {
    std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(move || {
            let markup = Markup::parse(&source).unwrap();
            let harness = Harness::app(Size::new(400.0, 300.0), View(markup));
            assert!(
                !bottom || harness.query_label("x").is_some(),
                "the bottom is not shown"
            );
            harness.context().style_warnings().to_vec()
        })
        .unwrap()
        .join()
        .unwrap()
}

/// Elements that are shown, nested in `depth` levels around a label.
fn blocks(depth: usize) -> Vec<(&'static str, String)> {
    let around = |open: &str, close: &str| {
        format!("{}label \"x\"\n{}", open.repeat(depth), close.repeat(depth))
    };
    let kinds = [
        "column {",
        "if true {",
        "for i in [1] {",
        "row {",
        "collapsible \"c\" {\nopen: true\n",
        "scroll {",
        "box {",
        "grid {",
    ];
    // A component that is used more than 32 levels deep is left out.
    let uses = depth.min(31);
    vec![
        ("columns", around("column {", "}")),
        ("conditions", around("if true {", "}")),
        ("loops", around("for i in [1] {", "}")),
        (
            "collapsibles",
            around("collapsible \"c\" {\nopen: true\n", "}"),
        ),
        // A tab is a level of its own, inside its `tabs`.
        ("tabs", around("tabs { tab \"t\" {", "}}")),
        (
            "else if",
            format!(
                "if false {{}}{} else {{ label \"x\" }}\n",
                " else if false {}".repeat(depth)
            ),
        ),
        (
            "components",
            (1..=uses).fold(
                "component C0() { label \"x\" }\n".to_owned(),
                |source, level| {
                    format!(
                        "{source}component C{level}() {{ column {{ C{} }} }}\n",
                        level - 1
                    )
                },
            ) + &format!("C{uses}\n"),
        ),
        (
            "all of them in turn",
            format!(
                "{}label \"x\"\n{}",
                (0..depth)
                    .map(|level| kinds[level % kinds.len()])
                    .collect::<String>(),
                "}".repeat(depth)
            ),
        ),
    ]
}

/// The deepest nesting of each of `shapes` that is read: the limit is found
/// by halving, because reading near it takes a while.
fn deepest(shapes: impl Fn(usize) -> Vec<(&'static str, String)>) -> Vec<(&'static str, String)> {
    (0..shapes(1).len())
        .map(|index| {
            let (mut read, mut refused) = (1, 100);
            while refused - read > 1 {
                let depth = (read + refused) / 2;
                if parse(shapes(depth).swap_remove(index).1).is_ok() {
                    read = depth;
                } else {
                    refused = depth;
                }
            }
            shapes(read).swap_remove(index)
        })
        .collect()
}

/// Whatever the limit lets be read can be shown on the stack of a thread
/// that was given 1 MiB. The shapes are nested as deeply as it allows, and a
/// show that needs more stack takes the whole test run down.
#[test]
fn markup_nested_to_the_limit_is_shown_on_a_1_mib_stack() {
    let expressions = deepest(|depth| shapes(depth, true))
        .into_iter()
        .filter(|(what, _)| *what != "else if");
    for (what, source) in deepest(blocks) {
        let warnings = show(source, true);
        assert!(warnings.is_empty(), "{what}: {warnings:?}");
    }
    for (what, source) in expressions {
        let warnings = show(source, false);
        assert!(warnings.is_empty(), "{what}: {warnings:?}");
    }
    // An element with nothing in it at the bottom is the one that is deepest.
    let bare = |depth: usize| {
        vec![(
            "a bare element",
            format!("{}column\n{}", "column {".repeat(depth), "}".repeat(depth)),
        )]
    };
    for (what, source) in deepest(bare) {
        let warnings = show(source, false);
        assert!(warnings.is_empty(), "{what}: {warnings:?}");
    }
}

/// The body of a component is read apart from where it is used, so the limit
/// of the file bounds each body and not what a show adds up to. A show counts
/// the levels through the components, and leaves out what is past the limit.
#[test]
fn nesting_through_components_is_cut_at_the_limit_with_a_warning() {
    // 31 components, as many as can use each other, each around 50 columns.
    let source = (1..=31).fold(
        "component C0() { label \"x\" }\n".to_owned(),
        |source, n| {
            format!(
                "{source}component C{n}() {{ {}C{}{} }}\n",
                "column { ".repeat(50),
                n - 1,
                " }".repeat(50)
            )
        },
    ) + "C31\n";
    let warnings = show(source, false);
    assert!(!warnings.is_empty(), "nothing was reported");
    for warning in warnings {
        assert!(warning.contains("64 levels"), "{warning}");
    }
}
