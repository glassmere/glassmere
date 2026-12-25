mod support;

use glassmere_core::Label;
use glassmere_core::app::Action as Msg;
use glassmere_core::kernel::{Control, Element, InputCx, Kind, WidgetKind};
use glassmere_core::{
    Action, Button, Command, Context, Event, FontFamily, Key, Length, Menu, MenuButton, MenuEntry,
    MenuItem, Modifiers, MonospaceMeasurer, Style, TextEdit, TextInput, TextMove, TextWrap, Ui,
};
use glassmere_scene::{Point, Primitive, Size};
use glassmere_widgets::UiWidgets;
use support::{Driven, act, on};

const ROOT: Size = Size::new(500.0, 500.0);

fn key(context: &mut Context, key: Key) {
    context.event(Event::KeyDown {
        key,
        modifiers: Modifiers::default(),
        repeat: false,
    });
}

struct Input {
    value: String,
    enabled: bool,
    submits: u32,
}

impl Input {
    fn new(value: &str) -> Self {
        Self {
            value: value.into(),
            enabled: true,
            submits: 0,
        }
    }
}

fn input_view(state: &Input, ui: &mut Ui<'_, Msg<Input>>) {
    ui.enabled(state.enabled, |ui| {
        ui.keyed("input", |ui| {
            ui.text_input(
                TextInput::new("Name").on_submit(act(|s: &mut Input| s.submits += 1)),
                &state.value,
                on(|s: &mut Input, text: String| s.value = text),
            );
        });
    });
}

fn input(value: &str) -> Driven<Input> {
    Driven::new(ROOT, Input::new(value), input_view)
}

#[test]
fn input_binding_selection_graphemes_undo_and_submit_are_delivered_once() {
    let mut app = input("a👩‍💻e\u{301}");
    let id = app.context.find(&["input"]).unwrap();
    app.context.action(id, Action::Focus);
    key(&mut app.context, Key::Backspace);
    key(&mut app.context, Key::Backspace);
    assert!(app.frame().messages > 0);
    assert_eq!(app.state().value, "a");
    assert_eq!(app.frame().messages, 0);
    app.context.event(Event::Text(TextEdit::Undo));
    app.frame();
    assert_eq!(app.state().value, "a👩‍💻");
    app.context.event(Event::Text(TextEdit::SelectAll));
    assert_eq!(app.context.selected_text(), Some("a👩‍💻"));
    app.context
        .event(Event::Text(TextEdit::Insert("日本語\nname".into())));
    key(&mut app.context, Key::Enter);
    app.frame();
    assert_eq!(app.state().value, "日本語 name");
    assert_eq!(app.state().submits, 1, "Enter submits once, in its batch");
    app.frame();
    assert_eq!(app.state().submits, 1);
    let stats = app.frame();
    assert!(
        !stats.scene_rebuilt,
        "idle editor must preserve cached paint"
    );
}

#[test]
fn pasted_text_replaces_the_selection_of_a_text_input_as_typed_text_does() {
    let mut app = input("abc");
    let id = app.context.find(&["input"]).unwrap();
    app.context.action(id, Action::Focus);
    app.context.event(Event::Text(TextEdit::SelectAll));
    let pasted = "one\ntwo".to_owned();
    app.context.event(Event::Text(TextEdit::Paste(pasted)));
    app.frame();
    assert_eq!(app.state().value, "one two");
    app.context.event(Event::Text(TextEdit::Undo));
    app.frame();
    assert_eq!(app.state().value, "abc");
}

