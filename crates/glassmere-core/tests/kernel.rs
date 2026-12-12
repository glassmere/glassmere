mod support;

use glassmere_core::app::Action as Message;
use glassmere_core::{Button, Label};
use glassmere_core::{Context, Dirty, Event, Key, Length, Modifiers, MonospaceMeasurer, Style, Ui};
use glassmere_scene::{Color, Point, Primitive, Size};
use glassmere_widgets::UiWidgets;
use std::path::{Path, PathBuf};
use support::{Driven, act, center, misuse_reported};

const ROOT: Size = Size::new(640.0, 480.0);

fn frame(context: &mut Context, view: impl FnOnce(&mut Ui<'_>)) -> glassmere_core::FrameStats {
    context.run(ROOT, &mut MonospaceMeasurer, view)
}

fn buttons(ui: &mut Ui<'_>) {
    ui.keyed("actions", |ui| {
        ui.row(Style::default(), |ui| {
            ui.keyed("first", |ui| ui.button("First"));
            ui.keyed("disabled", |ui| {
                ui.button(
                    Button::new("Disabled")
                        .enabled(false)
                        .style(Style::button()),
                )
            });
            ui.keyed("last", |ui| ui.button("Last"));
        });
    });
}

#[test]
fn unchanged_frames_skip_layout_measurement_and_paint() {
    let mut context = Context::new();
    let first = frame(&mut context, buttons);
    assert_eq!(first.created, 4);
    assert_eq!(first.layout_passes, 1);
    let scene = context.scene().clone();
    let next = frame(&mut context, buttons);
    assert_eq!(next.created, 0);
    assert_eq!(next.reused, 4);
    assert_eq!(next.layout_passes, 0);
    assert_eq!(next.text_measures, 0);
    assert!(!next.scene_rebuilt);
    assert!(next.dirty.is_empty());
    assert_eq!(*context.scene(), scene);
}

#[test]
fn explicit_keys_survive_reorder_and_removal_does_not_reuse_ids() {
    let mut context = Context::new();
    let declare = |keys: &[&str], ui: &mut Ui<'_>| {
        for key in keys {
            ui.keyed(*key, |ui| ui.button(*key));
        }
    };
    frame(&mut context, |ui| declare(&["a", "b", "c"], ui));
    let a = context.find(&["a"]).unwrap();
    let b = context.find(&["b"]).unwrap();
    frame(&mut context, |ui| declare(&["c", "a"], ui));
    assert_eq!(context.find(&["a"]), Some(a));
    assert!(context.node(b).is_none());
    assert_eq!(context.stats().removed, 1);
    frame(&mut context, |ui| declare(&["a", "b"], ui));
    assert_ne!(context.find(&["b"]), Some(b));
}

#[test]
fn keys_are_scoped_to_parent_and_type_changes_replace_nodes() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.keyed("a", |ui| {
            ui.column(Style::default(), |ui| {
                ui.keyed("child", |ui| ui.label("a"));
            });
        });
        ui.keyed("b", |ui| {
            ui.column(Style::default(), |ui| {
                ui.keyed("child", |ui| ui.label("b"));
            });
        });
    });
    assert_ne!(context.find(&["a", "child"]), context.find(&["b", "child"]));
    let old = context.find(&["a"]).unwrap();
    frame(&mut context, |ui| {
        ui.keyed("a", |ui| ui.button("a"));
    });
    assert_ne!(context.find(&["a"]), Some(old));
    assert_eq!(context.node_count(), 2);
}

#[test]
#[cfg_attr(debug_assertions, should_panic(expected = "duplicate widget key"))]
fn duplicate_sibling_keys_are_rejected() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.keyed("x", |ui| ui.label("one"));
        ui.keyed("x", |ui| ui.label("two"));
    });
    assert!(misuse_reported(&context, "duplicate widget key"));
}

#[test]
#[cfg_attr(debug_assertions, should_panic(expected = "duplicate widget key"))]
fn a_duplicate_sibling_key_is_rejected_among_many_siblings() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        for index in 0..12 {
            ui.keyed(format!("item{index}"), |ui| ui.label("item"));
        }
        ui.keyed("item3", |ui| ui.label("again"));
    });
    assert!(misuse_reported(&context, "duplicate widget key"));
}

