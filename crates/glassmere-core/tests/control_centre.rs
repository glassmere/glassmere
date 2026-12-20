//! A control whose box is taller than its line centres the line across it, as
//! the label of a button, a combo box, a tab or a menu button does, and the
//! text of a single-line field with the caret, selection and hit test that go
//! with it. `align_content` overrides that; text (a label, a link) and a text
//! area stay at the top.

use glassmere_core::{
    Action, Align, Button, ComboBox, Context, Event, Justify, Length, MenuItem, MonospaceMeasurer,
    NodeId, Style, Tab, TabStyle, TextEdit, TextInput, Ui,
};
use glassmere_scene::{Color, Primitive, Rect, Size};

/// A line at the default font size, which `MonospaceMeasurer` makes 1.4 times
/// as tall.
const LINE: f32 = 22.4;
const ROOT: Size = Size::new(600.0, 600.0);

fn tall(align_content: Option<Justify>) -> Style {
    Style {
        width: Length::Px(200.0),
        height: Length::Px(80.0),
        align_content,
        ..Style::default()
    }
}

fn frame(context: &mut Context, view: impl FnOnce(&mut Ui<'_, ()>)) {
    context.run(ROOT, &mut MonospaceMeasurer, view);
}

fn drawn(context: &Context, label: &str) -> Rect {
    context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Text { rect, text, .. } | Primitive::StyledText { rect, text, .. }
                if text == label =>
            {
                Some(*rect)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no text {label:?} in the scene"))
}

fn near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.01,
        "{actual} is not {expected}"
    );
}

/// How far below the top of `bounds` a line of text is drawn.
fn drop(context: &Context, label: &str, bounds: Rect) -> f32 {
    drawn(context, label).y - bounds.y
}

fn bounds(context: &Context, path: &[&str]) -> Rect {
    context.node(context.find(path).unwrap()).unwrap().bounds
}

#[test]
fn a_button_centres_its_label_unless_align_content_says_otherwise() {
    let spare = 80.0 - LINE;
    for (align, expected) in [
        (None, spare / 2.0),
        (Some(Justify::Center), spare / 2.0),
        (Some(Justify::Start), 0.0),
        (Some(Justify::End), spare),
    ] {
        let mut context = Context::new();
        frame(&mut context, |ui| {
            ui.keyed("b", |ui| {
                ui.button(Button::new("OK").style(tall(align)));
            });
        });
        let button = bounds(&context, &["b"]);
        near(drop(&context, "OK", button), expected);
    }
}

#[test]
fn a_combo_box_a_menu_button_and_a_tab_centre_their_text_too() {
    let mut context = Context::new();
    let items = [MenuItem::new("One")];
    frame(&mut context, |ui| {
        ui.keyed("combo", |ui| {
            ui.combo_box(ComboBox::new("c").style(tall(None)), 0, &["Pick"], |_| ());
        });
        ui.keyed("menu", |ui| {
            ui.menu_with(
                glassmere_core::MenuButton::new("File").style(tall(None)),
                &items,
                |_| (),
            );
        });
        ui.keyed("tabs", |ui| {
            let style = TabStyle::new(tall(None), tall(None));
            ui.tabs_styled(0, &[Tab::new("One")], &style, |_| (), |_, _| ());
        });
    });
    for (path, label) in [
        (&["combo"][..], "Pick  ▾"),
        (&["menu"][..], "File  ▾"),
        (&["tabs", "$strip", "0"][..], "One"),
    ] {
        let node = bounds(&context, path);
        near(drop(&context, label, node), (node.height - LINE) / 2.0);
    }
}

#[test]
fn a_toggle_with_a_style_of_its_own_centres_its_text() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.keyed("check", |ui| {
            ui.checkbox_shown("Agree", "Agree", false, Some(tall(None)));
        });
    });
    let node = bounds(&context, &["check"]);
    near(drop(&context, "Agree", node), (80.0 - LINE) / 2.0);
}