#[test]
fn ime_preedit_is_uncommitted_cancels_on_disable_and_external_edits_reset_history() {
    let mut app = input("initial");
    let id = app.context.find(&["input"]).unwrap();
    app.context.action(id, Action::Focus);
    app.context.event(Event::Text(TextEdit::SelectAll));
    app.context.event(Event::Text(TextEdit::Preedit {
        text: "にほん".into(),
        selection: Some((9, 9)),
    }));
    app.frame();
    assert_eq!(app.state().value, "initial");
    assert!(app.context.composing_text());
    assert!(app.context.scene().primitives.iter().any(
        |primitive| matches!(primitive, Primitive::StyledText { text, .. } if text == "にほん")
    ));
    app.context
        .event(Event::Text(TextEdit::Commit("日本".into())));
    app.frame();
    assert_eq!(app.state().value, "日本");
    app.context.event(Event::Text(TextEdit::Undo));
    app.frame();
    assert_eq!(app.state().value, "initial");
    app.context.event(Event::Text(TextEdit::Preedit {
        text: "test".into(),
        selection: None,
    }));
    app.state_mut().enabled = false;
    app.frame();
    assert!(!app.context.accepts_text());
    assert!(!app.context.composing_text());
    assert!(!app.context.action(id, Action::SetText("forbidden".into())));
    app.state_mut().enabled = true;
    app.frame();
    app.context.action(id, Action::Focus);
    assert!(!app.context.composing_text());
    app.state_mut().value = "external".into();
    app.frame();
    assert!(!app.context.event(Event::Text(TextEdit::Undo)));
    assert_eq!(app.state().value, "external");
    app.context.event(Event::Text(TextEdit::Preedit {
        text: "temp".into(),
        selection: None,
    }));
    app.context.event(Event::FocusLost);
    app.frame();
    assert_eq!(app.state().value, "external");
}

#[test]
fn pointer_selection_uses_shaped_grapheme_boundaries_and_horizontal_reveal() {
    let mut app = input("a👩‍💻bc");
    app.context
        .event(Event::pointer_moved(Point { x: 11.0, y: 18.0 }));
    app.context.event(Event::pointer_down());
    app.context
        .event(Event::pointer_moved(Point { x: 30.0, y: 18.0 }));
    app.context.event(Event::pointer_up());
    assert_eq!(app.context.selected_text(), Some("a👩‍💻"));
    app.context.event(Event::Text(TextEdit::Move {
        direction: TextMove::End,
        select: false,
        word: false,
    }));
    app.context
        .event(Event::Text(TextEdit::Insert("long text ".repeat(20))));
    app.frame();
    let caret = app.context.ime_cursor_rect().unwrap();
    assert!(caret.x > 200.0 && caret.x < 280.0 && caret.width > 0.0);
    key(&mut app.context, Key::Home);
    app.frame();
    assert_eq!(app.context.ime_cursor_rect().unwrap().x, 10.0);
}

struct Choices {
    checked: bool,
    selected: usize,
}

fn choices_view(state: &Choices, ui: &mut Ui<'_, Msg<Choices>>) {
    ui.keyed("check", |ui| {
        ui.checkbox(
            "Enabled",
            state.checked,
            on(|s: &mut Choices, checked: bool| s.checked = checked),
        )
    });
    ui.keyed("radios", |ui| {
        ui.column(Style::default(), |ui| {
            ui.enabled(false, |ui| {
                ui.keyed("disabled", |ui| {
                    ui.radio(
                        "Disabled",
                        state.selected,
                        3,
                        on(|s: &mut Choices, i: usize| s.selected = i),
                    )
                });
            });
            ui.keyed("one", |ui| {
                ui.radio(
                    "One",
                    state.selected,
                    1,
                    on(|s: &mut Choices, i: usize| s.selected = i),
                )
            });
            ui.keyed("two", |ui| {
                ui.radio(
                    "Two",
                    state.selected,
                    2,
                    on(|s: &mut Choices, i: usize| s.selected = i),
                )
            });
        });
    });
}

#[test]
fn checkbox_radio_keyboard_and_disabled_scope_share_one_activation_path() {
    let mut app = Driven::new(
        ROOT,
        Choices {
            checked: false,
            selected: 0,
        },
        choices_view,
    );
    key(&mut app.context, Key::Tab);
    key(&mut app.context, Key::Space);
    app.context.event(Event::KeyUp(Key::Space));
    app.frame();
    assert!(app.state().checked);
    key(&mut app.context, Key::Tab);
    assert_eq!(app.context.focused(), app.context.find(&["radios", "one"]));
    key(&mut app.context, Key::ArrowRight);
    app.frame();
    assert_eq!(app.state().selected, 2);
    let disabled = app.context.find(&["radios", "disabled"]).unwrap();
    // Its value is one nothing else holds, so a leak would show as the selection.
    assert!(!app.context.action(disabled, Action::Activate));
    app.frame();
    assert_eq!(app.state().selected, 2);
    let one = app.context.find(&["radios", "one"]).unwrap();
    let two = app.context.find(&["radios", "two"]).unwrap();
    app.context.action(one, Action::Activate);
    app.context.action(two, Action::Activate);
    app.frame();
    assert_eq!(app.state().selected, 2);
}

