mod support;

use glassmere_core::app::Action;
use glassmere_core::{
    AreaBuilder, Button, Context, CustomWidget, DialogOptions, DockLayout, DockNode, DockOptions,
    DockPanel, DragPayload, DragSourceBuilder, Event, EventArea, GestureBuilder, GestureResponse,
    Key, Label, Length, Modifiers, PointerButton, PopoverOptions, ResizeEdge, Role, Semantics,
    Style, TextEdit, Toast, TouchPhase, Ui, UiEvent, WidgetBuilder, WidgetInput, WindowCommand,
};
use glassmere_scene::{Point, Primitive, Size};
use glassmere_widgets::UiWidgets;
use std::time::Duration;
use support::{Driven, act, bounds, click, heard_down, heard_moved, heard_up, key, on};

const ROOT: Size = Size::new(300.0, 300.0);

#[derive(Default)]
struct Seen {
    outer_area: EventArea,
    inner_area: EventArea,
    outer: Vec<UiEvent>,
    inner: Vec<UiEvent>,
    clicks: usize,
    typed: String,
}

fn outer_event(event: UiEvent) -> Option<Action<Seen>> {
    Some(act(move |s: &mut Seen| s.outer.push(event.clone())))
}

fn inner_event(event: UiEvent) -> Option<Action<Seen>> {
    Some(act(move |s: &mut Seen| s.inner.push(event.clone())))
}

/// An outer area around an inner one, with a button and a field inside.
fn page(state: &Seen, ui: &mut Ui<'_, Action<Seen>>) {
    ui.keyed("outer", |ui| {
        ui.event_area(
            Style::default().padding(4.0),
            AreaBuilder::new(state.outer_area).on_event(outer_event),
            |ui| {
                ui.keyed("inner", |ui| {
                    ui.event_area(
                        Style::default().padding(4.0),
                        AreaBuilder::new(state.inner_area).on_event(inner_event),
                        |ui| {
                            ui.keyed("press", |ui| {
                                ui.button(
                                    Button::new("Press")
                                        .enabled(true)
                                        .style(
                                            Style::button()
                                                .width(Length::Px(120.0))
                                                .height(Length::Px(40.0)),
                                        )
                                        .on_click(act(|s: &mut Seen| s.clicks += 1)),
                                );
                            });
                            ui.keyed("field", |ui| {
                                ui.text_input(
                                    "Field",
                                    &state.typed,
                                    on(|s: &mut Seen, text: String| s.typed = text),
                                );
                            });
                        },
                    );
                });
            },
        );
    });
}

fn centre(context: &Context, path: &[&str]) -> Point {
    let bounds = context.node(context.find(path).unwrap()).unwrap().bounds;
    Point {
        x: bounds.x + bounds.width / 2.0,
        y: bounds.y + bounds.height / 2.0,
    }
}

#[test]
fn an_area_sees_what_happened_inside_it_after_the_widgets_did() {
    let watching = EventArea::pointer();
    let mut driven = Driven::new(
        ROOT,
        Seen {
            outer_area: watching,
            ..Seen::default()
        },
        page,
    );
    let button = centre(&driven.context, &["outer", "inner", "press"]);
    click(&mut driven.context, button);
    driven.frame();

    // The button still works, and the area was told what reached it.
    assert_eq!(driven.state().clicks, 1);
    assert_eq!(
        driven.state().outer,
        [heard_moved(button), heard_down(button), heard_up(button),]
    );
    // An area that watches nothing hears nothing.
    assert!(driven.state().inner.is_empty());
    // And what was reported is not reported again.
    let reported = driven.state().outer.len();
    driven.frame();
    assert_eq!(driven.state().outer.len(), reported);
}

#[test]
fn a_capturing_area_takes_the_event_before_the_widgets_and_the_inner_one() {
    let mut driven = Driven::new(
        ROOT,
        Seen {
            outer_area: EventArea::pointer().capturing().consuming(),
            inner_area: EventArea::pointer(),
            ..Seen::default()
        },
        page,
    );
    let button = centre(&driven.context, &["outer", "inner", "press"]);
    click(&mut driven.context, button);
    driven.frame();

    // Nothing below it saw anything: not the inner area, not the button.
    assert_eq!(driven.state().clicks, 0);
    assert!(driven.state().inner.is_empty());
    assert_eq!(driven.state().outer.len(), 3);
    assert_eq!(driven.context.hovered(), None, "not even the hover");
}

#[test]
fn the_innermost_area_answers_first_on_the_way_up_and_may_stop_there() {
    let mut driven = Driven::new(
        ROOT,
        Seen {
            outer_area: EventArea::pointer(),
            inner_area: EventArea::pointer().consuming(),
            ..Seen::default()
        },
        page,
    );
    let button = centre(&driven.context, &["outer", "inner", "press"]);
    click(&mut driven.context, button);
    driven.frame();

    // The widgets had it first, then the inner area kept it from the outer.
    assert_eq!(driven.state().clicks, 1);
    assert_eq!(driven.state().inner.len(), 3);
    assert!(driven.state().outer.is_empty());
}

#[derive(Default)]
struct Held {
    kept: bool,
    volume: f64,
    gestures: usize,
}

/// A slider, a canvas that the mouse pans, a card to drag and a list, in an
/// area that may keep the pointer from them.
fn holdable(state: &Held, ui: &mut Ui<'_, Action<Held>>) {
    let area = if state.kept {
        EventArea::pointer().capturing().consuming()
    } else {
        EventArea::default()
    };
    let sized = || {
        Style::default()
            .width(Length::Px(200.0))
            .height(Length::Px(60.0))
    };
    ui.keyed("area", |ui| {
        ui.event_area(Style::default(), AreaBuilder::new(area), |ui| {
            ui.keyed("slider", |ui| {
                ui.slider(
                    "Volume",
                    state.volume,
                    0.0..=100.0,
                    1.0,
                    on(|s: &mut Held, volume: f64| s.volume = volume),
                );
            });
            ui.keyed("canvas", |ui| {
                let gestures = GestureBuilder::new()
                    .mouse_pans(true)
                    .on_gesture(on(|s: &mut Held, _: GestureResponse| s.gestures += 1));
                ui.gesture_area(sized(), gestures, |_| {});
            });
            ui.keyed("card", |ui| {
                let payload = DragPayload::Text("card".into());
                ui.drag_source(sized(), DragSourceBuilder::new("Card", payload), |_| {});
            });
            ui.keyed("list", |ui| {
                ui.scroll(sized(), |ui| {
                    ui.container(sized().height(Length::Px(600.0)), |_| {});
                });
            });
        });
    });
}

#[test]
fn a_release_that_an_area_keeps_ends_a_press_from_before_it_did() {
    let now = |driven: &Driven<Held>| {
        let list = driven.context.find(&["area", "list"]).unwrap();
        let scroll = driven.context.node(list).unwrap().scroll.unwrap();
        (
            driven.state().volume,
            driven.state().gestures,
            scroll.offset,
        )
    };
    for held in ["slider", "canvas", "card", "list"] {
        let mut driven = Driven::new(ROOT, Held::default(), holdable);
        let mut from = centre(&driven.context, &["area", held]);
        if held == "list" {
            // The thumb of its bar.
            let list = bounds(&driven.context, &["area", held]);
            from = Point {
                x: list.x + list.width - 3.0,
                y: list.y + 5.0,
            };
        }
        let to = |by: f32| {
            Event::pointer_moved(Point {
                x: from.x + by,
                y: from.y + by,
            })
        };
        driven.context.event(to(0.0));
        driven.context.event(Event::pointer_down());
        driven.context.event(to(10.0));
        driven.frame();
        driven.state_mut().kept = true;
        driven.frame();
        driven.context.event(Event::pointer_up());
        driven.state_mut().kept = false;
        driven.frame();
        driven.frame();

        // The button is up: the pointer only passes over.
        let before = now(&driven);
        driven.context.event(to(20.0));
        driven.frame();
        driven.frame();
        assert_eq!(now(&driven), before, "{held}");
        assert_eq!(driven.context.captured(), None, "{held}");
        assert_eq!(driven.context.dragging(), None, "{held}");
    }
}