/// One view that shows a notice only sometimes, ahead of a button.
fn notice_then_button(ui: &mut Ui<'_>, notice: bool) {
    if notice {
        ui.label("Saved");
    }
    ui.button("Send");
}

fn send(context: &Context) -> Option<glassmere_core::NodeId> {
    context
        .snapshots()
        .into_iter()
        .find(|node| node.semantics.label == "Send")
        .map(|node| node.id)
}

#[test]
fn a_widget_after_a_conditional_one_keeps_its_identity_and_focus() {
    let mut context = Context::new();
    frame(&mut context, |ui| notice_then_button(ui, false));
    let before = send(&context);
    context.event(Event::KeyDown {
        key: Key::Tab,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    assert_eq!(context.focused(), before);
    // The notice appears ahead of it: the button is still the same widget.
    frame(&mut context, |ui| notice_then_button(ui, true));
    assert_eq!(send(&context), before);
    assert_eq!(context.focused(), before);
    frame(&mut context, |ui| notice_then_button(ui, false));
    assert_eq!(send(&context), before);
}

#[test]
fn repeats_of_one_call_site_are_told_apart_by_order() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| {
        for name in ["a", "b", "c"] {
            ui.button(name);
        }
    };
    frame(&mut context, view);
    let ids: Vec<_> = context
        .snapshots()
        .into_iter()
        .filter(|node| ["a", "b", "c"].contains(&node.semantics.label.as_str()))
        .map(|node| node.id)
        .collect();
    assert_eq!(ids.len(), 3);
    frame(&mut context, view);
    let again: Vec<_> = context
        .snapshots()
        .into_iter()
        .filter(|node| ["a", "b", "c"].contains(&node.semantics.label.as_str()))
        .map(|node| node.id)
        .collect();
    assert_eq!(again, ids);
}

/// Nine lines of one container declare widgets, the first of them in a loop
/// of four, and the round of them runs three times.
fn nine_lines_three_rounds(ui: &mut Ui<'_>) {
    ui.keyed("lines", |ui| {
        ui.column(Style::default(), |ui| {
            for round in 0..3 {
                for item in 0..4 {
                    ui.label(format!("loop {round} {item}"));
                }
                ui.label("two");
                ui.label("three");
                ui.label("four");
                ui.label("five");
                ui.label("six");
                ui.label("seven");
                ui.label("eight");
                ui.label("nine");
            }
        });
    });
}

#[test]
fn call_site_numbers_go_on_counting_past_the_eighth_line_of_a_container() {
    let mut context = Context::new();
    frame(&mut context, nine_lines_three_rounds);
    let column = context.find(&["lines"]).unwrap();
    let children = |context: &Context| -> Vec<glassmere_core::NodeId> {
        context
            .snapshots()
            .into_iter()
            .filter(|node| node.parent == Some(column))
            .map(|node| node.id)
            .collect()
    };
    let ids = children(&context);
    assert_eq!(ids.len(), 36);
    let keys: Vec<String> = ids
        .iter()
        .map(|id| context.details(*id).unwrap().key)
        .collect();
    // The first widget the loop declares and the eight after it are the
    // first of their lines, so their keys are the lines themselves.
    let mut lines = vec![keys[0].as_str()];
    lines.extend(keys[4..12].iter().map(std::string::String::as_str));
    for (index, line) in lines.iter().enumerate() {
        assert!(line.starts_with("kernel.rs:"), "{line}");
        assert!(!lines[..index].contains(line), "{line} repeats a line");
    }
    let suffix = |count: usize| {
        if count == 0 {
            String::new()
        } else {
            format!("#{count}")
        }
    };
    for round in 0..3 {
        for item in 0..4 {
            let expected = format!("{}{}", lines[0], suffix(round * 4 + item));
            assert_eq!(keys[round * 12 + item], expected);
        }
        for line in 1..9 {
            let expected = format!("{}{}", lines[line], suffix(round));
            assert_eq!(keys[round * 12 + 3 + line], expected);
        }
    }
    // The next frame finds every one of them again.
    let stats = frame(&mut context, nine_lines_three_rounds);
    assert_eq!(stats.created, 0);
    assert_eq!(stats.removed, 0);
    assert_eq!(children(&context), ids);
}

#[test]
fn every_widget_is_identified_by_the_application_line_that_declared_it() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.label("label");
        ui.button("button");
        ui.text_input("text", "", |_| ());
        ui.checkbox("checkbox", false, |_| ());
        ui.radio("radio", 0, 0, |_| ());
        ui.slider("slider", 1.0, 0.0..=2.0, 1.0, |_| ());
        ui.combo_box("combo", 0, &["one", "two"], |_| ());
        ui.number_input(
            "number",
            1.0,
            glassmere_core::NumberOptions::default(),
            |_| (),
        );
        ui.column(Style::default(), |_| {});
        ui.row(Style::default(), |_| {});
        ui.grid(Style::default(), |_| {});
        ui.container(Style::default(), |_| {});
        ui.scroll(Style::default(), |_| {});
    });
    let root = context.snapshots()[0].id;
    let keys: Vec<String> = context
        .snapshots()
        .into_iter()
        .filter(|node| node.parent == Some(root))
        .map(|node| context.details(node.id).unwrap().key)
        .collect();
    assert_eq!(keys.len(), 13);
    for key in keys {
        // A key at a line of the framework's own means a method in between
        // lost `#[track_caller]`, and a conditional sibling would shift it.
        assert!(key.starts_with("kernel.rs:"), "{key}");
    }
}