struct Groups {
    first: usize,
    second: usize,
}

fn groups_view(state: &Groups, ui: &mut Ui<'_, Msg<Groups>>) {
    ui.keyed("first", |ui| {
        ui.column(Style::default(), |ui| {
            for value in 1..=2 {
                ui.keyed(format!("{value}"), |ui| {
                    ui.radio(
                        format!("First {value}"),
                        state.first,
                        value,
                        on(|s: &mut Groups, i: usize| s.first = i),
                    )
                });
            }
        });
    });
    ui.keyed("second", |ui| {
        ui.column(Style::default(), |ui| {
            for value in 1..=2 {
                ui.keyed(format!("{value}"), |ui| {
                    ui.radio(
                        format!("Second {value}"),
                        state.second,
                        value,
                        on(|s: &mut Groups, i: usize| s.second = i),
                    )
                });
            }
        });
    });
}

#[test]
fn radio_buttons_under_different_parents_are_sets_of_their_own() {
    let mut app = Driven::new(
        ROOT,
        Groups {
            first: 0,
            second: 0,
        },
        groups_view,
    );
    // One in each set in one frame: each set takes its own, where two in the
    // same set leave only the last.
    let find = |app: &Driven<Groups>, path: [&str; 2]| app.context.find(&path).unwrap();
    let (first, second) = (find(&app, ["first", "1"]), find(&app, ["second", "2"]));
    app.context.action(first, Action::Activate);
    app.context.action(second, Action::Activate);
    app.frame();
    assert_eq!((app.state().first, app.state().second), (1, 2));

    // The arrow keys move within the set and wrap at its ends.
    key(&mut app.context, Key::Tab);
    assert_eq!(app.context.focused(), Some(first));
    key(&mut app.context, Key::ArrowRight);
    app.frame();
    assert_eq!((app.state().first, app.state().second), (2, 2));
    key(&mut app.context, Key::ArrowRight);
    app.frame();
    assert_eq!((app.state().first, app.state().second), (1, 2));
    assert_eq!(app.context.focused(), Some(first));
}

/// A widget of the application's own that, on a key, presses every button
/// beside it: the one way to press a node that is not under the pointer or
/// the keyboard, as a tab strip does for the tab a Delete key closes.
#[derive(Clone, Debug, PartialEq)]
struct Presser;

impl WidgetKind for Presser {
    fn focus_stop(&self) -> bool {
        true
    }

    fn key(&self, cx: &mut InputCx<'_>, _key: Key) -> Option<bool> {
        let buttons: Vec<_> = cx
            .this()
            .parent()?
            .children()
            .filter(|node| node.kind() == Kind::Button)
            .map(|node| node.id())
            .collect();
        for button in buttons {
            cx.click(button);
        }
        Some(true)
    }
}

#[derive(Default)]
struct Presses {
    on: u32,
    off: u32,
}

#[test]
fn pressing_a_disabled_button_from_a_widget_sends_nothing() {
    let mut app = Driven::new(ROOT, Presses::default(), |_, ui| {
        ui.keyed("page", |ui| {
            ui.column(Style::default(), |ui| {
                let key = ui.next_key();
                ui.push(Element {
                    control: Control::Widget(Box::new(Presser)),
                    ..Element::new(key, Kind::Widget)
                });
                ui.keyed("on", |ui| {
                    ui.button(Button::new("On").on_click(act(|s: &mut Presses| s.on += 1)))
                });
                ui.enabled(false, |ui| {
                    ui.keyed("off", |ui| {
                        ui.button(Button::new("Off").on_click(act(|s: &mut Presses| s.off += 1)))
                    });
                });
            });
        });
    });
    key(&mut app.context, Key::Tab);
    key(&mut app.context, Key::ArrowDown);
    app.frame();
    assert_eq!((app.state().on, app.state().off), (1, 0));
}