#[test]
fn keys_and_text_follow_the_focus_and_scrolling_follows_the_pointer() {
    let mut driven = Driven::new(
        ROOT,
        Seen {
            outer_area: EventArea::all(),
            ..Seen::default()
        },
        page,
    );
    let field = driven.context.find(&["outer", "inner", "field"]).unwrap();
    driven.context.action(field, glassmere_core::Action::Focus);
    driven.context.event(Event::KeyDown {
        key: Key::ArrowDown,
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
        repeat: false,
    });
    driven
        .context
        .event(Event::Text(TextEdit::Insert("x".into())));
    let inside = centre(&driven.context, &["outer", "inner"]);
    driven.context.event(Event::pointer_moved(inside));
    driven.context.event(Event::scroll(0.0, 12.0));
    driven.frame();
    assert_eq!(driven.state().typed, "x", "the field still got it");
    assert!(driven.state().outer.contains(&UiEvent::Key {
        key: Key::ArrowDown,
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    }));
    assert!(driven.state().outer.contains(&UiEvent::Text("x".into())));
    assert!(driven.state().outer.contains(&UiEvent::Scroll {
        delta_x: 0.0,
        delta_y: 12.0,
        modifiers: Modifiers::default(),
    }));
}

#[test]
fn a_key_reaches_an_area_with_the_modifiers_it_was_sent_with() {
    let mut driven = Driven::new(
        ROOT,
        Seen {
            outer_area: EventArea::all(),
            ..Seen::default()
        },
        page,
    );
    let field = driven.context.find(&["outer", "inner", "field"]).unwrap();
    driven.context.action(field, glassmere_core::Action::Focus);
    let key_down = |modifiers| Event::KeyDown {
        key: Key::ArrowDown,
        modifiers,
        repeat: false,
    };
    let held = [
        Modifiers {
            control: true,
            ..Modifiers::default()
        },
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
        Modifiers {
            alt: true,
            ..Modifiers::default()
        },
        Modifiers {
            super_key: true,
            ..Modifiers::default()
        },
        Modifiers {
            control: true,
            alt: true,
            shift: true,
            super_key: true,
        },
        Modifiers::default(),
    ];
    for modifiers in held {
        driven.context.event(key_down(modifiers));
    }
    driven.frame();
    let expected: Vec<UiEvent> = held
        .into_iter()
        .map(|modifiers| UiEvent::Key {
            key: Key::ArrowDown,
            modifiers,
        })
        .collect();
    assert_eq!(driven.state().outer, expected);
}

#[test]
fn tab_stays_with_the_widgets_whatever_the_modifiers() {
    let ctrl_alt = Modifiers {
        control: true,
        alt: true,
        ..Modifiers::default()
    };
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    for modifiers in [ctrl_alt, shift] {
        let mut driven = Driven::new(
            ROOT,
            Seen {
                outer_area: EventArea::all().capturing().consuming(),
                ..Seen::default()
            },
            page,
        );
        let field = driven.context.find(&["outer", "inner", "field"]).unwrap();
        driven.context.action(field, glassmere_core::Action::Focus);
        driven.context.event(Event::KeyDown {
            key: Key::Tab,
            modifiers,
            repeat: false,
        });
        driven.frame();
        assert_ne!(
            driven.context.focused(),
            Some(field),
            "a consuming area kept Tab from moving the focus"
        );
        assert_eq!(
            driven.state().outer,
            [UiEvent::Key {
                key: Key::Tab,
                modifiers
            }],
            "and the area still heard Tab as sent"
        );
    }
}