#[test]
fn a_label_and_a_link_stay_at_the_top() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.keyed("label", |ui| {
            ui.label(glassmere_core::Label::new("Text").style(tall(None)));
        });
        ui.keyed("link", |ui| {
            ui.link(glassmere_core::Link::new("Go").style(tall(None)));
        });
    });
    near(drop(&context, "Text", bounds(&context, &["label"])), 0.0);
    near(drop(&context, "Go", bounds(&context, &["link"])), 0.0);
}

#[test]
fn align_content_places_a_label_and_align_items_still_places_a_button() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.keyed("label", |ui| {
            ui.label(glassmere_core::Label::new("Text").style(tall(Some(Justify::End))));
        });
        ui.keyed("button", |ui| {
            ui.button(Button::new("OK").style(Style {
                align_items: Align::End,
                ..tall(None)
            }));
        });
    });
    let spare = 80.0 - LINE;
    near(drop(&context, "Text", bounds(&context, &["label"])), spare);
    near(drop(&context, "OK", bounds(&context, &["button"])), spare);
}

#[test]
fn a_box_as_tall_as_its_line_does_not_move_it_and_a_shorter_one_keeps_the_start() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.keyed("auto", |ui| {
            ui.button(Button::new("OK").style(Style::default()));
        });
        ui.keyed("short", |ui| {
            ui.button(Button::new("OK").style(Style {
                height: Length::Px(10.0),
                ..Style::default()
            }));
        });
        ui.keyed("field", |ui| {
            ui.text_input(
                TextInput::new("f").style(Style {
                    height: Length::Px(10.0),
                    ..Style::default()
                }),
                "text",
                |_| (),
            );
        });
    });
    let (auto, short, field) = (
        bounds(&context, &["auto"]),
        bounds(&context, &["short"]),
        bounds(&context, &["field"]),
    );
    near(auto.height, LINE);
    let tops: Vec<f32> = context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Text { rect, .. } | Primitive::StyledText { rect, .. } => Some(rect.y),
            _ => None,
        })
        .collect();
    assert_eq!(tops, [auto.y, short.y, field.y]);
}

/// A field 200 by 80 with 10 px of padding: 60 px of room for a 22.4 px line.
fn field_style(align_content: Option<Justify>) -> Style {
    Style {
        padding: 10.0,
        ..tall(align_content)
    }
}

fn field(context: &mut Context, align_content: Option<Justify>, placeholder: &str, value: &str) {
    frame(context, |ui| {
        ui.keyed("f", |ui| {
            ui.text_input(
                TextInput::new("f")
                    .style(field_style(align_content))
                    .placeholder(placeholder),
                value,
                |_| (),
            );
        });
    });
}

/// Where the line of the field inside `bounds` starts.
fn line_top(bounds: Rect, align_content: Option<Justify>) -> f32 {
    let spare = 60.0 - LINE;
    bounds.y
        + 10.0
        + match align_content {
            None | Some(Justify::Center) => spare / 2.0,
            Some(Justify::End) => spare,
            Some(_) => 0.0,
        }
}

fn focus(context: &mut Context, value: &str) -> NodeId {
    let id = context.find(&["f"]).unwrap();
    context.action(id, Action::Focus);
    field(context, None, "", value);
    id
}

fn quads(context: &Context, color: Color) -> Vec<Rect> {
    context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Quad {
                rect, color: fill, ..
            } if *fill == color => Some(*rect),
            _ => None,
        })
        .collect()
}

#[test]
fn a_single_line_field_centres_its_text_unless_align_content_says_otherwise() {
    for align in [
        None,
        Some(Justify::Center),
        Some(Justify::Start),
        Some(Justify::End),
    ] {
        let mut context = Context::new();
        field(&mut context, align, "", "text");
        let node = bounds(&context, &["f"]);
        near(drawn(&context, "text").y, line_top(node, align));
        // The placeholder is drawn where the text would be.
        let mut context = Context::new();
        field(&mut context, align, "hint", "");
        near(drawn(&context, "hint").y, line_top(node, align));
    }
}

