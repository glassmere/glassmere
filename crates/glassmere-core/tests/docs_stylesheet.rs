//! Pins the stylesheet syntax that `docs/styling.md` shows in its property table.
use glassmere_core::{Style, StyleSheet};
use glassmere_scene::Color;

fn set(name: &str, value: &str) -> Result<Style, String> {
    let mut style = Style::default();
    style
        .set_property(name, value)
        .map(|()| style)
        .map_err(|error| error.to_string())
}

#[test]
fn a_shadow_is_offset_blur_then_an_optional_spread_then_the_colour_then_an_optional_inset() {
    let shadow = *set("shadow", "1 2 3 4 #00000080 inset")
        .unwrap()
        .shadow
        .unwrap();
    assert_eq!(shadow.offset, (1.0, 2.0));
    // The blur is CSS's radius, twice the standard deviation `blur` holds.
    assert_eq!((shadow.blur, shadow.spread, shadow.inset), (1.5, 4.0, true));
    assert_eq!(shadow.color, Color(0, 0, 0, 128));
    let plain = *set("shadow", "0 4 12 #000000").unwrap().shadow.unwrap();
    assert_eq!((plain.spread, plain.inset), (0.0, false));
    assert!(
        set("shadow", "0 4 12 #00000080 2").is_err(),
        "the colour is not first"
    );
    assert!(set("shadow", "none").unwrap().shadow.is_none());
}

#[test]
fn a_gradient_takes_two_or_more_colours_and_a_radial_one_starts_with_the_word() {
    let linear = *set("gradient", "0 0 1 1 #ffffff #000000 #ff0000")
        .unwrap()
        .gradient
        .unwrap();
    assert!(!linear.radial);
    assert_eq!(linear.stops.len(), 3);
    assert_eq!(linear.stops[1].at, 0.5);
    let radial = *set("gradient", "radial 0.5 0.5 1 0.5 #ffffff #000000")
        .unwrap()
        .gradient
        .unwrap();
    assert!(radial.radial);
    assert!(set("gradient", "0 0 1 1 #ffffff").is_err());
}

#[test]
fn padding_and_margin_take_one_to_four_numbers_and_area_takes_lines_or_a_name() {
    for value in ["4", "4 8", "1 2 3", "1 2 3 4"] {
        assert!(set("padding", value).is_ok(), "{value}");
        assert!(set("margin", value).is_ok(), "{value}");
    }
    assert!(set("padding", "1 2 3 4 5").is_err());
    assert!(set("margin", "0 auto").unwrap().margin_auto.left);
    for value in ["2 1", "1 1 2 3", "auto 1", "1 auto 2 1", "body"] {
        assert!(set("area", value).is_ok(), "{value}");
    }
    assert!(
        set("area", "auto").is_err(),
        "`auto` stands for one line, not the whole area"
    );
}

#[test]
fn tracks_repeat_by_count_or_to_fill_and_do_not_nest() {
    let columns =
        "120 50% 1fr auto minmax(100, 1fr) repeat(3, 1fr) repeat(auto-fill, minmax(120, 1fr))";
    assert_eq!(set("columns", columns).unwrap().columns.len(), 7);
    assert!(set("columns", "repeat(auto-fit, 100)").is_ok());
    assert!(set("columns", "repeat(2, repeat(2, 1fr))").is_err());
}

// A background image is read from a file, so it needs `std`.
#[cfg(not(feature = "std"))]
#[test]
fn without_std_a_background_image_is_a_stylesheet_error_not_a_silent_omission() {
    let error = StyleSheet::parse("class panel {\n  background-image: url(panel.png)\n}")
        .expect_err("a stylesheet that names an image cannot load one without std");
    assert_eq!(error.line, 2);
    assert!(error.message.contains("`std` feature"), "{}", error.message);
}

#[cfg(feature = "std")]
#[test]
fn the_image_properties_need_an_image_before_them_and_a_state_cannot_set_it() {
    assert!(set("background-fit", "contain").is_err());
    assert!(set("background-slice", "4").is_err());
    assert!(set("background-tint", "foreground").is_err());
    let sheet = StyleSheet::parse(
        "class panel {\n  background-image: url(panel.png)\n  background-slice: 4 8\n  background-tint: foreground\n}",
    )
    .unwrap();
    let image = sheet
        .class("panel")
        .unwrap()
        .background_image
        .clone()
        .unwrap();
    assert_eq!(image.slice, Some([4.0, 8.0, 4.0, 8.0]));
    assert!(set("hover.background-image", "url(a.png)").is_err());
}

#[test]
fn a_state_sets_only_the_properties_of_a_paint() {
    for property in [
        "background",
        "foreground",
        "radius",
        "opacity",
        "translate",
        "scale",
        "rotate",
    ] {
        let value = if property == "background" || property == "foreground" {
            "#000000"
        } else {
            "1"
        };
        let value = if property == "translate" {
            "1 2"
        } else {
            value
        };
        for state in ["hover", "pressed", "focused", "disabled"] {
            assert!(
                set(&format!("{state}.{property}"), value).is_ok(),
                "{state}.{property}"
            );
        }
    }
    for property in ["padding", "shadow", "transition"] {
        assert!(
            set(&format!("hover.{property}"), "1").is_err(),
            "{property}"
        );
    }
}

