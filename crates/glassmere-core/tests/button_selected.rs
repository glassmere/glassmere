//! `Button::selected`: a button that stays on or off says which it is to
//! assistive technology, and shows it unless it has a style of its own.
mod support;

use glassmere_core::app::Action;
use glassmere_core::{
    Block, BlockKind, Button, Command, Context, Length, NodeSnapshot, Paint, RichDocument,
    RichEditorOptions, Role, Style, Theme, Ui,
};
use glassmere_scene::{Color, Primitive, Size};
use support::{Driven, act, center, click};

const ROOT: Size = Size::new(600.0, 300.0);

type Msg = Action<bool>;

fn node(context: &Context, path: &[&str]) -> NodeSnapshot {
    context.node(context.find(path).unwrap()).unwrap()
}

/// The fill of the node at `path`.
fn fill(context: &Context, path: &[&str]) -> Color {
    let bounds = node(context, path).bounds;
    context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Quad { rect, color, .. } if *rect == bounds => Some(*color),
            _ => None,
        })
        .unwrap()
}

/// The ink `text` is drawn in.
fn ink(context: &Context, text: &str) -> Color {
    context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Text {
                text: drawn, color, ..
            } if &**drawn == text => Some(*color),
            _ => None,
        })
        .unwrap()
}

fn view(on: &bool, ui: &mut Ui<'_, Msg>) {
    let toggle = act(|on: &mut bool| *on = !*on);
    let wrap = Command::with_id("wrap", "Wrap", None);
    ui.keyed("plain", |ui| {
        ui.button(Button::new("Plain").selected(*on).on_click(toggle))
    });
    ui.keyed("content", |ui| {
        ui.button_with(Button::new("Content").selected(*on), |ui| {
            ui.label("Shown");
        });
    });
    ui.keyed("command", |ui| {
        ui.button(Button::new("").command(&wrap).selected(*on))
    });
    ui.keyed("checked", |ui| {
        ui.command_button(&wrap.clone().checked(*on), act(|_: &mut bool| ()))
    });
    ui.keyed("other", |ui| ui.button("Other"));
}

#[test]
fn a_button_says_whether_it_is_selected() {
    let mut driven = Driven::new(ROOT, false, view);
    let states = |driven: &Driven<bool>| {
        ["plain", "content", "command", "checked", "other"].map(|key| {
            let node = node(&driven.context, &[key]);
            assert_eq!(node.semantics.role, Role::Button, "{key}");
            (node.semantics.label, node.selected, node.checked)
        })
    };
    let expected = |on: bool| {
        [
            ("Plain".to_owned(), Some(on), None),
            ("Content".to_owned(), Some(on), None),
            ("Wrap".to_owned(), Some(on), None),
            // The command's own state, as a menu's check mark.
            ("Wrap".to_owned(), None, Some(on)),
            ("Other".to_owned(), None, None),
        ]
    };
    assert_eq!(states(&driven), expected(false));
    let plain = driven.context.find(&["plain"]);
    let at = center(&driven.context, &["plain"]);
    click(&mut driven.context, at);
    driven.frame();
    driven.frame();
    assert_eq!(states(&driven), expected(true));
    assert_eq!(driven.context.find(&["plain"]), plain, "the same button");
    assert_eq!(driven.context.focused(), plain, "which keeps the focus");
}

#[test]
fn a_selected_button_without_a_style_is_drawn_in_the_accent() {
    for theme in [
        Theme::dark(),
        Theme::light(),
        Theme::high_contrast(),
        Theme::high_contrast_light(),
    ] {
        let mut driven = Driven::new(ROOT, true, view);
        driven.context.set_theme(theme.clone());
        driven.frame();
        for (key, text) in [
            ("plain", "Plain"),
            ("content", "Shown"),
            ("command", "Wrap"),
            ("checked", "Wrap"),
        ] {
            assert_eq!(fill(&driven.context, &[key]), theme.accent, "{key}");
            let ink = ink(&driven.context, text);
            let ratio = ink.contrast_ratio(theme.accent);
            assert!(ratio >= 4.5, "{key} in {}: {ratio}", theme.name);
        }
        assert_eq!(fill(&driven.context, &["other"]), theme.control);
        *driven.state_mut() = false;
        driven.frame();
        for key in ["plain", "content", "command", "checked"] {
            assert_eq!(fill(&driven.context, &[key]), theme.control, "{key}");
        }
    }
}

/// As a check box keeps its tick.
#[test]
fn a_disabled_button_still_shows_that_it_is_selected() {
    for theme in [
        Theme::dark(),
        Theme::light(),
        Theme::high_contrast(),
        Theme::high_contrast_light(),
    ] {
        let mut driven = Driven::new(ROOT, (), |(), ui: &mut Ui<'_, Action<()>>| {
            for (key, selected) in [("on", true), ("off", false)] {
                ui.keyed(key, |ui| {
                    ui.button(Button::new(key).selected(selected).enabled(false))
                });
            }
        });
        driven.context.set_theme(theme.clone());
        driven.frame();
        let on = fill(&driven.context, &["on"]);
        let off = fill(&driven.context, &["off"]);
        assert_eq!(off, theme.control_disabled);
        assert!(on.contrast_ratio(off) >= 2.0, "{}: {on:?}", theme.name);
        // The name is as easy to read on one as on the other.
        let ratio = |fill: Color, text| ink(&driven.context, text).contrast_ratio(fill);
        assert_eq!(ratio(on, "on"), ratio(off, "off"), "{}", theme.name);
    }
}