#[test]
fn a_slider_in_a_narrower_box_is_no_wider_than_it_and_keeps_its_thumb_inside() {
    let mut context = Context::new();
    context.run(ROOT, &mut MonospaceMeasurer, |ui| {
        ui.keyed("narrow", |ui| {
            ui.column(Style::default().width(Length::Px(220.0)), |ui| {
                ui.keyed("one", |ui| {
                    ui.slider("Volume", 100.0, 0.0..=100.0, 1.0, |_| ());
                });
                ui.keyed("two", |ui| {
                    ui.range_slider("Price", 0.0..=100.0, 0.0..=100.0, 1.0, |_| ());
                });
            });
        });
    });
    let bounds = |path: &[&str]| context.node(context.find(path).unwrap()).unwrap().bounds;
    assert_eq!(bounds(&["narrow", "one"]).width, 220.0);
    assert_eq!(bounds(&["narrow", "two"]).width, 220.0);
    let edge = bounds(&["narrow"]).x + 220.0;
    let thumbs: Vec<_> = context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Quad { rect, color, .. } if *color == context.theme().thumb => Some(*rect),
            _ => None,
        })
        .collect();
    assert_eq!(thumbs.len(), 3);
    assert!(thumbs.iter().all(|thumb| thumb.x + thumb.width <= edge));
}

struct Volume {
    value: f64,
}

fn volume_view(state: &Volume, ui: &mut Ui<'_, Msg<Volume>>) {
    ui.keyed("slider", |ui| {
        ui.slider(
            "Volume",
            state.value,
            -5.0..=6.0,
            2.0,
            on(|s: &mut Volume, value: f64| s.value = value),
        );
    });
}

#[test]
fn slider_drag_keys_and_accessibility_snap_and_clamp() {
    let mut app = Driven::new(ROOT, Volume { value: 0.0 }, volume_view);
    let id = app.context.find(&["slider"]).unwrap();
    app.context.action(id, Action::SetNumber(4.1));
    app.frame();
    assert_eq!(app.state().value, 5.0);
    app.context.action(id, Action::Increment);
    app.frame();
    assert_eq!(app.state().value, 6.0);
    assert!(!app.context.action(id, Action::SetNumber(f64::NAN)));
    app.context.action(id, Action::Focus);
    key(&mut app.context, Key::Home);
    app.frame();
    assert_eq!(app.state().value, -5.0);
    app.context
        .event(Event::pointer_moved(Point { x: 140.0, y: 50.0 }));
    app.context.event(Event::pointer_down());
    app.context
        .event(Event::pointer_moved(Point { x: 600.0, y: 50.0 }));
    app.context.event(Event::pointer_up());
    app.frame();
    assert_eq!(app.state().value, 6.0);
    assert_eq!(app.context.captured(), None);
}

/// It shows where each step led at once, so the next one goes on from there,
/// however slow the frames are.
#[test]
fn a_slider_takes_every_step_that_comes_within_a_frame() {
    let mut app = Driven::new(ROOT, Volume { value: -5.0 }, volume_view);
    let id = app.context.find(&["slider"]).unwrap();
    app.context.action(id, Action::Focus);
    app.frame();
    for repeat in [false, true, true] {
        app.context.event(Event::KeyDown {
            key: Key::ArrowRight,
            modifiers: Modifiers::default(),
            repeat,
        });
    }
    app.frame();
    assert_eq!(app.state().value, 1.0);
}

struct Pick {
    selected: usize,
    entries: Vec<String>,
}

fn pick_view(state: &Pick, ui: &mut Ui<'_, Msg<Pick>>) {
    let items: Vec<&str> = state.entries.iter().map(String::as_str).collect();
    ui.keyed("combo", |ui| {
        ui.combo_box(
            "Choice",
            state.selected,
            &items,
            on(|s: &mut Pick, i: usize| s.selected = i),
        )
    });
    ui.keyed("behind", |ui| ui.button("Behind popup"));
}

