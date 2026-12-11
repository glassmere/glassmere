//! The text formats Glassmere reads at run time (stylesheets, markup, SVG path
//! data, dock layouts, Markdown and typed numbers) come from files and fields
//! an application's users can edit, so a parser must answer any text with a
//! value or an error, never a panic.
//!
//! Each test starts from real inputs (the examples' files and documented
//! snippets), damages them at random (cut, splice, repeat, swap in a token or a
//! character from a dictionary of the format's own syntax and of awkward
//! Unicode) and parses the result. The generator is seeded, so a failure
//! prints an input that reproduces it; `GLASSMERE_FUZZ_ROUNDS` runs more
//! rounds than CI does.
use glassmere_core::{App, Effects, Ui};
use glassmere_markup::MarkupEvent;
use glassmere_scene::Size;
use glassmere_testing::Harness;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Mutex, PoisonError};

/// The panic hook is the process's, and the tests of this file run at once: each
/// holds this while its own hook is set, so that none restores another's.
static HOOK: Mutex<()> = Mutex::new(());

/// A xorshift generator: deterministic, and enough to pick mutations.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

/// Characters that tend to break hand-written parsers: multi-byte text at a
/// byte boundary, controls, a byte order mark, digits and signs.
const AWKWARD: &[&str] = &[
    "é",
    "ž",
    "日本",
    "🦀",
    "\u{301}",
    "\u{200f}",
    "\u{feff}",
    "\0",
    "\t",
    "\r\n",
    "\n",
    " ",
    "-",
    "+",
    ".",
    "e",
    "E",
    "1e309",
    "-0",
    "NaN",
    "inf",
    "9999999999999999999999",
];

/// Replaces, inserts or removes a few pieces of `text`, on character
/// boundaries.
fn mutate(rng: &mut Rng, text: &str, tokens: &[&str]) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    for _ in 0..1 + rng.below(4) {
        let at = rng.below(chars.len() + 1);
        match rng.below(6) {
            // Cut the rest off, as a save interrupted halfway does.
            0 => chars.truncate(at),
            // Drop a run.
            1 => {
                let end = (at + rng.below(8)).min(chars.len());
                chars.drain(at..end);
            }
            // Repeat a run.
            2 => {
                let end = (at + rng.below(16)).min(chars.len());
                let run: Vec<char> = chars[at..end].to_vec();
                chars.splice(at..at, run);
            }
            // A token of the format, or an awkward character.
            3 | 4 => {
                let piece = if rng.below(2) == 0 {
                    rng.pick(tokens)
                } else {
                    rng.pick(AWKWARD)
                };
                chars.splice(at..at, piece.chars());
            }
            // Replace one character.
            _ => {
                if at < chars.len() {
                    chars[at] = rng.pick(AWKWARD).chars().next().unwrap_or('?');
                }
            }
        }
    }
    chars.into_iter().collect()
}

fn rounds() -> usize {
    std::env::var("GLASSMERE_FUZZ_ROUNDS")
        .ok()
        .and_then(|rounds| rounds.parse().ok())
        .unwrap_or(3000)
}

/// Parses mutations of every seed and fails with the first input that
/// panicked.
fn never_panics(name: &str, seeds: &[&str], tokens: &[&str], parse: impl Fn(&str)) {
    never_panics_in(name, rounds(), seeds, tokens, parse);
}

/// [`never_panics`] with `rounds` of damage.
fn never_panics_in(
    name: &str,
    rounds: usize,
    seeds: &[&str],
    tokens: &[&str],
    parse: impl Fn(&str),
) {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    // Each seed, whole and empty, first.
    let mut inputs: Vec<String> = seeds.iter().map(|seed| (*seed).to_owned()).collect();
    inputs.push(String::new());
    for round in 0..rounds {
        let seed = seeds[round % seeds.len()];
        inputs.push(mutate(&mut rng, seed, tokens));
    }
    let swap = HOOK.lock().unwrap_or_else(PoisonError::into_inner);
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let failed = inputs
        .iter()
        .find(|input| catch_unwind(AssertUnwindSafe(|| parse(input))).is_err());
    std::panic::set_hook(hook);
    drop(swap);
    if let Some(input) = failed {
        panic!("the {name} parser panicked on {input:?}");
    }
}

