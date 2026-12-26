//! `Ui::button_with`: a button that shows what a closure declares. It is one
//! target to the pointer, the keyboard and assistive technology, lays its
//! content out as a row by its own style, and draws it in its own colours.
mod support;

use glassmere_core::app::Action;
use glassmere_core::{
    Button, Command, Context, Edges, Event, Justify, Key, Label, Length, PopoverOptions, Role,
    Shortcut, Style, Theme, Ui,
};
use glassmere_scene::{Color, Point, Primitive, Rect, Size};
use support::{Driven, act, bounds, center, click, key, misuse_reported};

const ROOT: Size = Size::new(500.0, 300.0);

type Msg = Action<Page>;

#[derive(Default)]
struct Page {
    fired: Vec<&'static str>,
    content: bool,
    open: bool,
}

/// An "Edit" button whose content is a label and a second label, the
/// stand-in for a key cap.
fn edit(ui: &mut Ui<'_, Msg>, style: Style, enabled: bool) {
    ui.keyed("edit", |ui| {
        ui.button_with(
            Button::new("Edit")
                .style(style)
                .enabled(enabled)
                .on_click(act(|page: &mut Page| page.fired.push("edit"))),
            |ui| {
                ui.keyed("name", |ui| ui.label("Edit"));
                ui.keyed("cap", |ui| ui.label("F2"));
            },
        );
    });
}

fn driven(style: Style, enabled: bool) -> Driven<Page> {
    Driven::new(ROOT, Page::default(), move |_, ui| {
        edit(ui, style.clone(), enabled);
    })
}

fn rect(driven: &Driven<Page>, path: &[&str]) -> Rect {
    bounds(&driven.context, path)
}

/// The colour the scene draws `text` in.
fn ink(context: &Context, text: &str) -> Color {
    context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Text {
                text: drawn, color, ..
            }
            | Primitive::StyledText {
                text: drawn, color, ..
            } if drawn == text => Some(*color),
            _ => None,
        })
        .unwrap_or_else(|| panic!("the scene draws no {text:?}"))
}

#[test]
fn the_content_is_inside_the_padding_and_border_of_each_side() {
    let style = Style {
        padding_sides: Some(Edges::new(1.0, 20.0, 2.0, 10.0)),
        border_sides: Some(Edges::new(0.0, 0.0, 3.0, 0.0)),
        border_color: Some(Color(1, 2, 3, 255)),
        ..Style::button()
    };
    let driven = driven(style, true);
    let (button, name, cap) = (
        rect(&driven, &["edit"]),
        rect(&driven, &["edit", "name"]),
        rect(&driven, &["edit", "cap"]),
    );
    assert_eq!((name.x - button.x, name.y - button.y), (10.0, 1.0));
    assert_eq!(button.width - (cap.x + cap.width - button.x), 20.0);
    assert_eq!(button.height, 1.0 + name.height + 2.0 + 3.0);
    let underline =
        driven
            .context
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::Quad { rect, color, .. } if *color == Color(1, 2, 3, 255) => Some(*rect),
                _ => None,
            });
    let bottom = Rect {
        y: button.y + button.height - 3.0,
        height: 3.0,
        ..button
    };
    assert_eq!(underline, Some(bottom));
}

#[test]
fn a_wide_button_justifies_its_content_and_centres_it_across() {
    let style = Style {
        width: Length::Px(300.0),
        justify_content: Justify::SpaceBetween,
        ..Style::button()
    };
    let mut driven = Driven::new(ROOT, Page::default(), move |_, ui| {
        ui.keyed("edit", |ui| {
            ui.button_with(Button::new("Search").style(style.clone()), |ui| {
                ui.keyed("name", |ui| ui.label("Search"));
                // Taller than the label.
                ui.keyed("cap", |ui| {
                    ui.container(Style::default().height(Length::Px(30.0)), |ui| {
                        ui.label("Ctrl K");
                    });
                });
            });
        });
    });
    driven.frame();
    let (button, name, cap) = (
        rect(&driven, &["edit"]),
        rect(&driven, &["edit", "name"]),
        rect(&driven, &["edit", "cap"]),
    );
    assert_eq!(button.width, 300.0);
    assert_eq!(name.x, button.x + 12.0);
    assert_eq!(
        cap.x + cap.width,
        button.x + button.width - 12.0,
        "at the far end"
    );
    assert_eq!(
        name.y + name.height / 2.0,
        cap.y + cap.height / 2.0,
        "centred across the row"
    );
}