#[test]
fn combo_popup_overlays_later_siblings_scrolls_highlight_and_restores_focus() {
    let mut app = Driven::new(
        ROOT,
        Pick {
            selected: 0,
            entries: (0..20).map(|index| format!("Choice {index}")).collect(),
        },
        pick_view,
    );
    let owner = app.context.find(&["combo"]).unwrap();
    app.context.action(owner, Action::Expand);
    app.frame();
    let panel = app.context.find(&["combo", "$popup"]).unwrap();
    let first = app.context.find(&["combo", "$popup", "0"]).unwrap();
    let bounds = app.context.node(first).unwrap().bounds;
    assert_eq!(
        app.context.hit_test(Point {
            x: bounds.x + 10.0,
            y: bounds.y + 10.0
        }),
        Some(first)
    );
    app.context.event(Event::pointer_moved(Point {
        x: bounds.x + 10.0,
        y: bounds.y + 10.0,
    }));
    app.context.event(Event::scroll(0.0, 80.0));
    app.frame();
    assert_eq!(
        app.context.node(panel).unwrap().scroll.unwrap().offset,
        80.0,
        "wheel scrolling must not snap back to the highlighted item"
    );
    key(&mut app.context, Key::End);
    app.frame();
    assert!(app.context.node(panel).unwrap().scroll.unwrap().offset > 0.0);
    key(&mut app.context, Key::Enter);
    app.frame();
    assert_eq!(app.state().selected, 19);
    assert_eq!(app.context.focused(), Some(owner));
    assert!(app.context.find(&["combo", "$popup"]).is_none());
    app.context.action(owner, Action::Expand);
    app.frame();
    key(&mut app.context, Key::Home);
    key(&mut app.context, Key::Escape);
    app.frame();
    assert_eq!(app.state().selected, 19);
    app.context.action(owner, Action::Expand);
    app.frame();
    key(&mut app.context, Key::Tab);
    assert_eq!(app.context.focused(), app.context.find(&["behind"]));
}

struct Picked {
    picks: Vec<usize>,
}

fn menu_view(_: &Picked, ui: &mut Ui<'_, Msg<Picked>>) {
    let items = [
        MenuItem::disabled("Unavailable"),
        MenuItem::new("Open"),
        MenuItem::new("Save"),
    ];
    ui.keyed("menu", |ui| {
        ui.menu(
            "File",
            &items,
            on(|s: &mut Picked, i: usize| s.picks.push(i)),
        )
    });
}

#[test]
fn menus_skip_disabled_items_emit_once_and_close_on_outside_click() {
    let mut app = Driven::new(ROOT, Picked { picks: Vec::new() }, menu_view);
    let owner = app.context.find(&["menu"]).unwrap();
    app.context.action(owner, Action::Expand);
    app.frame();
    let disabled = app.context.find(&["menu", "$popup", "0"]).unwrap();
    assert!(!app.context.action(disabled, Action::Activate));
    key(&mut app.context, Key::Enter);
    app.frame();
    assert_eq!(app.state().picks, [1]);
    app.frame();
    assert_eq!(app.state().picks, [1], "one pick, one message");
    app.context.action(owner, Action::Expand);
    app.frame();
    app.context
        .event(Event::pointer_moved(Point { x: 450.0, y: 450.0 }));
    app.context.event(Event::pointer_down());
    app.frame();
    assert_eq!(app.context.node(owner).unwrap().expanded, Some(false));
}

#[test]
fn a_styled_menu_fits_its_label_and_its_popup_takes_the_width_given() {
    let view = |_: &Picked, ui: &mut Ui<'_, Msg<Picked>>| {
        let items = [MenuItem::new("Open"), MenuItem::new("Save")];
        ui.keyed("menu", |ui| {
            ui.menu_with(
                MenuButton::new("File")
                    .style(Style::button())
                    .popup_width(Length::Px(180.0)),
                &items,
                on(|s: &mut Picked, i: usize| s.picks.push(i)),
            )
        });
    };
    let mut app = Driven::new(ROOT, Picked { picks: Vec::new() }, view);
    let owner = app.context.find(&["menu"]).unwrap();
    let width = app.context.node(owner).unwrap().bounds.width;
    assert!(width > 24.0 && width < 220.0, "fits its label: {width}");
    app.context.action(owner, Action::Expand);
    app.frame();
    let popup = app.context.find(&["menu", "$popup"]).unwrap();
    assert_eq!(app.context.node(popup).unwrap().bounds.width, 180.0);
    key(&mut app.context, Key::Enter);
    app.frame();
    assert_eq!(app.state().picks, [0]);
}