#[test]
fn a_style_of_its_own_is_used_as_it_is() {
    let own = Color(10, 20, 30, 255);
    let driven = Driven::new(ROOT, (), move |(), ui: &mut Ui<'_, Action<()>>| {
        ui.keyed("own", |ui| {
            ui.button(
                Button::new("Own")
                    .selected(true)
                    .style(Style::button().background(own)),
            )
        });
    });
    assert_eq!(fill(&driven.context, &["own"]), own);
    assert_eq!(node(&driven.context, &["own"]).selected, Some(true));
}

/// The state was only a colour, and the names were what the buttons show:
/// "B", "<>" and "•".
#[test]
fn the_rich_editors_toolbar_buttons_have_names_and_say_whether_they_are_on() {
    let document = RichDocument::from_blocks(vec![Block::new(BlockKind::Heading(2), "Title")]);
    let driven = Driven::new(ROOT, document, |document, ui: &mut Ui<'_, _>| {
        let options = RichEditorOptions {
            toolbar: true,
            style: Style::default().height(Length::Px(200.0)),
            ..RichEditorOptions::default()
        };
        ui.keyed("editor", |ui| {
            ui.rich_editor(document, options, |_| act(|_: &mut RichDocument| ()))
        });
    });
    let toolbar = driven.context.find(&["editor", "$toolbar"]).unwrap();
    let buttons: Vec<_> = driven
        .context
        .snapshots()
        .into_iter()
        .filter(|node| node.parent == Some(toolbar) && node.semantics.role == Role::Button)
        .collect();
    let bold = glassmere_core::Shortcut::primary('b').describe();
    assert_eq!(buttons.len(), 12);
    assert_eq!(buttons[0].semantics.label, format!("Bold ({bold})"));
    assert_eq!(buttons[8].semantics.label, "Bulleted list");
    for button in buttons {
        let on = button.semantics.label == "Heading 2";
        assert_eq!(button.selected, Some(on), "{}", button.semantics.label);
        assert_eq!(
            Some(&button.semantics.label),
            button.description.as_ref(),
            "what the tooltip says"
        );
    }
}

/// Half way to the theme's disabled fill, as opaque as it was.
fn faded(own: Color, theme: &Theme) -> Color {
    let half = |a: u8, b: u8| ((f32::from(a) + f32::from(b)) / 2.0).round() as u8;
    let to = theme.control_disabled;
    Color(
        half(own.0, to.0),
        half(own.1, to.1),
        half(own.2, to.2),
        own.3,
    )
}

#[test]
fn a_disabled_button_keeps_a_background_of_its_own() {
    for theme in [
        Theme::dark(),
        Theme::light(),
        Theme::high_contrast(),
        Theme::high_contrast_light(),
    ] {
        let accent = theme.accent;
        let glass = Color(220, 38, 38, 120);
        let old = theme.control_disabled;
        let mut driven = Driven::new(ROOT, (), move |(), ui: &mut Ui<'_, Action<()>>| {
            for (key, style) in [
                ("accent", Style::button().background(accent)),
                ("glass", Style::button().background(glass)),
                ("clear", Style::button().background(Color::TRANSPARENT)),
                ("plain", Style::button()),
                (
                    "old",
                    Style::button()
                        .background(accent)
                        .on_disabled(Paint::background(old)),
                ),
            ] {
                ui.keyed(key, |ui| {
                    ui.button(Button::new(key).style(style).enabled(false))
                });
            }
        });
        driven.context.set_theme(theme.clone());
        driven.frame();
        let context = &driven.context;
        let name = &theme.name;
        assert_eq!(fill(context, &["accent"]), faded(accent, &theme), "{name}");
        assert_eq!(fill(context, &["glass"]), faded(glass, &theme), "{name}");
        // A transparent button stays transparent: nothing is filled.
        let clear = node(context, &["clear"]).bounds;
        assert!(
            !context.scene().primitives.iter().any(
                |primitive| matches!(primitive, Primitive::Quad { rect, .. } if *rect == clear)
            ),
            "{name}"
        );
        assert_eq!(ink(context, "clear"), theme.text_disabled, "{name}");
        assert_eq!(fill(context, &["plain"]), old, "{name}");
        assert_eq!(ink(context, "plain"), theme.text_disabled, "{name}");
        assert_eq!(fill(context, &["old"]), old, "{name}");
        assert_eq!(ink(context, "old"), theme.text_disabled, "{name}");
        // The name can still be read on the faded accent.
        let ratio = ink(context, "accent").contrast_ratio(fill(context, &["accent"]));
        assert!(ratio >= 3.0, "{name}: {ratio:.2}:1");
    }
}