#[test]
fn a_press_on_the_content_is_a_press_on_the_button() {
    let mut driven = driven(Style::button(), true);
    let button = driven.context.find(&["edit"]).unwrap();
    for part in ["name", "cap"] {
        let at = center(&driven.context, &["edit", part]);
        driven.context.event(Event::pointer_moved(at));
        driven.frame();
        assert_eq!(driven.context.hovered(), Some(button), "hover over {part}");
        click(&mut driven.context, at);
        driven.frame();
    }
    assert_eq!(driven.state().fired, ["edit", "edit"]);
    // The padding is the button too.
    let edge = rect(&driven, &["edit"]);
    click(
        &mut driven.context,
        Point {
            x: edge.x + 2.0,
            y: edge.y + 2.0,
        },
    );
    driven.frame();
    assert_eq!(driven.state().fired.len(), 3);
}

#[test]
fn the_keyboard_focuses_and_activates_the_button_and_nothing_inside_it() {
    let mut driven = driven(Style::button(), true);
    key(&mut driven.context, Key::Tab);
    driven.frame();
    assert_eq!(driven.context.focused(), driven.context.find(&["edit"]));
    key(&mut driven.context, Key::Enter);
    driven.frame();
    assert_eq!(driven.state().fired, ["edit"]);
    // One Tab stop only.
    key(&mut driven.context, Key::Tab);
    driven.frame();
    assert_ne!(
        driven.context.focused(),
        driven.context.find(&["edit", "name"])
    );
    assert_ne!(
        driven.context.focused(),
        driven.context.find(&["edit", "cap"])
    );
}

#[test]
fn assistive_technology_and_tests_see_one_named_button() {
    let driven = driven(Style::button(), true);
    let nodes = driven.context.snapshots();
    let named: Vec<_> = nodes
        .iter()
        .filter(|node| node.semantics.label == "Edit" || node.semantics.label == "F2")
        .collect();
    assert_eq!(named.len(), 1, "{named:?}");
    assert_eq!(named[0].semantics.role, Role::Button);
    assert!(named[0].semantics.focusable);
    assert!(
        named[0].children.is_empty(),
        "its content is presentational"
    );
    let button = driven.context.find(&["edit"]).unwrap();
    assert!(nodes.iter().all(|node| node.parent != Some(button)));
}

/// A popover or popup anchored to the button is not part of what it holds.
#[test]
fn a_popover_anchored_to_a_button_with_content_is_reported_beside_it() {
    let mut context = Context::new();
    context.run(
        ROOT,
        &mut glassmere_core::MonospaceMeasurer,
        |ui: &mut Ui<'_>| {
            ui.button_with(Button::new("Edit"), |ui| {
                ui.label("Edit");
                ui.label("F2");
            });
            ui.popover(
                true,
                PopoverOptions::default(),
                |_| (),
                |ui| {
                    ui.label("Inside");
                },
            );
        },
    );
    let nodes = context.snapshots();
    let button = nodes
        .iter()
        .find(|node| node.semantics.role == Role::Button)
        .unwrap();
    assert_eq!(button.children.len(), 1, "{button:?}");
    let popover = context.node(button.children[0]).unwrap();
    assert!(
        nodes.iter().any(|node| node.semantics.label == "Inside"),
        "what the popover holds is reported"
    );
    assert!(
        popover
            .children
            .iter()
            .all(|id| nodes.iter().any(|n| n.id == *id))
    );
    assert_eq!(
        nodes.iter().filter(|n| n.semantics.label == "F2").count(),
        0
    );
}