struct Wheel {
    selected: usize,
    labels: Vec<String>,
}

fn wheel_view(state: &Wheel, ui: &mut Ui<'_, Msg<Wheel>>) {
    let labels: Vec<&str> = state.labels.iter().map(String::as_str).collect();
    ui.keyed("combo", |ui| {
        ui.combo_box(
            "Choices",
            state.selected,
            &labels,
            on(|s: &mut Wheel, i: usize| s.selected = i),
        )
    });
    ui.keyed("background", |ui| {
        ui.scroll(
            Style {
                width: Length::Px(400.0),
                height: Length::Px(100.0),
                ..Style::default()
            },
            |ui| {
                for index in 0..20 {
                    ui.keyed(index.to_string(), |ui| ui.button("Background row"));
                }
            },
        );
    });
}

#[test]
fn popup_wheel_targets_overlay_and_short_viewports_keep_last_choice_reachable() {
    let mut app = Driven::new(
        Size::new(220.0, 180.0),
        Wheel {
            selected: 0,
            labels: (0..20).map(|index| format!("{index}")).collect(),
        },
        wheel_view,
    );
    let owner = app.context.find(&["combo"]).unwrap();
    app.context.action(owner, Action::Expand);
    app.frame();
    let panel = app.context.find(&["combo", "$popup"]).unwrap();
    let background = app.context.find(&["background"]).unwrap();
    let bounds = app.context.node(panel).unwrap().bounds;
    assert!(bounds.x >= 0.0 && bounds.y >= 0.0 && bounds.width <= 220.0 && bounds.height <= 180.0);
    app.context
        .event(Event::pointer_moved(Point { x: 20.0, y: 80.0 }));
    app.context.event(Event::scroll(0.0, 80.0));
    app.frame();
    assert_eq!(
        app.context.node(background).unwrap().scroll.unwrap().offset,
        0.0
    );
    assert_eq!(
        app.context.node(panel).unwrap().scroll.unwrap().offset,
        80.0
    );
    key(&mut app.context, Key::End);
    app.frame();
    let last = app
        .context
        .node(app.context.find(&["combo", "$popup", "19"]).unwrap())
        .unwrap();
    assert!(last.clip.height > 30.0 && last.bounds.y + last.bounds.height <= 180.0);
}

#[test]
fn wrapped_text_reflows_with_parent_width_and_retains_font_style() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("text", |ui| {
            ui.label(
                Label::new("A paragraph of text wraps and resizes with its parent.").style(Style {
                    width: Length::Percent(1.0),
                    wrap: TextWrap::Word,
                    font_family: Some(FontFamily::Serif),
                    font_weight: Some(700),
                    italic: Some(true),
                    padding: 10.0,
                    ..Style::default()
                }),
            );
        });
    };
    context.run(Size::new(140.0, 600.0), &mut MonospaceMeasurer, view);
    let id = context.find(&["text"]).unwrap();
    let narrow = context.node(id).unwrap().bounds;
    context.run(Size::new(320.0, 600.0), &mut MonospaceMeasurer, view);
    let wide = context.node(id).unwrap().bounds;
    assert!(narrow.height > wide.height);
    assert_eq!(wide.width, 320.0);
    assert!(context.scene().primitives.iter().any(
        |primitive| matches!(primitive, Primitive::StyledText { style, rect, .. }
        if style.weight == 700 && style.italic && rect.width == 300.0)
    ));
}

