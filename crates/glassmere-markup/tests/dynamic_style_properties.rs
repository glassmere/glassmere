//! A style property written with `{...}` is checked like a fixed one: its name
//! when the file is read, and its value, which is only known then, when the
//! view is shown, where a value the style refuses is reported through
//! `Context::style_warnings`.
use glassmere_core::{App, Effects, Ui};
use glassmere_markup::{Markup, MarkupEvent, Values};
use glassmere_scene::Size;
use glassmere_testing::Harness;

struct View {
    markup: Markup,
    values: Values,
}

impl App for View {
    type Message = MarkupEvent;
    fn update(&mut self, event: MarkupEvent, _: &mut Effects<'_, MarkupEvent>) {
        self.values.apply(&event);
    }
    fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
        self.markup.show(ui, &self.values, |event| event);
    }
}

fn show(source: &str) -> Harness<View> {
    let markup = Markup::parse(source).unwrap_or_else(|error| panic!("{source}: {error}"));
    Harness::app(
        Size::new(800.0, 600.0),
        View {
            values: markup.defaults().clone(),
            markup,
        },
    )
}

/// A file with `property` on line 2, and the data it can read.
fn wrap(data: &str, property: &str) -> String {
    format!("data {{ {data} }}\ncolumn {{ box {{ {property} }} }}")
}

#[test]
fn an_unknown_dynamic_style_property_is_a_parse_error_like_a_fixed_one() {
    let fixed = Markup::parse(&wrap("", "backgrund: red")).unwrap_err();
    assert!(fixed.message.contains("unknown property"), "{fixed}");
    for property in [
        "backgrund: {accent}",
        "hover.backgrund: {accent}",
        "sparkle.background: {accent}",
        "no-such-property: {accent}",
    ] {
        let error = Markup::parse(&wrap("accent: \"#12ab34\"", property)).unwrap_err();
        assert_eq!(error.line, 2, "{property}");
        assert!(
            error.message.contains("unknown property"),
            "{property}: {error}"
        );
    }
}

#[test]
fn a_known_dynamic_style_property_parses_and_applies() {
    for property in [
        "background: {accent}",
        "hover.background: {accent}",
        "pressed.opacity: {opacity}",
        "padding: {opacity}",
        "font-size: {opacity}",
    ] {
        Markup::parse(&wrap("accent: \"#12ab34\", opacity: 1", property)).expect(property);
    }
    let harness = show(&wrap("accent: \"#12ab34\"", "background: {accent}"));
    assert!(harness.snapshot_scene().contains("#12ab34"));
    assert!(harness.context().style_warnings().is_empty());
}

/// What a button shows with `property`, the pointer over it or not: the
/// drawing and the layout.
fn drawn(data: &str, property: &str, hover: bool) -> (String, String) {
    let mut harness = show(&format!(
        "data {{ {data} }}\ncolumn {{ button \"x\" {{ {property} }} }}"
    ));
    assert!(harness.context().style_warnings().is_empty(), "{property}");
    if hover {
        let label = harness.by_label("x");
        harness.hover(label);
    }
    (harness.snapshot_scene(), harness.snapshot_layout())
}

#[test]
fn a_dynamic_style_property_does_what_the_fixed_one_does() {
    // The property, the value it reads and the same value written out.
    for (property, data, fixed, hover) in [
        ("background", "\"#12ab34\"", "#12ab34", false),
        ("hover.background", "\"#12ab34\"", "#12ab34", true),
        ("padding", "7", "7", false),
        ("font-size", "30", "30", false),
        ("opacity", "0.5", "0.5", false),
        ("radius", "9", "9", false),
        ("border", "\"3 #12ab34\"", "3 #12ab34", false),
    ] {
        let plain = drawn("", "", hover);
        let written = drawn("", &format!("{property}: {fixed}"), hover);
        let read = drawn(&format!("v: {data}"), &format!("{property}: {{v}}"), hover);
        assert_ne!(written, plain, "{property} has an effect to compare");
        assert_eq!(read, written, "{property}");
    }
}

#[test]
fn a_dynamic_value_the_style_refuses_is_reported_with_its_line() {
    let cases = [
        (
            "w: \"abc\"",
            "width: {w}",
            "markup line 2: `width`: invalid number `abc`",
        ),
        (
            "c: \"nocolour\"",
            "background: {c}",
            "markup line 2: `background`: color `nocolour` must be #rrggbb or #rrggbbaa",
        ),
        // `{size}` is not set, so the value is `px`.
        (
            "",
            "padding: {size}px",
            "markup line 2: `padding`: invalid number `px`",
        ),
    ];
    for (data, property, warning) in cases {
        let harness = show(&wrap(data, property));
        assert_eq!(harness.context().style_warnings(), [warning], "{property}");
    }
}

#[test]
fn an_image_fit_that_names_nothing_is_reported() {
    let harness = show("column { image \"logo\" { src: \"missing.png\"; fit: covr } }");
    let warnings = harness.context().style_warnings();
    assert!(
        warnings.iter().any(|warning| warning.contains("`covr`")),
        "{warnings:?}"
    );
    let harness = show("column { image \"logo\" { src: \"missing.png\"; fit: contain } }");
    assert!(harness.context().style_warnings().is_empty());
}