#[test]
fn a_command_names_the_button_and_gives_it_its_shortcut_with_content() {
    let save = Command::with_id("save", "Save", Some(Shortcut::primary('s')));
    let mut driven = Driven::new(ROOT, Page::default(), move |_, ui: &mut Ui<'_, Msg>| {
        ui.keyed("save", |ui| {
            ui.button_with(
                Button::new("")
                    .command(&save)
                    .on_click(act(|page: &mut Page| page.fired.push("save"))),
                |ui| {
                    ui.label("Save");
                    ui.label("Ctrl S");
                },
            );
        });
    });
    let nodes = driven.context.snapshots();
    let buttons: Vec<_> = nodes
        .iter()
        .filter(|n| n.semantics.role == Role::Button)
        .collect();
    assert_eq!(buttons.len(), 1);
    assert_eq!(buttons[0].semantics.label, "Save");
    assert_eq!(buttons[0].shortcut, Some(Shortcut::primary('s').describe()));
    assert!(
        driven
            .context
            .event(Event::Shortcut(Shortcut::primary('s')))
    );
    driven.frame();
    assert!(driven.context.event(Event::Command("save".into())));
    driven.frame();
    assert_eq!(driven.state().fired, ["save", "save"]);
}

#[test]
fn a_disabled_button_greys_its_content_and_ignores_a_click() {
    let mut driven = driven(Style::button(), false);
    let theme = Theme::dark();
    assert_eq!(ink(&driven.context, "Edit"), theme.text_disabled);
    assert_eq!(ink(&driven.context, "F2"), theme.text_disabled);
    let at = center(&driven.context, &["edit", "name"]);
    click(&mut driven.context, at);
    driven.frame();
    assert!(driven.state().fired.is_empty());
}

#[test]
fn the_content_takes_the_ink_the_button_is_shown_in_as_the_state_changes() {
    let theme = Theme::dark();
    let muted = Style {
        foreground: Some(theme.text_muted),
        ..Style::button()
    };
    let mut driven = driven(muted, true);
    assert_eq!(ink(&driven.context, "Edit"), theme.text_muted);
    // Muted ink is too faint on the hover fill: the button draws `text`, and
    // so does what it holds.
    let at = center(&driven.context, &["edit", "cap"]);
    driven.context.event(Event::pointer_moved(at));
    driven.frame();
    assert_eq!(ink(&driven.context, "Edit"), theme.text);
    assert_eq!(ink(&driven.context, "F2"), theme.text);
    driven.context.event(Event::PointerLeft);
    driven.frame();
    assert_eq!(ink(&driven.context, "Edit"), theme.text_muted);
}

#[test]
fn what_a_button_holds_keeps_the_ink_its_own_style_gives() {
    let theme = Theme::dark();
    let mut driven = Driven::new(ROOT, Page::default(), move |_, ui: &mut Ui<'_, Msg>| {
        ui.keyed("edit", |ui| {
            ui.button_with(
                Button::new("Edit").style(Style {
                    foreground: Some(theme.text_muted),
                    ..Style::button()
                }),
                |ui| {
                    ui.label(
                        glassmere_core::Label::new("Own")
                            .style(Style::default().foreground(Color::rgb(1, 2, 3))),
                    );
                },
            );
        });
    });
    let at = center(&driven.context, &["edit"]);
    driven.context.event(Event::pointer_moved(at));
    driven.frame();
    assert_eq!(ink(&driven.context, "Own"), Color::rgb(1, 2, 3));
}

#[test]
fn a_widget_that_takes_input_inside_a_button_is_a_misuse() {
    let mut context = Context::new();
    context.set_misuse_panics(false);
    context.run(
        ROOT,
        &mut glassmere_core::MonospaceMeasurer,
        |ui: &mut Ui<'_>| {
            ui.keyed("outer", |ui| {
                ui.button_with(Button::new("Outer"), |ui| {
                    ui.keyed("inner", |ui| ui.button(Button::new("Inner")));
                });
            });
        },
    );
    assert!(misuse_reported(&context, "takes no input"));
    // Text and containers are not.
    let mut context = Context::new();
    context.set_misuse_panics(false);
    context.run(
        ROOT,
        &mut glassmere_core::MonospaceMeasurer,
        |ui: &mut Ui<'_>| {
            ui.button_with(Button::new("Outer"), |ui| {
                ui.row(Style::default(), |ui| ui.label("Label"));
            });
        },
    );
    assert!(!misuse_reported(&context, "takes no input"));
}