#[test]
fn characters_typed_one_after_another_undo_as_one_step() {
    let mut app = input("");
    let id = app.context.find(&["input"]).unwrap();
    app.context.action(id, Action::Focus);
    let insert = |app: &mut Driven<Input>, text: &str| {
        app.context
            .event(Event::Text(TextEdit::Insert(text.into())));
        app.frame();
    };
    let undo = |app: &mut Driven<Input>| {
        app.context.event(Event::Text(TextEdit::Undo));
        app.frame();
        app.state().value.clone()
    };
    for ch in ["a", "b", "c"] {
        insert(&mut app, ch);
    }
    insert(&mut app, " pasted");
    insert(&mut app, "d");
    // Moving the caret ends a run, even when it comes back.
    key(&mut app.context, Key::ArrowLeft);
    key(&mut app.context, Key::ArrowRight);
    insert(&mut app, "e");
    assert_eq!(app.state().value, "abc pastedde");
    assert_eq!(undo(&mut app), "abc pastedd");
    assert_eq!(undo(&mut app), "abc pasted");
    assert_eq!(undo(&mut app), "abc");
    assert_eq!(undo(&mut app), "");
    // Typing over a selection starts the run it replaces it with.
    insert(&mut app, "old text");
    app.context.event(Event::Text(TextEdit::SelectAll));
    for ch in ["n", "e", "w"] {
        insert(&mut app, ch);
    }
    assert_eq!(undo(&mut app), "old text");
}

fn long_menus_view(_: &(), ui: &mut Ui<'_, Msg<()>>) {
    let labels: Vec<String> = (0..12).map(|index| format!("Item {index}")).collect();
    let items: Vec<MenuItem> = labels.iter().map(MenuItem::new).collect();
    let menu = Menu::new(
        labels
            .iter()
            .map(|label| MenuEntry::Command(Command::with_id(label.clone(), label.clone(), None))),
    );
    ui.keyed("bar", |ui| {
        ui.row(Style::default().gap(8.0), |ui| {
            ui.keyed("flat", |ui| {
                ui.menu("Flat", &items, on(|_: &mut (), _: usize| ()))
            });
            ui.keyed("tree", |ui| ui.command_menu("Tree", &menu));
        });
    });
}

#[test]
fn a_menu_shows_every_item_where_the_window_has_room_and_scrolls_where_not() {
    for (height, scrolls) in [(500.0, false), (200.0, true)] {
        let mut app = Driven::new(Size::new(500.0, height), (), long_menus_view);
        for menu in ["flat", "tree"] {
            let owner = app.context.find(&["bar", menu]).unwrap();
            assert!(app.context.action(owner, Action::Expand));
            app.frame();
            let popup = app.context.find(&["bar", menu, "$popup"]).unwrap();
            let popup = app.context.node(popup).unwrap();
            let maximum = popup.scroll.unwrap().maximum;
            assert_eq!(maximum > 0.0, scrolls, "{menu} at {height}: {maximum}");
            assert!(popup.bounds.y + popup.bounds.height <= height);
            assert!(app.context.action(owner, Action::Collapse));
            app.frame();
        }
    }
}

/// A wheel distance that is no number moves nothing: it does not step the
/// slider that has the pointer and the keyboard.
#[test]
fn a_wheel_turn_that_is_no_number_does_not_step_a_slider() {
    let mut app = Driven::new(Size::new(300.0, 100.0), 50.0_f64, |value, ui| {
        ui.keyed("volume", |ui| {
            ui.slider(
                "Volume",
                *value,
                0.0..=100.0,
                1.0,
                on(|state: &mut f64, value: f64| *state = value),
            );
        });
    });
    let id = app.context.find(&["volume"]).unwrap();
    let bounds = app.context.node(id).unwrap().bounds;
    support::click(
        &mut app.context,
        Point {
            x: bounds.x + bounds.width / 2.0,
            y: bounds.y + bounds.height / 2.0,
        },
    );
    app.frame();
    let before = *app.state();
    for delta_y in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        app.context.event(Event::Scroll {
            delta_x: 0.0,
            delta_y,
            modifiers: Modifiers::default(),
        });
        app.frame();
        assert!((*app.state() - before).abs() < 1e-9, "{delta_y}");
    }
}