#[test]
fn the_stylesheet_parser_never_panics() {
    let seeds = [
        include_str!("../../../examples/theming.style"),
        include_str!("../../../examples/images.style"),
        "--accent: #22b0a0;\ntoken accent var(--accent)\n.card extends .panel {\n  padding: 12 8;\n  hover.background: #ffffff;\n  &:pressed { radius: 4; }\n  area: 1 2 3 4;\n  columns: 1fr 200 auto;\n  transition: 150ms ease-out;\n}\n",
    ];
    let tokens = [
        "{",
        "}",
        ";",
        ":",
        ".",
        "&:",
        "&.",
        "//",
        "#",
        "#fff",
        "#ff00ff80",
        "var(",
        ")",
        "--",
        "extends",
        "token",
        "theme",
        "px",
        "%",
        "fr",
        "ms",
        "rgb(",
        "hover.",
        "background",
        "padding",
        "area",
        "columns",
        "font-family",
        "transition",
        "shadow",
        "gradient",
    ];
    never_panics("stylesheet", &seeds, &tokens, |text| {
        let _parsed = glassmere_core::StyleSheet::parse(text);
    });
}

/// Files that use what `examples/markup.glass` does not: every kind of
/// element, every kind of value and each of the statements, whole and as
/// short pieces. A damaged file stops the parser at its first mistake, so a
/// piece of its own keeps a mistake near one construct from hiding the rest.
const MARKUP_SEEDS: &[&str] = &[
    include_str!("../../../examples/markup.glass"),
    r##"// Every kind of element and value.
data { a: 1, b: "two", c: [1, 2, { d: none }], flag: true, nothing: none }
component Card(title, body) {
    box.card { padding: 8; key: title
        label "{title}" { font-weight: 700 }
        label "{body}"
    }
}
column { gap: 4; hover.background: #22b0a0; columns: 1fr 200 auto
    tabs { bind: a
        tab "One" { slider "S" { bind: a; min: 0; max: 10; step: 0.5 } }
        tab "Two" { number "N" { value: a * 2 - 1; decimals: 2; suffix: " px" } }
    }
    combo "Pick" { items: c; bind: a }
    collapsible "More" { open: flag
        grid { columns: 1fr 1fr; gap: 4
            image "Logo" { src: "logo.png"; fit: cover }
            spacer
        }
    }
    progress "P" { value: a / 10 }
    spinner "Busy"
    link "Docs" { on-click: open("docs", a); tooltip: "Opens {b}" }
    checkbox "C" { checked: flag && !nothing; on-toggle: toggle }
    switch "W" { bind: flag }
    radio "R" { bind: a; option: 1 }
    input "I" { bind: b; placeholder: "x"; password: false; on-submit: send }
    if len(c) > 2 || a % 2 == 0 { Card { title: "Hi"; body: c } } else if flag { Card "Yo" { body: "{a + 1}" } } else { label "none" }
    for item, index in c { label "{index}: {item}" { key: index } }
    label "{flag ? a : -a / 0}" { enabled: a != none; width: 50%; wrap: word }
}
"##,
    "data { items: [{ id: 1, tags: [\"a\", \"b\"] }, { id: 2, tags: [] }] }\ncolumn { for item in items { row { key: item.id\n for tag, at in item.tags { label \"{tag}{at}\" } } } }",
    "component Pair(left, right) { row { label \"{left}\"; label \"{right}\" } }\nPair \"a\" { right: 1 + 2 * 3 }\nPair { left: len([1, 2]); right: \"{1 > 2 ? \"x\" : \"y\"}\" }",
    "column { if a { label \"a\" } else if b { label \"b\" } else if !c { label \"c\" } else { label \"d\" } }",
    "label \"{a == b != c < d <= e > f >= g}\" { foreground: {a ? \"#fff\" : \"#000\"}; padding: {a} {b}; opacity: 0.5 }",
    "box.panel { padding: 12 8; radius: 4; hover.background: #22b0a0; transition: 150ms ease-out }",
    "grid { columns: 1fr 200 auto; rows: auto 1fr\n  box { area: 1 2 3 4 }\n  box { area: 2 3 }\n}",
    "slider \"v\" { value: 1 / 0; min: -9999999999999999999999; max: 0 / 0; step: 0 }\nnumber \"n\" { min: 5; max: 1; decimals: 99 }",
    "button \"Go\" { on-click: go(1, \"two\", [3], { four: 5 }, none, true) }",
    "scroll { tabs { selected: 99; tab \"x\" { } tab \"y\" { label \"}}\" } } }",
];