#[test]
#[should_panic(expected = "takes no input")]
fn a_debug_build_panics_on_it() {
    let mut context = Context::new();
    context.set_misuse_panics(true);
    context.run(
        ROOT,
        &mut glassmere_core::MonospaceMeasurer,
        |ui: &mut Ui<'_>| {
            ui.button_with(Button::new("Outer"), |ui| {
                ui.button(Button::new("Inner"));
            });
        },
    );
}

#[test]
fn the_same_key_may_be_a_plain_button_and_then_a_button_with_content() {
    let mut driven = Driven::new(ROOT, Page::default(), |page, ui: &mut Ui<'_, Msg>| {
        ui.keyed("edit", |ui| {
            if page.content {
                ui.button_with(Button::new("Edit"), |ui| {
                    ui.label("Edit");
                    ui.label("F2");
                });
            } else {
                ui.button(Button::new("Edit"));
            }
        });
    });
    let plain = rect(&driven, &["edit"]);
    driven.send(|page| page.content = true);
    driven.frame();
    let content = rect(&driven, &["edit"]);
    assert!(content.width > plain.width, "{content:?} over {plain:?}");
    driven.send(|page| page.content = false);
    driven.frame();
    assert_eq!(rect(&driven, &["edit"]), plain);
    assert_eq!(
        driven
            .context
            .snapshots()
            .iter()
            .filter(|n| n.semantics.label == "Edit")
            .count(),
        1
    );
}

/// A bar of the button, a popover anchored to it that is open while the page
/// says so, and a button after them. The first button is made of a name and a
/// key cap, of its own or the command's.
fn bar(command: bool) -> Driven<Page> {
    Driven::new(ROOT, Page::default(), move |page, ui| {
        ui.keyed("bar", |ui| {
            ui.row(Style::default().gap(8.0), |ui| {
                let edit = if command {
                    Button::new("").command(&Command::with_id("edit", "Edit", None))
                } else {
                    Button::new("Edit")
                };
                ui.keyed("edit", |ui| {
                    ui.button_with(edit.style(Style::button().gap(10.0)), |ui| {
                        ui.keyed("name", |ui| ui.label("Edit"));
                        ui.keyed("cap", |ui| ui.label("F2"));
                    });
                });
                ui.popover(
                    page.open,
                    PopoverOptions::default(),
                    |open| act(move |page: &mut Page| page.open = open),
                    |ui| ui.label("Inside"),
                );
                ui.keyed("next", |ui| ui.button("Next"));
            });
        });
    })
}

fn bar_rects(driven: &Driven<Page>) -> Vec<Rect> {
    ["edit", "name", "cap", "next"]
        .into_iter()
        .map(|key| {
            let path: &[&str] = if key == "name" || key == "cap" {
                &["bar", "edit", key]
            } else {
                &["bar", key]
            };
            rect(driven, path)
        })
        .collect()
}

/// Taffy measures a node only while it has no children. A button that holds
/// content has them and is sized by them, so nothing is measured in its place:
/// it is its content and its padding and no more.
#[test]
fn a_button_with_content_is_exactly_as_large_as_its_content_and_padding() {
    for command in [false, true] {
        let driven = bar(command);
        let rects = bar_rects(&driven);
        let (button, name, cap) = (rects[0], rects[1], rects[2]);
        assert!(name.width > 0.0 && cap.width > 0.0);
        assert_eq!(
            button.width,
            24.0 + name.width + 10.0 + cap.width,
            "{command}"
        );
        assert_eq!(button.height, 24.0 + name.height, "{command}");
        assert_eq!(name.x, button.x + 12.0, "{command}");
        assert_eq!(
            cap.x + cap.width,
            button.x + button.width - 12.0,
            "{command}"
        );
    }
}