/// What a public method of `Ui` or a function of the widgets crate that takes
/// one is, as far as its source tells: where it is, and whether it carries
/// `#[track_caller]`.
struct EntryPoint {
    name: String,
    tracked: bool,
}

/// The functions an application reaches that take a `Ui` to declare in: the
/// public methods of `Ui` and of `UiWidgets`, and the crate-wide functions of
/// the widgets that those call. Read from the text of one source file, which
/// keeps its items at the margin and their methods four spaces in.
fn entry_points(source: &str) -> Vec<EntryPoint> {
    let mut found = Vec::new();
    let mut header = "";
    let mut tracked = false;
    let mut in_attribute = false;
    let lines: Vec<&str> = source.lines().collect();
    for (at, line) in lines.iter().enumerate() {
        let code = line.trim_start();
        if in_attribute || code.starts_with("#[") {
            in_attribute = !code.ends_with(']');
            tracked |= code == "#[track_caller]";
            continue;
        }
        if code.is_empty() || code.starts_with("//") {
            continue;
        }
        let indent = line.len() - code.len();
        if indent == 0 && !code.starts_with('}') {
            header = line;
        }
        // The signature runs to the brace or semicolon that ends it.
        let signature = |from: usize| {
            lines[from..]
                .iter()
                .scan(false, |ended, line| {
                    let more = !*ended;
                    *ended = line.contains(['{', ';']);
                    more.then_some(*line)
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        let widgets = header.contains("UiWidgets");
        let method = indent == 4
            && (header.contains("Ui<") || widgets)
            && (code.starts_with("pub fn ") || (widgets && code.starts_with("fn ")));
        let helper =
            indent == 0 && (code.starts_with("pub fn ") || code.starts_with("pub(crate) fn "));
        let declares = (method && signature(at).contains("&mut self"))
            || (helper && signature(at).contains("&mut Ui<"));
        if declares && let Some(name) = code.split("fn ").nth(1) {
            let name = name.split(['(', '<']).next().unwrap();
            found.push(EntryPoint {
                name: name.to_owned(),
                tracked,
            });
        }
        tracked = false;
    }
    found
}

/// Methods of `Ui` that declare no widget of their own, so no line has to
/// identify what they do.
const NOT_IDENTIFIED_BY_LINE: &[&str] = &["style_warning", "set_handler"];

#[test]
fn every_public_entry_point_that_declares_keeps_track_caller() {
    fn sources(directory: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, found);
            } else if path.extension().is_some_and(|extension| extension == "rs")
                && path.file_name().is_some_and(|name| name != "tests.rs")
            {
                found.push(path);
            }
        }
    }
    let core = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = vec![core.join("src/ui.rs")];
    for directory in ["src/ui", "src/widgets", "../glassmere-widgets/src"] {
        sources(&core.join(directory), &mut files);
    }
    let mut lost = Vec::new();
    let mut excused = Vec::new();
    let mut total = 0;
    for file in &files {
        let source = std::fs::read_to_string(file).unwrap();
        for entry in entry_points(&source) {
            total += 1;
            if NOT_IDENTIFIED_BY_LINE.contains(&entry.name.as_str()) {
                excused.push(entry.name);
            } else if !entry.tracked {
                lost.push(format!("{}: {}", file.display(), entry.name));
            }
        }
    }
    // A scan that finds a handful has stopped reading the sources.
    assert!(total > 100, "only {total} entry points found");
    assert!(
        lost.is_empty(),
        "no #[track_caller] on:\n{}",
        lost.join("\n")
    );
    for name in NOT_IDENTIFIED_BY_LINE {
        assert!(excused.iter().any(|found| found == name), "{name} is gone");
    }
}