/// What the language is written with, its elements and their properties, and
/// what breaks its readers: what is left open, left out or too large.
const MARKUP_TOKENS: &[&str] = &[
    "{",
    "}",
    "{{",
    "}}",
    "(",
    ")",
    "[",
    "]",
    "\"",
    "'",
    "\\\"",
    ":",
    ";",
    ",",
    ".",
    "?",
    "!",
    "=",
    "==",
    "!=",
    "<",
    ">",
    "<=",
    ">=",
    "&&",
    "||",
    "&",
    "|",
    "%",
    "/ 0",
    "* ",
    "- ",
    "+ ",
    "//",
    "#",
    "#fff",
    "{count}",
    "\"{",
    "}\"",
    "1e309",
    "-1e309",
    "0 / 0",
    "none",
    "true",
    "false",
    "len(",
    "data",
    "component",
    "extends",
    "for",
    "if",
    "in",
    "else",
    "else if",
    "key",
    "key:",
    "bind:",
    "tooltip:",
    "enabled:",
    "on-click:",
    "on-toggle:",
    "on-change:",
    "on-submit:",
    "hover.",
    "hover.background",
    "area",
    "columns",
    "100%",
    "1fr",
    "column",
    "row",
    "box",
    "grid",
    "scroll",
    "spacer",
    "label",
    "button",
    "link",
    "checkbox",
    "switch",
    "radio",
    "slider",
    "input",
    "number",
    "progress",
    "spinner",
    "combo",
    "image",
    "tabs",
    "tab",
    "collapsible",
    "option",
    "selected",
    "items",
    "value",
    "min",
    "max",
    "step",
    "decimals",
    "suffix",
    "src",
    "fit",
];

fn markup_rounds() -> usize {
    // Ten seeds share the rounds, so each gets as many as a lone one did.
    rounds() * 4
}

#[test]
fn the_markup_seeds_are_files_that_parse() {
    for seed in MARKUP_SEEDS {
        if let Err(error) = glassmere_markup::Markup::parse(seed) {
            panic!("{error} in the seed {seed:?}");
        }
    }
}

#[test]
fn the_markup_parser_never_panics() {
    never_panics_in(
        "markup",
        markup_rounds(),
        MARKUP_SEEDS,
        MARKUP_TOKENS,
        |text| {
            let _parsed = glassmere_markup::Markup::parse(text);
        },
    );
}

/// Shows `markup` with the values it brings, once.
fn show(markup: glassmere_markup::Markup) -> Harness<View> {
    Harness::app(Size::new(480.0, 640.0), View(markup))
}

struct View(glassmere_markup::Markup);

impl App for View {
    type Message = MarkupEvent;
    fn update(&mut self, _: MarkupEvent, _: &mut Effects<'_, MarkupEvent>) {}
    fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
        self.0.show(ui, self.0.defaults(), |event| event);
    }
}

/// A damaged file that still reads is shown, with the values it brings. A
/// debug build stops at a misuse, such as two elements with one key or a
/// slider without a range, and a release build reports it and goes on, so
/// only that build can tell a view that panics from one that was refused.
#[cfg(not(debug_assertions))]
#[test]
fn a_damaged_markup_file_that_still_reads_is_shown_without_panicking() {
    // A deep view needs more stack than a test thread has, and an overflow
    // ends the process without saying which input did it.
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(|| {
            never_panics_in(
                "markup view",
                markup_rounds() / 2,
                MARKUP_SEEDS,
                MARKUP_TOKENS,
                |text| {
                    if let Ok(markup) = glassmere_markup::Markup::parse(text) {
                        let _shown = show(markup);
                    }
                },
            );
        })
        .unwrap()
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
}

/// Found by the test above: `1 / 0` is infinite, which `decimals` read as
/// more digits than a number can write.
#[test]
fn a_number_whose_decimals_are_no_finite_count_is_shown() {
    for decimals in ["1 / 0", "-1 / 0", "0 / 0", "99999999999"] {
        let markup = glassmere_markup::Markup::parse(&format!(
            "data {{ size: 7 }}\ncolumn {{ number \"Size\" {{ bind: size; decimals: {decimals} }} }}"
        ))
        .unwrap();
        let shown = show(markup);
        let size = shown.context().node(shown.by_label("Size")).unwrap();
        assert!(
            size.value.is_some_and(|text| text.starts_with('7')),
            "{decimals}"
        );
    }
}