/// An open popover is one more child of the button, and still nothing is
/// measured in its place: the button, what it holds and what follows it stay
/// where they were while the popover is open.
#[test]
fn it_keeps_that_size_while_a_popover_anchored_to_it_is_open() {
    for command in [false, true] {
        let mut driven = bar(command);
        let closed = bar_rects(&driven);
        driven.send(|page| page.open = true);
        driven.frame();
        assert!(
            driven
                .context
                .snapshots()
                .iter()
                .any(|node| node.semantics.label == "Inside"),
            "the popover is open"
        );
        assert_eq!(bar_rects(&driven), closed, "{command}");
        driven.send(|page| page.open = false);
        driven.frame();
        assert_eq!(bar_rects(&driven), closed, "{command}");
    }
}

#[test]
fn a_named_group_is_one_node_with_its_name_and_no_children() {
    let driven = Driven::new(ROOT, Page::default(), |_, ui: &mut Ui<'_, Msg>| {
        ui.keyed("card", |ui| {
            ui.named_group("Revenue: 12 EUR", Style::default(), |ui| {
                ui.keyed("title", |ui| ui.label("Revenue"));
                ui.keyed("value", |ui| ui.label("12 EUR"));
            });
        });
    });
    let context = &driven.context;
    let card = context.find(&["card"]).unwrap();
    let node = context.node(card).unwrap();
    assert_eq!(node.semantics.role, Role::Label);
    assert_eq!(node.semantics.label, "Revenue: 12 EUR");
    assert!(!node.semantics.focusable);
    assert!(node.children.is_empty(), "the content is presentational");
    let names: Vec<_> = context
        .snapshots()
        .into_iter()
        .map(|n| n.semantics.label)
        .collect();
    assert!(
        !names.iter().any(|n| n == "Revenue" || n == "12 EUR"),
        "{names:?}"
    );
    // Laid out as a column: the value under the title.
    let (title, value) = (
        rect(&driven, &["card", "title"]),
        rect(&driven, &["card", "value"]),
    );
    assert!(value.y >= title.y + title.height);
}

#[test]
fn a_popover_inside_a_named_group_stays_reported() {
    let driven = Driven::new(ROOT, Page::default(), |_, ui: &mut Ui<'_, Msg>| {
        ui.named_group("Card", Style::default(), |ui| {
            ui.label("Title");
            ui.popover(
                true,
                PopoverOptions::default(),
                |_| act(|_: &mut Page| {}),
                |ui| ui.label("Inside"),
            );
        });
    });
    let names: Vec<_> = driven
        .context
        .snapshots()
        .into_iter()
        .map(|n| n.semantics.label)
        .collect();
    assert!(names.iter().any(|n| n == "Inside"), "{names:?}");
    assert!(!names.iter().any(|n| n == "Title"), "{names:?}");
}

#[test]
#[should_panic(expected = "`named_group`")]
fn a_widget_that_takes_input_inside_a_named_group_is_a_misuse() {
    let mut context = Context::new();
    context.set_misuse_panics(true);
    context.run(
        ROOT,
        &mut glassmere_core::MonospaceMeasurer,
        |ui: &mut Ui<'_>| {
            ui.named_group("Card", Style::default(), |ui| {
                ui.button(Button::new("Inner"));
            });
        },
    );
}

#[test]
fn a_presentational_label_is_drawn_and_not_reported() {
    let driven = Driven::new(ROOT, Page::default(), |_, ui: &mut Ui<'_, Msg>| {
        ui.keyed("shown", |ui| {
            ui.label(Label::new("Decoration").presentational());
        });
        ui.keyed("selectable", |ui| {
            ui.label(Label::new("Read me").presentational().selectable());
        });
    });
    assert!(rect(&driven, &["shown"]).width > 0.0);
    let _ = ink(&driven.context, "Decoration");
    let names: Vec<_> = driven
        .context
        .snapshots()
        .into_iter()
        .map(|n| n.semantics.label)
        .collect();
    assert!(!names.iter().any(|n| n == "Decoration"), "{names:?}");
    // Text that can be selected takes input, so it is reported whatever it says.
    assert!(names.iter().any(|n| n == "Read me"), "{names:?}");
}