#[test]
fn paint_changes_skip_layout_and_text_changes_update_geometry() {
    let mut context = Context::new();
    let declare = |ui: &mut Ui<'_>, text: &str, color| {
        ui.keyed("text", |ui| {
            ui.label(Label::new(text).style(Style {
                foreground: Some(color),
                ..Style::default()
            }));
        });
    };
    frame(&mut context, |ui| declare(ui, "Hello", Color::WHITE));
    let id = context.find(&["text"]).unwrap();
    let initial = context.node(id).unwrap().bounds;
    let stats = frame(&mut context, |ui| {
        declare(ui, "Hello", Color::rgb(255, 0, 0));
    });
    assert_eq!(stats.layout_passes, 0);
    assert_eq!(stats.text_measures, 0);
    assert!(stats.dirty.contains(Dirty::PAINT));
    let stats = frame(&mut context, |ui| declare(ui, "Hello, world", Color::WHITE));
    assert_eq!(stats.text_measures, 1);
    assert_eq!(stats.layout_passes, 1);
    assert!(context.node(id).unwrap().bounds.width > initial.width);
}

#[test]
fn equal_intrinsic_text_size_updates_paint_and_semantics_without_layout() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.keyed("text", |ui| ui.label("one"));
    });
    let id = context.find(&["text"]).unwrap();
    let bounds = context.node(id).unwrap().bounds;
    let stats = frame(&mut context, |ui| {
        ui.keyed("text", |ui| ui.label("two"));
    });
    assert_eq!(stats.text_measures, 1);
    assert_eq!(stats.layout_passes, 0);
    assert!(stats.scene_rebuilt);
    assert!(
        stats
            .dirty
            .contains(Dirty::TEXT | Dirty::PAINT | Dirty::ACCESSIBILITY)
    );
    assert!(!stats.dirty.contains(Dirty::LAYOUT));
    let node = context.node(id).unwrap();
    assert_eq!(node.bounds, bounds);
    assert_eq!(node.semantics.label, "two");
    assert!(
        context.scene().primitives.iter().any(|primitive| {
            matches!(primitive, Primitive::Text { text, .. } if text == "two")
        })
    );
}

/// What the buttons sent: clicks of the one under test.
#[derive(Default)]
struct Clicks {
    count: usize,
}

fn click_view(_: &Clicks, ui: &mut Ui<'_, Message<Clicks>>) {
    ui.keyed("click", |ui| {
        ui.button(Button::new("Click").on_click(act(|s: &mut Clicks| s.count += 1)))
    });
}

#[test]
fn click_is_delivered_once_and_release_outside_cancels_activation() {
    let mut app = Driven::new(ROOT, Clicks::default(), click_view);
    let position = center(&app.context, &["click"]);
    app.context.event(Event::pointer_moved(position));
    app.context.event(Event::pointer_down());
    assert_eq!(app.context.captured(), app.context.find(&["click"]));
    app.context.event(Event::PointerLeft);
    app.context.event(Event::pointer_up());
    app.frame();
    assert_eq!(app.state().count, 0);
    app.context.event(Event::pointer_moved(position));
    app.context.event(Event::pointer_down());
    app.context.event(Event::pointer_up());
    app.frame();
    app.frame();
    assert_eq!(app.state().count, 1);
}

/// The three buttons of `buttons`, the first one sending its clicks.
#[derive(Default)]
struct Presses {
    first: usize,
}