#[test]
fn the_svg_path_parser_never_panics() {
    let seeds = [
        "M4 12l5 5L20 6",
        "M10 10 20 10 l0 5,-5 0 z",
        "m1 1h2v3H0V0",
        "M0 0C0 4 4 4 4 0S8 -4 8 0Q10 4 12 0T16 0",
        "M2 2a10 10 0 1 1 20 0A1 1 0 011 1z",
    ];
    let tokens = [
        "M", "m", "L", "l", "H", "h", "V", "v", "C", "c", "S", "s", "Q", "q", "T", "t", "A", "a",
        "Z", "z", ",", "0", "1", "-1", ".5", "1e3", "01", "1.2.3",
    ];
    never_panics("SVG path", &seeds, &tokens, |data| {
        let _parsed = glassmere_scene::Path::from_svg_data(data);
    });
}

#[test]
fn the_dock_layout_parser_never_panics() {
    let seeds = [
        "dock v1\nmain {\n    split horizontal 0.25 {\n        tabs 0 \"files\" \"search\"\n        split vertical 0.7 {\n            tabs 1 \"editor\" \"preview\"\n            tabs 0 \"output\"\n        }\n    }\n}\nfloat 120 80 320 240 { tabs 0 \"inspector\" }\nwindow 1 640 480 { tabs 0 \"console\" }\n",
        "dock v1\n// a comment\nmain { tabs 0 \"a \\\" b\" }\n",
    ];
    let tokens = [
        "dock",
        "v1",
        "main",
        "float",
        "window",
        "split",
        "horizontal",
        "vertical",
        "tabs",
        "{",
        "}",
        "\"",
        "\\",
        "\\u",
        "//",
        "/",
        "0",
        "0.5",
        "-1",
        "4294967296",
        "1e309",
    ];
    never_panics("dock layout", &seeds, &tokens, |text| {
        // What is read is written and read again as it is.
        if let Ok(layout) = glassmere_core::DockLayout::parse(text) {
            assert_eq!(
                glassmere_core::DockLayout::parse(&layout.to_text()).unwrap(),
                layout
            );
        }
    });
}

#[test]
fn the_markdown_reader_never_panics() {
    let seeds = [
        "# Title\n\n- a **bold** and *italic* item\n- `code` and ~~strike~~\n\n1. one\n2. <u>two</u>\n\n> [a link](https://e.test/a_(b)?c=)\n\n```\nfenced\n```\n",
        "### small\n\\# not a heading\n***both***\n`` a ` b ``\n",
    ];
    let tokens = [
        "#",
        "##",
        "###",
        "####",
        "-",
        "*",
        "**",
        "***",
        "~~",
        "`",
        "``",
        "```",
        "````",
        ">",
        "1.",
        "99999999999999999999.",
        "<u>",
        "</u>",
        "[",
        "](",
        ")",
        "\\",
        "\n",
        "\r\n",
        "  ",
    ];
    never_panics("Markdown", &seeds, &tokens, |text| {
        let written = glassmere_core::RichDocument::from_markdown(text).to_markdown();
        let _again = glassmere_core::RichDocument::from_markdown(&written).to_markdown();
    });
}

#[test]
fn the_number_and_hex_parsers_never_panic() {
    let seeds = [
        "1234.50",
        "-1,5",
        "\u{2212}12 kg",
        "1e3",
        "  42 ",
        ".5",
        "1,234.5",
        // Hex colours, typed into the colour picker and the property grid.
        "#1a2B3c",
        "fff",
        "#12345678",
    ];
    let tokens = [
        ",", ".", "-", "\u{2212}", "+", "e", "E", "kg", "%", " ", "\u{a0}", "\u{202f}", "'", "0",
        "1e309", "NaN", "inf", "#",
    ];
    let options = glassmere_core::NumberOptions::default().suffix("kg");
    let context = glassmere_core::Context::new();
    never_panics("number", &seeds, &tokens, |text| {
        let _parsed = (options.parse(text), options.parse_in(&context, text));
        let _colour = glassmere_core::kernel::parse_hex(text, true, 255);
    });
}