#[test]
fn escape_stays_with_the_widgets_whatever_the_modifiers() {
    let ctrl = Modifiers {
        control: true,
        ..Modifiers::default()
    };
    for modifiers in [ctrl, Modifiers::default()] {
        // Space presses the focused button before the area consumes anything.
        let mut driven = Driven::new(
            ROOT,
            Seen {
                outer_area: EventArea::all().capturing(),
                ..Seen::default()
            },
            page,
        );
        let button = driven.context.find(&["outer", "inner", "press"]).unwrap();
        driven.context.action(button, glassmere_core::Action::Focus);
        driven.context.event(Event::KeyDown {
            key: Key::Space,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        // Escape reaches the widgets although the area consumes keys: they
        // drop the press, so the release below clicks nothing.
        driven.state_mut().outer_area = EventArea::all().capturing().consuming();
        driven.frame();
        driven.context.event(Event::KeyDown {
            key: Key::Escape,
            modifiers,
            repeat: false,
        });
        driven.state_mut().outer_area = EventArea::all().capturing();
        driven.frame();
        driven.context.event(Event::KeyUp(Key::Space));
        driven.frame();
        assert_eq!(driven.state().clicks, 0, "Escape did not cancel the press");
        // And the area still heard it as sent.
        assert_eq!(
            driven.state().outer,
            [
                UiEvent::Key {
                    key: Key::Space,
                    modifiers: Modifiers::default()
                },
                UiEvent::Key {
                    key: Key::Escape,
                    modifiers
                },
            ]
        );
    }
}

#[test]
fn pasted_text_reaches_an_area_as_the_text_typed_does() {
    let mut driven = Driven::new(
        ROOT,
        Seen {
            outer_area: EventArea::all(),
            ..Seen::default()
        },
        page,
    );
    let field = driven.context.find(&["outer", "inner", "field"]).unwrap();
    driven.context.action(field, glassmere_core::Action::Focus);
    driven
        .context
        .event(Event::Text(TextEdit::Paste("x".into())));
    driven.frame();
    assert_eq!(driven.state().typed, "x", "the field still got it");
    assert!(driven.state().outer.contains(&UiEvent::Text("x".into())));
}

#[derive(Default)]
struct Tell {
    heard: Vec<UiEvent>,
    chose: usize,
}

fn tell(_: &Tell, ui: &mut Ui<'_, Action<Tell>>) {
    ui.keyed("watch", |ui| {
        ui.event_area(
            Style::default(),
            AreaBuilder::new(EventArea::pointer()).on_event(|event: UiEvent| {
                Some(act(move |s: &mut Tell| s.heard.push(event.clone())))
            }),
            |ui| {
                ui.keyed("inside", |ui| {
                    ui.widget(
                        Style::default(),
                        WidgetBuilder::new(|_: &WidgetInput| CustomWidget {
                            size: Size::new(40.0, 20.0),
                            input: EventArea::pointer(),
                            ..CustomWidget::default()
                        })
                        .on_event(|event| match event {
                            UiEvent::PointerDown { .. } => Some(act(|s: &mut Tell| s.chose += 1)),
                            _ => None,
                        }),
                    );
                });
            },
        );
    });
}

/// A widget inside an area sends its own message, and that message and the
/// area's events arrive in the same batch.
#[test]
fn a_widget_inside_an_area_sends_its_message_in_the_batch_the_area_hears_it() {
    let mut driven = Driven::new(ROOT, Tell::default(), tell);
    let widget = centre(&driven.context, &["watch", "inside"]);
    click(&mut driven.context, widget);
    driven.frame();
    assert_eq!(driven.state().chose, 1, "the widget's own message");
    assert_eq!(
        driven.state().heard.len(),
        3,
        "the area hears the same batch"
    );
}

#[derive(Default)]
struct Pressed {
    heard: Vec<UiEvent>,
}

/// The release went to the widget that was pressed, which is in no window
/// while another tab is shown.
#[test]
fn an_area_around_a_dock_hears_the_release_of_a_press_in_a_tab_that_was_hidden() {
    type State = (DockLayout, Vec<&'static str>);
    let state = (DockLayout::new(DockNode::tabs(["a", "b"])), Vec::new());
    let mut driven = Driven::new(ROOT, state, |state: &State, ui| {
        let area = AreaBuilder::new(EventArea::pointer()).on_event(|event| {
            let heard = match event {
                UiEvent::PointerDown { .. } => "down",
                UiEvent::PointerUp { .. } => "up",
                _ => return None,
            };
            Some(act(move |state: &mut State| state.1.push(heard)))
        });
        let panels = [DockPanel::new("a", "A"), DockPanel::new("b", "B")];
        let size = Style::default()
            .width(Length::Px(200.0))
            .height(Length::Px(200.0));
        ui.event_area(size, area, |ui| {
            let ignored = on(|_: &mut State, _| {});
            ui.dock(
                &state.0,
                &panels,
                DockOptions::default(),
                ignored,
                |ui, id| {
                    if id == "a" {
                        let widget = WidgetBuilder::new(|_: &WidgetInput| CustomWidget {
                            size: Size::new(100.0, 100.0),
                            input: EventArea::pointer(),
                            ..CustomWidget::default()
                        });
                        ui.widget(Style::default(), widget);
                    }
                },
            );
        });
    });
    driven.frame();
    let nodes = driven.context.snapshots();
    let widget = nodes.iter().find(|node| node.bounds.height == 100.0);
    let bounds = widget.unwrap().bounds;
    let inside = Point {
        x: bounds.x + 10.0,
        y: bounds.y + 10.0,
    };
    driven.context.event(Event::pointer_moved(inside));
    driven.context.event(Event::pointer_down());
    driven.send(|state: &mut State| {
        state.0.activate("b");
    });
    driven.frame();
    driven.context.event(Event::pointer_up());
    driven.frame();
    assert_eq!(driven.state().1, ["down", "up"]);
}

/// With the tab hidden, nothing in the window hears of the pointer. The press
/// ends there all the same.
#[test]
fn a_press_released_while_its_tab_is_hidden_is_over_when_the_tab_is_shown_again() {
    type State = (DockLayout, Vec<&'static str>);
    let state = (DockLayout::new(DockNode::tabs(["a", "b"])), Vec::new());
    let mut driven = Driven::new(ROOT, state, |state: &State, ui| {
        let panels = [DockPanel::new("a", "A"), DockPanel::new("b", "B")];
        let ignored = on(|_: &mut State, _| {});
        ui.dock(
            &state.0,
            &panels,
            DockOptions::default(),
            ignored,
            |ui, id| {
                if id == "a" {
                    let widget = WidgetBuilder::new(|_: &WidgetInput| CustomWidget {
                        size: Size::new(100.0, 100.0),
                        input: EventArea::pointer(),
                        ..CustomWidget::default()
                    });
                    let widget = widget.on_event(|event| {
                        let heard = match event {
                            UiEvent::PointerDown { .. } => "down",
                            UiEvent::PointerMoved { .. } => "move",
                            _ => return None,
                        };
                        Some(act(move |state: &mut State| state.1.push(heard)))
                    });
                    ui.widget(Style::default(), widget);
                }
            },
        );
    });
    driven.frame();
    let nodes = driven.context.snapshots();
    let widget = nodes.iter().find(|node| node.bounds.height == 100.0);
    let bounds = widget.unwrap().bounds;
    let at = |x: f32| Point {
        x: bounds.x + x,
        y: bounds.y + 10.0,
    };
    driven.context.event(Event::pointer_moved(at(10.0)));
    driven.context.event(Event::pointer_down());
    driven.frame();
    let show = |driven: &mut Driven<State>, tab: &'static str| {
        driven.send(move |state: &mut State| {
            state.0.activate(tab);
        });
        driven.frame();
    };
    show(&mut driven, "b");
    driven.context.event(Event::pointer_up());
    driven.frame();
    show(&mut driven, "a");
    driven.context.event(Event::pointer_moved(at(150.0)));
    driven.frame();
    assert_eq!(driven.state().1, ["move", "down"], "beside the widget");
}

fn pressable(_: &Pressed, ui: &mut Ui<'_, Action<Pressed>>) {
    ui.keyed("widget", |ui| {
        ui.widget(
            Style::default(),
            WidgetBuilder::new(|_: &WidgetInput| CustomWidget {
                size: Size::new(40.0, 20.0),
                semantics: Semantics {
                    role: Role::Button,
                    label: "Press".into(),
                    focusable: true,
                    ..Semantics::default()
                },
                input: EventArea::pointer(),
                ..CustomWidget::default()
            })
            .on_event(|event| Some(act(move |s: &mut Pressed| s.heard.push(event.clone())))),
        );
    });
}

/// Enter and Space on a focused widget with `on_event`, and assistive
/// technology's Activate, send it an Activate event. A pointer click on it
/// does not: it reaches the widget as its pointer events.
#[test]
fn keys_and_assistive_technology_send_activate_and_a_pointer_click_does_not() {
    let mut driven = Driven::new(ROOT, Pressed::default(), pressable);
    let widget = driven.context.find(&["widget"]).unwrap();
    assert!(
        driven
            .context
            .action(widget, glassmere_core::Action::Activate)
    );
    driven.frame();
    assert_eq!(driven.state().heard, [UiEvent::Activate]);
    driven.state_mut().heard.clear();
    driven.context.event(Event::KeyDown {
        key: Key::Tab,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    assert_eq!(driven.context.focused(), Some(widget));
    for pressed in [Key::Enter, Key::Space] {
        key(&mut driven.context, pressed);
        driven.frame();
        let activations = |driven: &Driven<Pressed>| {
            let heard = &driven.state().heard;
            heard.iter().filter(|e| **e == UiEvent::Activate).count()
        };
        assert_eq!(activations(&driven), 1, "{pressed:?}");
        driven.state_mut().heard.clear();
    }
    let point = centre(&driven.context, &["widget"]);
    click(&mut driven.context, point);
    driven.frame();
    let heard = &driven.state().heard;
    assert!(heard.iter().any(|e| matches!(e, UiEvent::PointerUp { .. })));
    assert!(!heard.contains(&UiEvent::Activate), "{heard:?}");
}

/// Pointer moves that reach areas and widgets which send nothing for them
/// do not run the view: their handlers answer them without a declaration.
#[test]
fn pointer_moves_that_send_nothing_do_not_declare() {
    let mut driven = Driven::new(ROOT, (), |_, ui| {
        ui.keyed("area", |ui| {
            ui.event_area(
                Style::default()
                    .width(Length::Px(100.0))
                    .height(Length::Px(100.0)),
                AreaBuilder::new(EventArea::pointer()).on_event(|_| None),
                |_| {},
            );
        });
        ui.keyed("widget", |ui| {
            ui.widget(
                Style::default(),
                WidgetBuilder::new(|_: &WidgetInput| CustomWidget {
                    size: Size::new(100.0, 100.0),
                    input: EventArea::pointer(),
                    ..CustomWidget::default()
                }),
            );
        });
    });
    // The widget is told the size it was laid out at first.
    driven.frame();
    for path in ["area", "widget"] {
        let at = centre(&driven.context, &[path]);
        for dx in [0.0, 5.0, 10.0] {
            driven.context.event(Event::pointer_moved(Point {
                x: at.x + dx,
                y: at.y,
            }));
            let stats = driven.frame();
            assert!(!stats.declared, "{path}: a move declared");
        }
    }
}

#[test]
fn an_event_that_reaches_an_area_asks_for_a_frame() {
    // Nothing under the pointer reacts to a press, so the area's handler is
    // the only thing waiting, and it runs at the next declaration.
    fn view(_: &Seen, ui: &mut Ui<'_, Action<Seen>>) {
        ui.event_area(
            Style::default()
                .width(Length::Px(200.0))
                .height(Length::Px(200.0)),
            AreaBuilder::new(EventArea::pointer().capturing()).on_event(outer_event),
            |ui| ui.label("Inert"),
        );
    }
    let mut driven = Driven::new(ROOT, Seen::default(), view);
    driven
        .context
        .event(Event::pointer_moved(Point { x: 50.0, y: 50.0 }));
    driven.frame();
    assert!(driven.context.event(Event::pointer_down()));
    driven.frame();
    assert!(driven.context.event(Event::pointer_up()));
}

#[derive(Default)]
struct Note {
    area: EventArea,
    heard: Vec<UiEvent>,
    clicks: usize,
}

const ORDER: &str = "Order 4711 shipped";

fn heard(event: UiEvent) -> Option<Action<Note>> {
    Some(act(move |s: &mut Note| s.heard.push(event.clone())))
}

/// A selectable label and a button inside an area that watches the pointer.
fn note(state: &Note, ui: &mut Ui<'_, Action<Note>>) {
    ui.keyed("area", |ui| {
        ui.event_area(
            Style::default().padding(4.0),
            AreaBuilder::new(state.area).on_event(heard),
            |ui| {
                ui.keyed("note", |ui| ui.label(Label::new(ORDER).selectable()));
                ui.keyed("press", |ui| {
                    ui.button(
                        Button::new("Press")
                            .enabled(true)
                            .on_click(act(|s: &mut Note| s.clicks += 1)),
                    );
                });
            },
        );
    });
}

/// Just inside the cell of the ninth character of the label, in "4711".
fn on_the_word(context: &Context) -> Point {
    let (rect, size) = context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Text {
                rect,
                text,
                font_size,
                ..
            } if text == ORDER => Some((*rect, *font_size)),
            Primitive::StyledText {
                rect, text, style, ..
            } if text == ORDER => Some((*rect, style.font_size)),
            _ => None,
        })
        .expect("the label is drawn");
    Point {
        x: rect.x + 8.0 * size * 0.6 + 1.0,
        y: rect.y + size * 0.7,
    }
}

#[test]
fn a_double_click_on_a_label_in_an_area_selects_the_word_and_the_area_hears_both_presses() {
    // Two clicks `gap` milliseconds apart: where they were, what the area
    // heard, what the label has selected and how often the button was clicked.
    let two_clicks = |gap: u64| {
        let mut driven = Driven::new(
            ROOT,
            Note {
                area: EventArea::pointer(),
                ..Note::default()
            },
            note,
        );
        let at = on_the_word(&driven.context);
        for when in [0, gap] {
            driven.context.set_now(Duration::from_millis(when));
            click(&mut driven.context, at);
        }
        driven.frame();
        let selected = driven.context.selected_text().map(str::to_owned);
        (
            at,
            driven.state().heard.clone(),
            selected,
            driven.state().clicks,
        )
    };
    let (at, quick, word, clicks) = two_clicks(100);
    let (_, slow, caret, slow_clicks) = two_clicks(1000);

    // The press ends at the label and the area still hears both presses, and
    // that they were a double click.
    let click = [heard_moved(at), heard_down(at), heard_up(at)];
    assert_eq!(slow, [click.clone(), click].concat());
    let double = UiEvent::DoubleClick {
        position: at,
        modifiers: Modifiers::default(),
    };
    assert_eq!(quick, [slow, vec![double]].concat());
    assert_eq!(word.as_deref(), Some("4711"));
    assert_eq!(caret.as_deref(), Some(""));
    assert_eq!((clicks, slow_clicks), (0, 0));
}

#[test]
fn an_area_sees_a_tap_of_a_finger() {
    let mut driven = Driven::new(
        ROOT,
        Seen {
            outer_area: EventArea::pointer(),
            ..Seen::default()
        },
        page,
    );
    let button = centre(&driven.context, &["outer", "inner", "press"]);
    for phase in [TouchPhase::Started, TouchPhase::Ended] {
        driven.context.event(Event::Touch {
            id: 1,
            phase,
            position: button,
            force: None,
            pen: None,
        });
    }
    driven.frame();
    assert_eq!(driven.state().clicks, 1);
    assert!(
        driven.state().outer.contains(&heard_down(button))
            && driven.state().outer.contains(&heard_up(button)),
        "{:?}",
        driven.state().outer
    );
}

fn ctrl() -> Modifiers {
    Modifiers {
        control: true,
        ..Modifiers::default()
    }
}

/// Moves to `position`, then presses and releases `button`.
fn click_with(context: &mut Context, position: Point, button: PointerButton, modifiers: Modifiers) {
    context.event(Event::PointerMoved {
        position,
        modifiers,
    });
    context.event(Event::PointerDown { button, modifiers });
    context.event(Event::PointerUp { button, modifiers });
}

#[test]
fn an_area_hears_the_modifiers_held_for_a_click_a_move_and_a_wheel_step() {
    let area = EventArea {
        pointer: true,
        scroll: true,
        ..EventArea::default()
    };
    let mut driven = Driven::new(
        ROOT,
        Seen {
            outer_area: area,
            ..Seen::default()
        },
        page,
    );
    let button = centre(&driven.context, &["outer", "inner", "press"]);
    click_with(&mut driven.context, button, PointerButton::Primary, ctrl());
    driven.context.event(Event::Scroll {
        delta_x: 0.0,
        delta_y: 12.0,
        modifiers: ctrl(),
    });
    driven.frame();

    // Ctrl does not change what the button does.
    assert_eq!(driven.state().clicks, 1);
    let held = |position| UiEvent::PointerMoved {
        position,
        modifiers: ctrl(),
    };
    assert_eq!(
        driven.state().outer,
        [
            held(button),
            UiEvent::PointerDown {
                position: button,
                button: PointerButton::Primary,
                modifiers: ctrl(),
            },
            UiEvent::PointerUp {
                position: button,
                button: PointerButton::Primary,
                modifiers: ctrl(),
            },
            UiEvent::Scroll {
                delta_x: 0.0,
                delta_y: 12.0,
                modifiers: ctrl(),
            },
        ]
    );
}

#[test]
fn a_middle_click_reaches_an_area_and_presses_nothing() {
    let mut driven = Driven::new(
        ROOT,
        Seen {
            outer_area: EventArea::pointer(),
            ..Seen::default()
        },
        page,
    );
    let button = centre(&driven.context, &["outer", "inner", "press"]);
    let field = centre(&driven.context, &["outer", "inner", "field"]);
    click_with(
        &mut driven.context,
        button,
        PointerButton::Middle,
        Modifiers::default(),
    );
    // Nor does it take the focus, or the press away from a button.
    click_with(
        &mut driven.context,
        field,
        PointerButton::Secondary,
        Modifiers::default(),
    );
    driven.frame();
    assert_eq!(driven.state().clicks, 0);
    assert_eq!(driven.context.focused(), None);

    let down = |position, button| UiEvent::PointerDown {
        position,
        button,
        modifiers: Modifiers::default(),
    };
    assert!(
        driven
            .state()
            .outer
            .contains(&down(button, PointerButton::Middle))
    );
    assert!(
        driven
            .state()
            .outer
            .contains(&down(field, PointerButton::Secondary))
    );
    assert!(driven.state().outer.contains(&UiEvent::PointerUp {
        position: button,
        button: PointerButton::Middle,
        modifiers: Modifiers::default(),
    }));

    // The primary button works as before.
    click(&mut driven.context, button);
    driven.frame();
    assert_eq!(driven.state().clicks, 1);
}

#[test]
fn another_button_does_not_end_a_press_that_is_held() {
    let mut driven = Driven::new(
        ROOT,
        Seen {
            outer_area: EventArea::pointer(),
            ..Seen::default()
        },
        page,
    );
    let button = centre(&driven.context, &["outer", "inner", "press"]);
    driven.context.event(Event::pointer_moved(button));
    driven.context.event(Event::pointer_down());
    click_with(
        &mut driven.context,
        button,
        PointerButton::Forward,
        Modifiers::default(),
    );
    driven.context.event(Event::pointer_up());
    driven.frame();
    assert_eq!(driven.state().clicks, 1);
}

#[test]
fn a_button_other_than_the_primary_one_is_nothing_without_an_area() {
    let mut driven = Driven::new(ROOT, Seen::default(), page);
    let button = centre(&driven.context, &["outer", "inner", "press"]);
    driven.context.event(Event::pointer_moved(button));
    for event in [PointerButton::Middle, PointerButton::Secondary] {
        let (button, modifiers) = (event, Modifiers::default());
        assert!(
            !driven
                .context
                .event(Event::PointerDown { button, modifiers })
        );
        assert!(!driven.context.event(Event::PointerUp { button, modifiers }));
    }
    driven.frame();
    assert_eq!(driven.state().clicks, 0);
}

#[test]
fn an_area_in_a_window_with_its_own_title_bar_hears_all_but_the_edges() {
    let mut driven = Driven::new(
        ROOT,
        Seen {
            outer_area: EventArea {
                pointer: true,
                scroll: true,
                ..EventArea::default()
            },
            ..Seen::default()
        },
        |state, ui| {
            // First, so that the area starts where the window does.
            page(state, ui);
            // Which also lays the edges of the window over everything else.
            ui.keyed("bar", |ui| ui.title_bar(Style::default(), |_| {}));
        },
    );
    // The edges are placed from the size of the frame before.
    driven.frame();
    let button = centre(&driven.context, &["outer", "inner", "press"]);
    click(&mut driven.context, button);
    driven.context.event(Event::scroll(0.0, 12.0));
    driven.frame();
    assert_eq!(driven.state().clicks, 1);
    assert_eq!(
        driven.state().outer,
        [
            heard_moved(button),
            heard_down(button),
            heard_up(button),
            UiEvent::Scroll {
                delta_x: 0.0,
                delta_y: 12.0,
                modifiers: Modifiers::default(),
            },
        ]
    );

    // A press on an edge pulls the window and reaches nothing under it.
    let edge = Point {
        x: 2.0,
        y: button.y,
    };
    let heard = driven.state().outer.len();
    click(&mut driven.context, edge);
    driven.frame();
    assert_eq!(driven.state().outer.len(), heard);
    assert_eq!(
        driven.context.take_window_commands(),
        [WindowCommand::Resize(ResizeEdge::West)]
    );
}

/// An area around a list of the size given, which scrolls.
fn list_in_an_area(state: &Seen, ui: &mut Ui<'_, Action<Seen>>, width: Length, height: Length) {
    ui.keyed("outer", |ui| {
        ui.event_area(
            Style::default().width(width).height(height),
            AreaBuilder::new(state.outer_area).on_event(outer_event),
            |ui| {
                ui.keyed("list", |ui| {
                    let whole = Length::Percent(1.0);
                    ui.scroll(Style::default().width(whole).height(whole), |ui| {
                        for n in 0..40 {
                            ui.keyed(n.to_string(), |ui| ui.label(format!("Row {n}")));
                        }
                    });
                });
            },
        );
    });
}

/// The same over the whole window.
fn whole_window(state: &Seen, ui: &mut Ui<'_, Action<Seen>>) {
    list_in_an_area(state, ui, Length::Percent(1.0), Length::Percent(1.0));
}

fn offset(context: &Context, path: &[&str]) -> f32 {
    let list = context.node(context.find(path).unwrap()).unwrap();
    list.scroll.unwrap().offset
}

#[test]
fn an_area_hears_the_pointer_beside_a_dialog_that_is_not_modal_but_not_on_it() {
    let mut driven = Driven::new(
        ROOT,
        Seen {
            outer_area: EventArea::pointer(),
            ..Seen::default()
        },
        |state, ui| {
            whole_window(state, ui);
            ui.dialog(
                "find",
                true,
                DialogOptions::new("Find")
                    .modal(false)
                    .width(Length::Px(100.0)),
                on(|_: &mut Seen, _: bool| {}),
                |_| {},
            );
        },
    );
    let beside = Point { x: 20.0, y: 150.0 };
    let panel = Point { x: 150.0, y: 150.0 };
    click(&mut driven.context, beside);
    click(&mut driven.context, panel);
    driven.frame();
    assert_eq!(
        driven.state().outer,
        [heard_moved(beside), heard_down(beside), heard_up(beside)]
    );
}

#[test]
fn an_area_hears_the_pointer_between_two_toasts_but_not_on_one() {
    let mut driven = Driven::new(
        Size::new(600.0, 300.0),
        Seen {
            outer_area: EventArea::pointer(),
            ..Seen::default()
        },
        whole_window,
    );
    for text in ["First", "Second"] {
        driven.context.push_toast(Toast::new(text).sticky());
    }
    driven.frame();
    // Past their slide into place.
    driven.context.set_now(Duration::from_secs(1));
    driven.frame();
    let upper = bounds(&driven.context, &["$toasts", "1"]);
    let lower = bounds(&driven.context, &["$toasts", "2"]);
    let bottom = upper.y + upper.height;
    assert!(bottom < lower.y, "{upper:?} {lower:?}");
    let between = Point {
        x: upper.x + 40.0,
        y: (bottom + lower.y) / 2.0,
    };
    click(&mut driven.context, between);
    click(
        &mut driven.context,
        Point {
            x: between.x,
            y: upper.y + 4.0,
        },
    );
    driven.frame();
    assert_eq!(
        driven.state().outer,
        [heard_moved(between), heard_down(between), heard_up(between)]
    );
}

#[test]
fn a_wheel_on_the_edge_of_the_window_goes_to_the_area_there_before_the_list_in_it() {
    let wheel = EventArea {
        scroll: true,
        ..EventArea::default()
    };
    let mut driven = Driven::new(
        ROOT,
        Seen {
            outer_area: wheel.capturing().consuming(),
            ..Seen::default()
        },
        |state, ui| {
            whole_window(state, ui);
            ui.resize_frame(6.0);
        },
    );
    // The edges are placed from the size of the frame before.
    driven.frame();
    let edge = Point { x: 2.0, y: 150.0 };
    driven.context.event(Event::pointer_moved(edge));
    let hovered = driven.context.hovered().unwrap();
    assert_eq!(driven.context.resize_grip(hovered), Some(ResizeEdge::West));
    driven.context.event(Event::scroll(0.0, 12.0));
    driven.frame();
    assert_eq!(
        driven.state().outer,
        [UiEvent::Scroll {
            delta_x: 0.0,
            delta_y: 12.0,
            modifiers: Modifiers::default(),
        }]
    );
    assert_eq!(offset(&driven.context, &["outer", "list"]), 0.0);
}

#[test]
fn an_area_in_a_dialog_taller_than_the_window_hears_all_but_a_press_on_the_edges() {
    let mut driven = Driven::new(
        ROOT,
        Seen {
            outer_area: EventArea {
                pointer: true,
                scroll: true,
                ..EventArea::default()
            },
            ..Seen::default()
        },
        |state, ui| {
            ui.dialog(
                "tall",
                true,
                DialogOptions::new(""),
                on(|_: &mut Seen, _: bool| {}),
                |ui| list_in_an_area(state, ui, Length::Px(200.0), Length::Px(400.0)),
            );
            ui.resize_frame(6.0);
        },
    );
    driven.frame();
    let area = ["$dialog:tall", "$panel", "outer"];
    let top = bounds(&driven.context, &area).y;
    assert!(top < 0.0, "it reaches past the window: {top}");

    let edge = Point { x: 150.0, y: 2.0 };
    click(&mut driven.context, edge);
    driven.frame();
    assert_eq!(
        driven.context.take_window_commands(),
        [WindowCommand::Resize(ResizeEdge::North)]
    );
    assert!(driven.state().outer.is_empty());

    // The wheel is not for the edge, and goes on to what lies under it.
    driven.context.event(Event::scroll(0.0, 12.0));
    driven.frame();
    assert_eq!(
        driven.state().outer,
        [UiEvent::Scroll {
            delta_x: 0.0,
            delta_y: 12.0,
            modifiers: Modifiers::default(),
        }]
    );
    let list = ["$dialog:tall", "$panel", "outer", "list"];
    assert_eq!(offset(&driven.context, &list), 12.0);
}

/// A title bar with a custom widget in it that hears the pointer, but leaves
/// a press on it to the bar.
fn widget_in_a_title_bar(_: &Pressed, ui: &mut Ui<'_, Action<Pressed>>) {
    ui.keyed("bar", |ui| {
        ui.title_bar(Style::default(), |ui| {
            ui.keyed("widget", |ui| {
                ui.widget(
                    Style::default(),
                    WidgetBuilder::new(|_: &WidgetInput| CustomWidget {
                        size: Size::new(40.0, 20.0),
                        input: EventArea::pointer(),
                        ..CustomWidget::default()
                    })
                    .on_event(|event| {
                        Some(act(move |s: &mut Pressed| s.heard.push(event.clone())))
                    }),
                );
            });
        });
    });
}

#[test]
fn a_widget_in_a_title_bar_is_let_go_of_when_a_press_on_it_moves_the_window() {
    let mut driven = Driven::new(ROOT, Pressed::default(), widget_in_a_title_bar);
    let widget = centre(&driven.context, &["bar", "widget"]);
    driven.context.event(Event::pointer_moved(widget));
    driven.context.event(Event::pointer_down());
    assert_eq!(driven.context.take_window_commands(), [WindowCommand::Drag]);
    // The platform has the pointer from here on, and not every one of them
    // sends the release when the drag is done.
    let elsewhere = Point { x: 150.0, y: 200.0 };
    driven.context.event(Event::pointer_moved(elsewhere));
    driven.frame();
    assert_eq!(
        driven.state().heard,
        [heard_moved(widget), heard_down(widget)]
    );
}

#[test]
fn a_finger_on_a_widget_in_a_title_bar_stays_with_it_until_it_lifts() {
    let mut driven = Driven::new(ROOT, Pressed::default(), widget_in_a_title_bar);
    let widget = centre(&driven.context, &["bar", "widget"]);
    let elsewhere = Point { x: 150.0, y: 200.0 };
    for (phase, position) in [
        (TouchPhase::Started, widget),
        (TouchPhase::Moved, elsewhere),
        (TouchPhase::Ended, elsewhere),
    ] {
        driven.context.event(Event::Touch {
            id: 1,
            phase,
            position,
            force: None,
            pen: None,
        });
    }
    driven.frame();
    let heard = &driven.state().heard;
    assert!(heard.contains(&heard_moved(elsewhere)), "{heard:?}");
    assert_eq!(heard.last(), Some(&heard_up(elsewhere)));
}

/// Press on `at`, and the window loses the focus before the release.
fn press_and_lose_focus(driven: &mut Driven<Seen>, at: Point) {
    driven.context.event(Event::pointer_moved(at));
    driven.context.event(Event::pointer_down());
    driven.context.event(Event::FocusLost);
    driven.frame();
}

#[test]
fn an_area_around_a_pressed_button_hears_the_end_when_the_focus_is_lost() {
    let mut driven = Driven::new(
        ROOT,
        Seen {
            outer_area: EventArea::pointer(),
            ..Seen::default()
        },
        page,
    );
    let button = centre(&driven.context, &["outer", "inner", "press"]);
    press_and_lose_focus(&mut driven, button);
    let heard = [heard_moved(button), heard_down(button), heard_up(button)];
    assert_eq!(driven.state().outer, heard);
    assert_eq!(driven.state().clicks, 0);
    // With nothing held there is nothing to end.
    driven.context.event(Event::FocusLost);
    driven.frame();
    assert_eq!(driven.state().outer, heard);
    // The release that comes after all reaches what is under the pointer, and
    // clicks nothing.
    driven.context.event(Event::pointer_moved(button));
    driven.context.event(Event::pointer_up());
    driven.frame();
    assert_eq!(driven.state().outer.last(), Some(&heard_up(button)));
    assert_eq!(driven.state().clicks, 0);
}

#[test]
fn a_widget_that_drags_stops_when_the_focus_is_lost() {
    let view = |_: &Seen, ui: &mut Ui<'_, Action<Seen>>| {
        ui.keyed("dial", |ui| {
            ui.widget(
                Style::default(),
                WidgetBuilder::new(|_: &WidgetInput| CustomWidget {
                    size: Size::new(80.0, 80.0),
                    input: EventArea::pointer(),
                    ..CustomWidget::default()
                })
                .on_event(outer_event),
            );
        });
    };
    let mut driven = Driven::new(ROOT, Seen::default(), view);
    let dial = centre(&driven.context, &["dial"]);
    press_and_lose_focus(&mut driven, dial);
    let local = Point { x: 40.0, y: 40.0 };
    assert_eq!(
        driven.state().outer,
        [heard_moved(local), heard_down(local), heard_up(local)]
    );
}

#[derive(Default)]
struct Asked {
    open: bool,
    heard: Vec<UiEvent>,
    clicks: usize,
}

/// A widget that hears the pointer and a button in an area that does, both
/// beneath a dialog that is open or not.
fn asked(state: &Asked, ui: &mut Ui<'_, Action<Asked>>) {
    let hear = |event: UiEvent| Some(act(move |s: &mut Asked| s.heard.push(event.clone())));
    ui.keyed("dial", |ui| {
        ui.widget(
            Style::default(),
            WidgetBuilder::new(|_: &WidgetInput| CustomWidget {
                size: Size::new(80.0, 80.0),
                input: EventArea::pointer(),
                ..CustomWidget::default()
            })
            .on_event(hear),
        );
    });
    ui.keyed("area", |ui| {
        ui.event_area(
            Style::default(),
            AreaBuilder::new(EventArea::pointer()).on_event(hear),
            |ui| {
                ui.keyed("press", |ui| {
                    let press = Button::new("Press").enabled(true);
                    ui.button(press.on_click(act(|s: &mut Asked| s.clicks += 1)));
                });
            },
        );
    });
    let dialog = DialogOptions::default();
    ui.dialog("ask", state.open, dialog, |_| act(|_| {}), |_| {});
}

/// The drag went on beneath the dialog, and the release dropped it there.
#[test]
fn a_modal_dialog_that_opens_ends_a_press_beneath_it() {
    let paths: [(&[&str], bool); 3] = [
        (&["dial"], false),
        (&["dial"], true),
        (&["area", "press"], false),
    ];
    for (path, finger) in paths {
        let mut driven = Driven::new(ROOT, Asked::default(), asked);
        let from = centre(&driven.context, path);
        let event = |driven: &mut Driven<Asked>, phase: TouchPhase, position: Point| {
            if finger {
                driven.context.event(Event::Touch {
                    id: 1,
                    phase,
                    position,
                    force: None,
                    pen: None,
                });
                return;
            }
            driven.context.event(Event::pointer_moved(position));
            match phase {
                TouchPhase::Started => driven.context.event(Event::pointer_down()),
                TouchPhase::Ended => driven.context.event(Event::pointer_up()),
                _ => false,
            };
        };
        event(&mut driven, TouchPhase::Started, from);
        driven.frame();
        assert!(matches!(
            driven.state().heard.last(),
            Some(UiEvent::PointerDown { .. })
        ));
        driven.state_mut().open = true;
        driven.frame();
        event(&mut driven, TouchPhase::Moved, from);
        driven.frame();
        let heard = driven.state().heard.clone();
        assert!(
            matches!(heard.last(), Some(UiEvent::PointerUp { .. })),
            "{path:?}, finger {finger}: {heard:?}"
        );
        event(&mut driven, TouchPhase::Ended, from);
        driven.frame();
        assert_eq!(driven.state().heard, heard, "{path:?}, finger {finger}");
        assert_eq!(driven.state().clicks, 0);
    }
}

/// The dialog leaves the caption buttons to be pressed, and what is around
/// them beneath it hears no more of that than of any other press.
#[test]
fn an_area_beneath_a_modal_dialog_hears_nothing_of_a_press_on_a_caption_button() {
    let state = Seen {
        outer_area: EventArea::pointer(),
        ..Seen::default()
    };
    let mut driven = Driven::new(ROOT, state, |state, ui| {
        ui.keyed("outer", |ui| {
            ui.event_area(
                Style::default(),
                AreaBuilder::new(state.outer_area).on_event(outer_event),
                |ui| {
                    ui.keyed("bar", |ui| {
                        ui.title_bar(Style::default(), |ui| {
                            ui.window_buttons(|_| act(|s: &mut Seen| s.clicks += 1));
                        });
                    });
                },
            );
        });
        ui.dialog(
            "ask",
            true,
            DialogOptions::default(),
            |_| act(|_| {}),
            |_| {},
        );
    });
    let bar = driven.context.find(&["outer", "bar"]).unwrap();
    let bar = driven.context.node(bar).unwrap().bounds;
    let close = Point {
        x: bar.x + bar.width - 10.0,
        y: bar.y + bar.height / 2.0,
    };
    click(&mut driven.context, close);
    // Nor of one that moves while it is held.
    driven.context.event(Event::pointer_down());
    driven.context.event(Event::pointer_moved(Point {
        x: close.x + 1.0,
        ..close
    }));
    driven.context.event(Event::pointer_up());
    driven.frame();
    assert_eq!(driven.state().clicks, 2);
    assert_eq!(driven.state().outer, []);
}

#[test]
fn an_area_the_press_did_not_reach_hears_no_end_when_the_focus_is_lost() {
    for modal in [false, true] {
        let view = move |state: &Seen, ui: &mut Ui<'_, Action<Seen>>| {
            if modal {
                page(state, ui);
                ui.keyed("dialog", |ui| {
                    ui.dialog(
                        "ask",
                        true,
                        DialogOptions::new("Ask"),
                        on(|_: &mut Seen, _: bool| {}),
                        |_| {},
                    );
                });
            } else {
                ui.enabled(false, |ui| page(state, ui));
            }
        };
        let state = Seen {
            outer_area: EventArea::pointer(),
            ..Seen::default()
        };
        let mut driven = Driven::new(ROOT, state, view);
        press_and_lose_focus(&mut driven, Point { x: 10.0, y: 10.0 });
        assert_eq!(driven.state().outer, [], "modal: {modal}");
    }
}

#[derive(Default)]
struct Regions {
    dialog: bool,
    declared: std::cell::Cell<usize>,
    hovered: std::cell::Cell<bool>,
    focused: std::cell::Cell<bool>,
    keyboard: std::cell::Cell<bool>,
}

/// A padded region with two buttons, and a button outside it.
fn region_page(state: &Regions, ui: &mut Ui<'_, Action<Regions>>) {
    state.declared.set(state.declared.get() + 1);
    state.keyboard.set(ui.focus_from_keyboard());
    ui.keyed("page", |ui| {
        ui.column(Style::default(), |ui| {
            ui.keyed("region", |ui| {
                let region = ui.region(Style::default().padding(20.0).gap(10.0), |ui| {
                    ui.keyed("a", |ui| ui.button("A"));
                    ui.keyed("b", |ui| ui.button("B"));
                });
                state.hovered.set(region.hovered());
                state.focused.set(region.focused());
            });
            ui.keyed("out", |ui| ui.button("Outside"));
            ui.dialog(
                "modal",
                state.dialog,
                DialogOptions::default(),
                |_| act(|_: &mut Regions| {}),
                |ui| ui.label("Modal"),
            );
        });
    });
}

fn regions() -> Driven<Regions> {
    Driven::new(ROOT, Regions::default(), region_page)
}

fn point_at(driven: &mut Driven<Regions>, point: Point) -> bool {
    driven.context.event(Event::pointer_moved(point));
    let declared = driven.frame().declared;
    // What a declaration reads settles within a frame.
    driven.frame();
    declared
}

#[test]
fn a_region_is_hovered_over_its_children_and_its_own_empty_area() {
    let mut driven = regions();
    let edge = {
        let b = bounds(&driven.context, &["page", "region"]);
        Point {
            x: b.x + 2.0,
            y: b.y + 2.0,
        }
    };
    assert!(point_at(&mut driven, edge), "entering declares");
    assert!(driven.state().hovered.get());
    let a = centre(&driven.context, &["page", "region", "a"]);
    let b = centre(&driven.context, &["page", "region", "b"]);
    let declarations = driven.state().declared.get();
    assert!(!point_at(&mut driven, a));
    assert!(!point_at(&mut driven, b));
    assert_eq!(driven.state().declared.get(), declarations);
    assert!(driven.state().hovered.get());
    let out = centre(&driven.context, &["page", "out"]);
    assert!(point_at(&mut driven, out), "leaving declares");
    assert!(!driven.state().hovered.get());
    point_at(&mut driven, a);
    driven.context.event(Event::PointerLeft);
    driven.frame();
    assert!(!driven.state().hovered.get());
}

#[test]
fn a_region_is_not_hovered_through_a_dialog() {
    let mut driven = regions();
    let a = centre(&driven.context, &["page", "region", "a"]);
    point_at(&mut driven, a);
    assert!(driven.state().hovered.get());
    driven.state_mut().dialog = true;
    driven.frame();
    driven.frame();
    assert!(!driven.state().hovered.get());
}

#[test]
fn a_region_is_focused_while_the_keyboard_is_anywhere_inside() {
    let mut driven = regions();
    assert!(!driven.state().focused.get());
    key(&mut driven.context, Key::Tab);
    driven.frame();
    assert!(driven.state().focused.get());
    // Tab is input no handler answers, so it runs the view in any case.
    key(&mut driven.context, Key::Tab);
    driven.frame();
    assert!(driven.state().focused.get(), "A to B");
    key(&mut driven.context, Key::Tab);
    driven.frame();
    assert!(!driven.state().focused.get());
}

#[test]
fn a_press_and_a_key_are_told_apart() {
    let mut driven = regions();
    assert!(driven.state().keyboard.get(), "true before any input");
    let out = centre(&driven.context, &["page", "out"]);
    click(&mut driven.context, out);
    driven.frame();
    assert!(!driven.state().keyboard.get());
    key(&mut driven.context, Key::Tab);
    driven.frame();
    assert!(driven.state().keyboard.get());
}

#[test]
fn a_press_on_nothing_is_enough_to_ask_for_a_frame() {
    let mut driven = regions();
    driven
        .context
        .event(Event::pointer_moved(Point { x: 290.0, y: 290.0 }));
    driven.frame();
    assert!(driven.context.event(Event::pointer_down()));
}

#[test]
fn a_region_inside_a_memo_is_declared_again() {
    let mut driven = Driven::new(ROOT, Regions::default(), |state, ui| {
        ui.memo(&(), Style::default(), |ui| region_page(state, ui));
    });
    let a = {
        let b = support::labelled(&driven.context, Role::Button, "A");
        Point {
            x: b.x + b.width / 2.0,
            y: b.y + b.height / 2.0,
        }
    };
    point_at(&mut driven, a);
    assert!(driven.state().hovered.get());
}

#[test]
fn a_popover_anchored_in_a_region_is_part_of_it() {
    let mut driven = Driven::new(ROOT, Regions::default(), |state, ui| {
        ui.keyed("region", |ui| {
            let region = ui.region(Style::default(), |ui| {
                ui.keyed("a", |ui| ui.button("A"));
                ui.popover(
                    true,
                    PopoverOptions::default(),
                    |_| act(|_: &mut Regions| {}),
                    |ui| {
                        ui.button("In");
                    },
                );
            });
            state.hovered.set(region.hovered());
            state.focused.set(region.focused());
        });
    });
    driven.frame();
    let inside = support::labelled(&driven.context, Role::Button, "In");
    let region = bounds(&driven.context, &["region"]);
    let at = Point {
        x: inside.x + inside.width / 2.0,
        y: inside.y + inside.height / 2.0,
    };
    assert!(at.y > region.y + region.height, "outside its box");
    point_at(&mut driven, at);
    assert!(driven.state().hovered.get());
    assert!(driven.state().focused.get(), "a popover takes the focus");
}

#[derive(Default)]
struct Hovers {
    heard: Vec<bool>,
    events: usize,
    clicks: usize,
    gone: bool,
    top: f32,
}

fn hover_page(state: &Hovers, ui: &mut Ui<'_, Action<Hovers>>) {
    ui.keyed("page", |ui| {
        ui.scroll(
            Style::default()
                .width(Length::Px(200.0))
                .height(Length::Px(200.0)),
            |ui| {
                ui.keyed("spacer", |ui| {
                    ui.column(Style::default().height(Length::Px(state.top)), |_| {});
                });
                if !state.gone {
                    ui.keyed("area", |ui| {
                        ui.event_area(
                            Style::default().padding(10.0),
                            AreaBuilder::new(EventArea::pointer())
                                .on_hover(|inside| act(move |s: &mut Hovers| s.heard.push(inside))),
                            |ui| {
                                ui.keyed("a", |ui| {
                                    ui.button(
                                        Button::new("A")
                                            .on_click(act(|s: &mut Hovers| s.clicks += 1)),
                                    );
                                });
                                ui.keyed("b", |ui| ui.button("B"));
                            },
                        );
                    });
                }
                ui.keyed("tail", |ui| {
                    ui.column(Style::default().height(Length::Px(600.0)), |_| {});
                });
            },
        );
    });
}

fn hovers(top: f32) -> Driven<Hovers> {
    let state = Hovers {
        top,
        ..Hovers::default()
    };
    Driven::new(ROOT, state, hover_page)
}

fn move_to(driven: &mut Driven<Hovers>, path: &[&str]) {
    let at = centre(&driven.context, path);
    driven.context.event(Event::pointer_moved(at));
    driven.frame();
}

const A: &[&str] = &["page", "area", "a"];
const B: &[&str] = &["page", "area", "b"];

#[test]
fn an_area_hears_the_pointer_enter_and_leave_once() {
    let mut driven = hovers(0.0);
    move_to(&mut driven, A);
    assert_eq!(driven.state().heard, [true]);
    let at = centre(&driven.context, B);
    driven.context.event(Event::pointer_moved(at));
    assert!(!driven.frame().declared, "a move between children");
    assert_eq!(driven.state().heard, [true]);
    driven
        .context
        .event(Event::pointer_moved(Point { x: 290.0, y: 290.0 }));
    driven.frame();
    assert_eq!(driven.state().heard, [true, false]);
}

#[test]
fn an_area_with_only_on_hover_keeps_nothing_from_its_widgets() {
    let mut driven = hovers(0.0);
    let at = centre(&driven.context, A);
    click(&mut driven.context, at);
    driven.frame();
    assert_eq!(driven.state().clicks, 1);
}

#[test]
fn the_window_losing_the_pointer_is_a_leave() {
    let mut driven = hovers(0.0);
    move_to(&mut driven, A);
    driven.context.event(Event::PointerLeft);
    driven.frame();
    move_to(&mut driven, A);
    driven.context.event(Event::FocusLost);
    driven.frame();
    assert_eq!(driven.state().heard, [true, false, true, false]);
}

#[test]
fn content_that_moves_under_a_resting_pointer_is_heard() {
    let mut driven = hovers(0.0);
    move_to(&mut driven, A);
    driven.context.event(Event::Scroll {
        delta_x: 0.0,
        delta_y: 150.0,
        modifiers: Modifiers::default(),
    });
    driven.frame();
    driven.frame();
    assert_eq!(driven.state().heard, [true, false]);
    // And back, this time by a relayout.
    driven.state_mut().top = 0.0;
    driven.context.event(Event::Scroll {
        delta_x: 0.0,
        delta_y: -150.0,
        modifiers: Modifiers::default(),
    });
    driven.frame();
    driven.frame();
    driven.state_mut().top = 150.0;
    driven.frame();
    driven.frame();
    assert_eq!(driven.state().heard, [true, false, true, false]);
}

#[test]
fn a_removed_area_says_nothing_and_a_finger_does_not_hover() {
    let mut driven = hovers(0.0);
    let at = centre(&driven.context, A);
    for phase in [TouchPhase::Started, TouchPhase::Moved, TouchPhase::Ended] {
        driven.context.event(Event::Touch {
            id: 1,
            phase,
            position: at,
            force: None,
            pen: None,
        });
        driven.frame();
    }
    assert!(
        driven.state().heard.is_empty(),
        "{:?}",
        driven.state().heard
    );
    move_to(&mut driven, A);
    driven.state_mut().gone = true;
    driven.frame();
    driven.frame();
    assert_eq!(driven.state().heard, [true]);
}

#[test]
fn on_hover_works_beside_on_event() {
    let mut driven = Driven::new(
        ROOT,
        Hovers::default(),
        |_, ui: &mut Ui<'_, Action<Hovers>>| {
            ui.keyed("area", |ui| {
                ui.event_area(
                    Style::default().padding(10.0),
                    AreaBuilder::new(EventArea::pointer())
                        .on_event(|_| Some(act(|s: &mut Hovers| s.events += 1)))
                        .on_hover(|inside| act(move |s: &mut Hovers| s.heard.push(inside))),
                    |ui| {
                        ui.keyed("a", |ui| ui.button("A"));
                    },
                );
            });
        },
    );
    move_to(&mut driven, &["area", "a"]);
    assert_eq!(driven.state().heard, [true]);
    assert_eq!(driven.state().events, 1);
}