fn presses_view(_: &Presses, ui: &mut Ui<'_, Message<Presses>>) {
    ui.keyed("actions", |ui| {
        ui.row(Style::default(), |ui| {
            ui.keyed("first", |ui| {
                ui.button(Button::new("First").on_click(act(|s: &mut Presses| s.first += 1)))
            });
            ui.keyed("disabled", |ui| {
                ui.button(
                    Button::new("Disabled")
                        .enabled(false)
                        .style(Style::button()),
                )
            });
            ui.keyed("last", |ui| ui.button("Last"));
        });
    });
}

#[test]
fn tab_skips_disabled_buttons_and_keyboard_repeat_does_not_double_activate() {
    let mut app = Driven::new(ROOT, Presses::default(), presses_view);
    let tab = |shift| Event::KeyDown {
        key: Key::Tab,
        modifiers: Modifiers {
            shift,
            ..Modifiers::default()
        },
        repeat: false,
    };
    app.context.event(tab(false));
    assert_eq!(
        app.context.focused(),
        app.context.find(&["actions", "first"])
    );
    app.context.event(tab(false));
    assert_eq!(
        app.context.focused(),
        app.context.find(&["actions", "last"])
    );
    app.context.event(tab(true));
    let first = app.context.focused().unwrap();
    app.context.event(Event::KeyDown {
        key: Key::Space,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    app.context.event(Event::KeyDown {
        key: Key::Space,
        modifiers: Modifiers::default(),
        repeat: true,
    });
    app.context.event(Event::KeyUp(Key::Enter));
    app.context.event(Event::KeyUp(Key::Space));
    app.frame();
    app.frame();
    assert_eq!(app.state().first, 1);
    assert_eq!(app.context.focused(), Some(first));
}

/// Presses the first of the `buttons`, which focuses it and captures the pointer.
fn press_first(context: &mut Context) {
    frame(context, buttons);
    let first = context.find(&["actions", "first"]);
    assert!(first.is_some());
    context.event(Event::pointer_moved(center(context, &["actions", "first"])));
    context.event(Event::pointer_down());
    assert_eq!(context.focused(), first);
    assert_eq!(context.captured(), first);
}

#[test]
fn disabling_a_pressed_node_clears_focus_and_capture() {
    let mut context = Context::new();
    press_first(&mut context);
    frame(&mut context, |ui| {
        ui.keyed("actions", |ui| {
            ui.row(Style::default(), |ui| {
                ui.keyed("first", |ui| {
                    ui.button(Button::new("First").enabled(false).style(Style::button()))
                });
            });
        });
    });
    assert!(context.focused().is_none());
    assert!(context.captured().is_none());
}

#[test]
fn removing_a_pressed_node_clears_focus_and_capture_and_hover() {
    let mut context = Context::new();
    press_first(&mut context);
    frame(&mut context, |_| {});
    assert_eq!(context.node_count(), 1);
    assert!(context.focused().is_none());
    assert!(context.captured().is_none());
    assert!(context.hovered().is_none());
}

#[test]
fn clipping_applies_to_hit_testing_and_resize_updates_layout() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("clip", |ui| {
            ui.container(
                Style {
                    width: Length::Px(40.0),
                    height: Length::Px(40.0),
                    ..Style::default()
                },
                |ui| {
                    ui.keyed("wide", |ui| ui.button("A very wide button"));
                },
            );
        });
    };
    frame(&mut context, view);
    assert!(context.hit_test(Point { x: 20.0, y: 20.0 }).is_some());
    assert!(context.hit_test(Point { x: 80.0, y: 20.0 }).is_none());
    let stats = context.run(Size::new(20.0, 20.0), &mut MonospaceMeasurer, view);
    assert_eq!(stats.layout_passes, 1);
    assert!(context.hit_test(Point { x: 25.0, y: 15.0 }).is_none());
}

#[test]
fn focus_loss_cancels_pending_activation() {
    let mut context = Context::new();
    frame(&mut context, buttons);
    context.event(Event::pointer_moved(center(
        &context,
        &["actions", "first"],
    )));
    context.event(Event::pointer_down());
    context.event(Event::FocusLost);
    assert!(!context.event(Event::pointer_up()));
    assert!(context.focused().is_none());
    assert!(context.captured().is_none());
}