/// From a maximum that no step lands on, one step down is the last number a
/// step does land on: 0 to 10 by 3 goes from 10 to 9.
#[test]
fn a_step_down_from_a_maximum_off_the_steps_goes_to_the_last_step() {
    let view = |value: &f64, ui: &mut Ui<'_, Msg<f64>>| {
        ui.keyed("slider", |ui| {
            ui.slider(
                "Volume",
                *value,
                0.0..=10.0,
                3.0,
                on(|state: &mut f64, value: f64| *state = value),
            );
        });
    };
    for step in [Some(Key::ArrowDown), Some(Key::ArrowLeft), None] {
        for (from, to) in [(10.0, 9.0), (9.0, 6.0)] {
            let mut app = Driven::new(ROOT, from, view);
            let id = app.context.find(&["slider"]).unwrap();
            app.context.action(id, Action::Focus);
            match step {
                Some(step) => key(&mut app.context, step),
                None => {
                    app.context.action(id, Action::Decrement);
                }
            }
            app.frame();
            assert!(
                (*app.state() - to).abs() < 1e-9,
                "{step:?} from {from}: {}",
                app.state()
            );
        }
    }
}

/// Assistive technology may set both ends before the next frame. Each message
/// holds the whole range, so the second one has to know of the first.
#[test]
fn both_ends_of_a_range_slider_set_before_a_frame_are_kept() {
    let set = |numbers: [(&str, f64); 2]| {
        let mut app = Driven::new(ROOT, (3.0, 7.0), |range: &(f64, f64), ui| {
            ui.keyed("range", |ui| {
                ui.range_slider(
                    "Price",
                    range.0..=range.1,
                    0.0..=10.0,
                    1.0,
                    on(
                        |state: &mut (f64, f64), range: std::ops::RangeInclusive<f64>| {
                            *state = (*range.start(), *range.end());
                        },
                    ),
                );
            });
        });
        for (thumb, number) in numbers {
            let id = app.context.find(&["range", thumb]).unwrap();
            assert!(app.context.action(id, Action::SetNumber(number)));
        }
        app.frame();
        *app.state()
    };
    assert_eq!(set([("$minimum", 5.0), ("$maximum", 9.0)]), (5.0, 9.0));
    // They still cannot pass each other.
    assert_eq!(set([("$minimum", 6.0), ("$maximum", 4.0)]), (6.0, 6.0));
    assert_eq!(set([("$maximum", 4.0), ("$minimum", 6.0)]), (4.0, 4.0));
}

/// Two thumbs on top of each other at an end of the track: the press takes the
/// one that can leave it, wherever on them it lands.
#[test]
fn thumbs_stacked_at_an_end_of_a_range_slider_can_be_dragged_away() {
    for (end, offset) in [(0.0, -2.0_f32), (0.0, 0.0), (10.0, 2.0), (10.0, 0.0)] {
        let mut app = Driven::new(ROOT, (end, end), |range: &(f64, f64), ui| {
            ui.keyed("range", |ui| {
                ui.range_slider(
                    "Price",
                    range.0..=range.1,
                    0.0..=10.0,
                    1.0,
                    on(
                        |state: &mut (f64, f64), range: std::ops::RangeInclusive<f64>| {
                            *state = (*range.start(), *range.end());
                        },
                    ),
                );
            });
        });
        let id = app.context.find(&["range", "$minimum"]).unwrap();
        let bounds = app.context.node(id).unwrap().bounds;
        let track = glassmere_core::kernel::slider_track(bounds);
        let at = |value: f32| Point {
            x: track.x + track.width * value / 10.0,
            y: bounds.y + bounds.height - 4.0,
        };
        let mut press = at(end as f32);
        press.x += offset;
        app.context.event(Event::pointer_moved(press));
        app.context.event(Event::pointer_down());
        app.context.event(Event::pointer_moved(at(5.0)));
        app.context.event(Event::pointer_up());
        app.frame();
        let (low, high) = *app.state();
        assert!(
            (high - low - 5.0).abs() < 1e-9,
            "{end} {offset}: {low}..{high}"
        );
    }
}