#[test]
fn the_variable_rules_of_the_page_hold() {
    assert!(StyleSheet::parse("--a: 1; --b: 2\nclass x { padding: var(--a) }").is_ok());
    assert!(StyleSheet::parse("class x { padding: var(--a) }").is_err());
    assert!(StyleSheet::parse("class x { padding: var(--a, 4) }").is_ok());
    assert!(StyleSheet::parse("--b: 3\nclass x { padding: var(--a, var(--b)) }").is_ok());
    assert!(StyleSheet::parse("--a: var(--a)").is_err());
    assert!(StyleSheet::parse("--size: wide\nclass x { radius: 1 }").is_ok());
    assert!(StyleSheet::parse("--size: wide\nclass x { padding: var(--size) }").is_err());
    assert!(StyleSheet::parse("--brand: #1a9c8f\ntoken accent var(--brand)").is_ok());
    assert!(StyleSheet::parse("class x { font-family: \"var(--x)\" }").is_ok());
    assert!(
        StyleSheet::parse("class x { --a: 3 }").is_err(),
        "variables live outside classes"
    );
}

#[test]
fn nested_blocks_flatten_in_the_order_written_and_a_copy_does_not_inherit_them() {
    let sheet = StyleSheet::parse(
        "class card {\n  background: #111111\n  &.s { background: #222222 }\n  padding: 5\n  hover.background: #aaaaaa\n  &:hover { background: #bbbbbb }\n  hover.background: #cccccc\n}\nclass k extends card { padding: 1 }",
    )
    .unwrap();
    let card = sheet.class("card").unwrap();
    assert_eq!(
        card.states.as_ref().unwrap().hover.background,
        Some(Color(204, 204, 204, 255))
    );
    let variant = sheet.class("card.s").unwrap();
    assert_eq!(variant.background, Some(Color(34, 34, 34, 255)));
    assert_eq!(
        variant.padding, 5.0,
        "it starts from the finished parent, lines after it included"
    );
    assert!(sheet.class("k.s").is_none(), "an extending class is a copy");
    // A second block of the name replaces the first; it does not add to it.
    let twice = StyleSheet::parse(
        "class card {\n  &.a { padding: 1\n background: #123456 }\n  &.a { padding: 2 }\n}",
    )
    .unwrap();
    let a = twice.class("card.a").unwrap();
    assert_eq!((a.padding, a.background), (2.0, None));
}

/// The names the parser's property groups match on: the quoted names at the
/// start of an arm of `apply_size` to `apply_text_layout`. It stops the test
/// when it cannot be sure of having read them all: a group outside that range,
/// or an arm that it does not understand.
fn parser_keys() -> Vec<String> {
    let source = include_str!("../src/stylesheet.rs");
    let from = source.find("fn apply_size").expect("apply_size");
    let to = source
        .find("fn apply_text_layout")
        .expect("apply_text_layout");
    let to = to + source[to..].find("\n}").expect("end of apply_text_layout");
    for (at, _) in source.match_indices("key: &str, value: &str) -> Result<bool, String>") {
        assert!(
            (from..to).contains(&at),
            "a property group at byte {at} of stylesheet.rs is not between `apply_size` and \
             `apply_text_layout`, where this test reads the names"
        );
    }
    let mut keys = Vec::new();
    for line in source[from..to].lines() {
        let Some(arm) = line.strip_prefix("        ") else {
            continue;
        };
        let arm = arm.strip_prefix("| ").unwrap_or(arm);
        let names = arm.split(" =>").next().unwrap_or(arm);
        let parts: Vec<&str> = names.split(" | ").collect();
        if parts.iter().all(|part| {
            part.strip_prefix('"')
                .and_then(|part| part.strip_suffix('"'))
                .is_some_and(|name| !name.is_empty() && !name.contains('"'))
        }) {
            keys.extend(parts.iter().map(|part| part.trim_matches('"').to_owned()));
        } else {
            assert!(
                !arm.starts_with('"'),
                "an arm of a property group is not understood by this test: {line}"
            );
        }
    }
    keys.sort();
    keys.dedup();
    keys
}

#[test]
fn the_public_stylesheet_reference_lists_every_property_the_parser_accepts() {
    let source = include_str!("../src/stylesheet.rs");
    let from = source
        .find("/// A parsed stylesheet")
        .expect("StyleSheet doc");
    let to = source[from..]
        .find("pub struct StyleSheet")
        .expect("StyleSheet");
    let reference = &source[from..from + to];
    let keys = parser_keys();
    assert!(keys.len() >= 85, "the scan found only {} names", keys.len());
    for key in &keys {
        assert!(Style::is_property(key), "`{key}` is not a property");
        // `enter-` and `exit-` are written once, as a prefix.
        let name = key
            .strip_prefix("enter-")
            .or_else(|| key.strip_prefix("exit-"))
            .unwrap_or(key);
        assert!(
            reference.contains(&format!("`{name}`")) || reference.contains(&format!("`{name} ")),
            "`{key}` is not in the StyleSheet reference"
        );
    }
    assert!(reference.contains("`enter-`") && reference.contains("`exit-`"));
}