#[test]
fn the_caret_the_selection_and_the_composition_follow_the_centred_line() {
    let mut context = Context::new();
    field(&mut context, None, "", "text");
    let node = bounds(&context, &["f"]);
    let top = line_top(node, None);
    let theme = context.theme().clone();
    let id = focus(&mut context, "text");
    // The caret is as tall as the line and starts where the line does.
    assert_eq!(context.focused(), Some(id));
    let caret = quads(&context, theme.text);
    assert!(
        caret
            .iter()
            .any(|rect| (rect.y - top).abs() < 0.01 && (rect.height - LINE).abs() < 0.01),
        "{caret:?}"
    );
    context.event(Event::Text(TextEdit::SelectAll));
    field(&mut context, None, "", "text");
    let selected = quads(&context, theme.highlight);
    assert_eq!(selected.len(), 1);
    near(selected[0].y, top);
    near(selected[0].height, LINE);
    context.event(Event::Text(TextEdit::Preedit {
        text: "x".into(),
        selection: None,
    }));
    field(&mut context, None, "", "text");
    let underline = quads(&context, theme.accent);
    assert!(
        underline
            .iter()
            .any(|rect| (rect.y - (top + LINE - 2.0)).abs() < 0.01),
        "{underline:?}"
    );
}

#[test]
fn the_ime_rectangle_and_the_accessible_line_are_where_the_text_is() {
    let mut context = Context::new();
    field(&mut context, None, "", "text");
    let node = bounds(&context, &["f"]);
    let top = line_top(node, None);
    let id = focus(&mut context, "text");
    let caret = context.ime_cursor_rect().unwrap();
    near(caret.y, top);
    near(caret.height, LINE);
    let lines = context.editor_text(id).unwrap().lines;
    near(lines[0].bounds.y, top);
}

#[test]
fn a_click_on_the_centred_line_places_the_caret_at_the_character() {
    let mut context = Context::new();
    field(&mut context, None, "", "text");
    let node = bounds(&context, &["f"]);
    let top = line_top(node, None);
    let id = context.find(&["f"]).unwrap();
    // 'text' is four cells of 9.6 px; the pointer is on the line, in the third, nearer its start.
    let point = glassmere_scene::Point {
        x: node.x + 10.0 + 2.25 * 9.6,
        y: top + LINE / 2.0,
    };
    context.event(Event::pointer_moved(point));
    context.event(Event::pointer_down());
    context.event(Event::pointer_up());
    let selection = context.node(id).unwrap().text_selection.unwrap();
    assert_eq!((selection.anchor, selection.cursor), (2, 2));
}

#[cfg(feature = "std")]
#[test]
fn a_text_area_keeps_its_text_at_the_top() {
    let document = glassmere_core::TextDocument::from_text("one");
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.keyed("area", |ui| {
            ui.text_area(
                &document,
                glassmere_core::CodeEditorOptions {
                    style: Style::default()
                        .width(Length::Px(200.0))
                        .height(Length::Px(200.0))
                        .padding(10.0),
                    ..glassmere_core::CodeEditorOptions::default()
                },
                |_| (),
            );
        });
    });
    let id = context.find(&["area"]).unwrap();
    let lines = context.editor_text(id).unwrap().lines;
    near(lines[0].bounds.y, bounds(&context, &["area"]).y + 10.0);
}

#[test]
fn baseline_alignment_follows_where_a_centred_label_is_drawn() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.keyed("row", |ui| {
            ui.row(Style::default().align_items(Align::Baseline), |ui| {
                ui.keyed("button", |ui| {
                    ui.button(Button::new("OK").style(tall(None)));
                });
                ui.keyed("label", |ui| ui.label("Name"));
            });
        });
    });
    near(drawn(&context, "OK").y, drawn(&context, "Name").y);
}
