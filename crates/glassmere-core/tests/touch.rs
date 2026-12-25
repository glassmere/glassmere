mod support;

use glassmere_core::app::Action;
use glassmere_core::{
    AreaBuilder, Button, CustomWidget, DialogOptions, DragPayload, DragSourceBuilder,
    DropTargetBuilder, EventArea, GestureBuilder, PopoverOptions, Semantics, Toast, UiEvent,
    WidgetBuilder, WidgetInput,
};
use glassmere_core::{
    Context, DiagnosticKind, DropKind, Event, GridMsg, ItemId, Label, Length, ListModel, ListState,
    MenuItem, MonospaceMeasurer, NumberOptions, Style, TextEdit, TouchPhase, Ui,
    VirtualListOptions,
};
use glassmere_scene::{Point, Primitive, Rect, Size};
use glassmere_widgets::UiWidgets;
use std::time::Duration;
use support::{Driven, act, center, click, heard_down, heard_moved, heard_up, on};

const ROOT: Size = Size::new(600.0, 500.0);

fn sized(width: f32, height: f32) -> Style {
    Style::default()
        .width(Length::Px(width))
        .height(Length::Px(height))
}

fn touch(context: &mut Context, id: u64, phase: TouchPhase, position: Point) -> bool {
    context.event(Event::Touch {
        id,
        phase,
        position,
        force: None,
        pen: None,
    })
}

fn at(x: f32, y: f32) -> Point {
    Point { x, y }
}

#[derive(Default)]
struct Page {
    clicks: usize,
    menu: Option<usize>,
    dropped: Option<DragPayload>,
    left: f64,
    right: f64,
}

/// A button, two sliders, a context area with a drag source and a drop
/// target, and a scroll view over a tall list of buttons.
fn page(state: &Page, ui: &mut Ui<'_, Action<Page>>) {
    ui.keyed("top", |ui| {
        ui.row(Style::default().gap(20.0), |ui| {
            ui.keyed("tap", |ui| {
                ui.button(
                    Button::new("Tap")
                        .enabled(true)
                        .style(sized(100.0, 40.0))
                        .on_click(act(|s: &mut Page| s.clicks += 1)),
                );
            });
            ui.keyed("left", |ui| {
                ui.column(sized(200.0, 40.0), |ui| {
                    ui.keyed("slider", |ui| {
                        ui.slider(
                            "Left",
                            state.left,
                            0.0..=100.0,
                            1.0,
                            on(|s: &mut Page, value: f64| s.left = value),
                        );
                    });
                });
            });
            ui.keyed("right", |ui| {
                ui.column(sized(200.0, 40.0), |ui| {
                    ui.keyed("slider", |ui| {
                        ui.slider(
                            "Right",
                            state.right,
                            0.0..=100.0,
                            1.0,
                            on(|s: &mut Page, value: f64| s.right = value),
                        );
                    });
                });
            });
        });
    });
    let items = [MenuItem::new("Copy"), MenuItem::new("Paste")];
    ui.keyed("area", |ui| {
        ui.context_menu(
            &items,
            sized(400.0, 80.0),
            on(|s: &mut Page, index: usize| s.menu = Some(index)),
            |ui| {
                ui.keyed("cards", |ui| {
                    ui.row(Style::default().gap(20.0), |ui| {
                        ui.keyed("card", |ui| {
                            ui.drag_source(
                                sized(100.0, 60.0),
                                DragSourceBuilder::new("Card", DragPayload::Text("hello".into())),
                                |ui| {
                                    ui.label("Card");
                                },
                            );
                        });
                        ui.keyed("bin", |ui| {
                            ui.drop_target(
                                sized(100.0, 60.0),
                                DropTargetBuilder::new("Bin", DropKind::Text).on_drop(on(
                                    |s: &mut Page, payload: DragPayload| {
                                        s.dropped = Some(payload);
                                    },
                                )),
                                |_| {},
                            );
                        });
                    });
                });
            },
        );
    });
    ui.keyed("list", |ui| {
        ui.scroll(sized(300.0, 200.0), |ui| {
            for index in 0..40 {
                ui.keyed(format!("row{index}"), |ui| {
                    ui.button(
                        Button::new("Row")
                            .enabled(true)
                            .style(sized(280.0, 40.0))
                            .on_click(act(|s: &mut Page| s.clicks += 100)),
                    );
                });
            }
        });
    });
}

fn offset(context: &Context) -> f32 {
    let list = context.find(&["list"]).unwrap();
    context.node(list).unwrap().scroll.unwrap().offset
}

#[test]
fn contacts_are_listed_in_the_order_of_their_ids() {
    let mut context = Context::new();
    for id in (1..=16).rev() {
        touch(&mut context, id, TouchPhase::Started, at(1.0, 1.0));
    }
    let ids: Vec<u64> = context.touches().map(|contact| contact.0).collect();
    assert_eq!(ids, (1..=16).collect::<Vec<_>>());
}

#[test]
fn a_tap_activates_and_leaves_no_hover_behind() {
    let mut driven = Driven::new(ROOT, Page::default(), page);
    let button = center(&driven.context, &["top", "tap"]);
    assert!(touch(&mut driven.context, 1, TouchPhase::Started, button));
    assert_eq!(driven.context.touches().count(), 1);
    // A little wobble is still a tap.
    touch(
        &mut driven.context,
        1,
        TouchPhase::Moved,
        at(button.x + 4.0, button.y + 3.0),
    );
    touch(&mut driven.context, 1, TouchPhase::Ended, button);
    driven.frame();
    assert_eq!(driven.state().clicks, 1);
    assert_eq!(driven.context.touches().count(), 0);
    // The mouse was never there.
    assert_eq!(driven.context.hovered(), None);
    assert_eq!(driven.context.captured(), None);
}

#[test]
fn a_moving_press_pans_without_activating_and_keeps_going_after_release() {
    let mut driven = Driven::new(ROOT, Page::default(), page);
    let start = center(&driven.context, &["list", "row2"]);
    driven.context.set_now(Duration::ZERO);
    touch(&mut driven.context, 1, TouchPhase::Started, start);
    // Sixty pixels up in sixty milliseconds.
    for step in 1..=6u64 {
        driven.context.set_now(Duration::from_millis(step * 10));
        touch(
            &mut driven.context,
            1,
            TouchPhase::Moved,
            at(start.x, start.y - 10.0 * step as f32),
        );
    }
    assert_eq!(
        offset(&driven.context),
        60.0,
        "the content follows the finger"
    );
    touch(
        &mut driven.context,
        1,
        TouchPhase::Ended,
        at(start.x, start.y - 60.0),
    );
    driven.frame();
    assert_eq!(driven.state().clicks, 0, "a pan is not a tap");
    assert!(driven.context.animating(), "the fling wants frames");

    // A thousand pixels per second, decaying: it slows down and then stops.
    let mut travelled = Vec::new();
    for frame in 1..=200u64 {
        driven
            .context
            .set_now(Duration::from_millis(60 + frame * 16));
        let before = offset(&driven.context);
        driven.frame();
        travelled.push(offset(&driven.context) - before);
        if !driven.context.animating() {
            break;
        }
    }
    assert!(!driven.context.animating(), "a fling ends by itself");
    assert!(travelled.len() > 60, "{}", travelled.len());
    // Scrolling a page for a second repaints it every frame, and that is the
    // framework's doing, not a mistake of the app's.
    assert!(
        driven
            .context
            .diagnostics()
            .iter()
            .all(|diagnostic| diagnostic.kind != DiagnosticKind::Repaint),
        "{:?}",
        driven.context.diagnostics()
    );
    assert!(travelled[0] > 10.0 && travelled[0] < 20.0, "{travelled:?}");
    assert!(travelled[5] < travelled[0], "{travelled:?}");
    let total = offset(&driven.context) - 60.0;
    // Speed times the decay constant, less the tail below the minimum speed.
    assert!((280.0..=325.0).contains(&total), "{total}");
    assert_eq!(driven.state().clicks, 0);
}

#[test]
fn a_touch_stops_a_fling_and_reduced_motion_never_starts_one() {
    let fling = |driven: &mut Driven<Page>| {
        let start = center(&driven.context, &["list", "row2"]);
        driven.context.set_now(Duration::ZERO);
        touch(&mut driven.context, 1, TouchPhase::Started, start);
        for step in 1..=6u64 {
            driven.context.set_now(Duration::from_millis(step * 10));
            touch(
                &mut driven.context,
                1,
                TouchPhase::Moved,
                at(start.x, start.y - 10.0 * step as f32),
            );
        }
        touch(
            &mut driven.context,
            1,
            TouchPhase::Ended,
            at(start.x, start.y - 60.0),
        );
        driven.frame();
        start
    };
    let mut driven = Driven::new(ROOT, Page::default(), page);
    let start = fling(&mut driven);
    assert!(driven.context.animating());
    touch(&mut driven.context, 2, TouchPhase::Started, start);
    assert!(!driven.context.animating(), "a finger catches the content");

    // So does the wheel, and so does a press of the mouse.
    for stop in [Event::scroll(0.0, 1.0), Event::pointer_down()] {
        let mut driven = Driven::new(ROOT, Page::default(), page);
        let start = fling(&mut driven);
        assert!(driven.context.animating());
        driven.context.event(Event::pointer_moved(start));
        driven.context.event(stop);
        assert!(!driven.context.animating());
    }

    let mut driven = Driven::new(ROOT, Page::default(), page);
    driven.context.set_reduced_motion(true);
    fling(&mut driven);
    assert!(!driven.context.animating());
    assert_eq!(offset(&driven.context), 60.0);
}

#[test]
fn a_resting_press_on_a_drag_source_picks_it_up_and_a_moving_one_does_not() {
    let mut driven = Driven::new(ROOT, Page::default(), page);
    let card = center(&driven.context, &["area", "cards", "card"]);
    let bin = center(&driven.context, &["area", "cards", "bin"]);
    // Moving at once is a pan, even from a drag source.
    driven.context.set_now(Duration::ZERO);
    touch(&mut driven.context, 1, TouchPhase::Started, card);
    touch(&mut driven.context, 1, TouchPhase::Moved, bin);
    touch(&mut driven.context, 1, TouchPhase::Ended, bin);
    driven.frame();
    assert_eq!(driven.state().dropped, None);

    driven.context.set_now(Duration::from_secs(10));
    touch(&mut driven.context, 1, TouchPhase::Started, card);
    driven.context.set_now(Duration::from_millis(10_500));
    driven.frame();
    assert!(
        driven.context.find(&["area", "$popup"]).is_none(),
        "a drag, not the menu"
    );
    touch(&mut driven.context, 1, TouchPhase::Moved, bin);
    touch(&mut driven.context, 1, TouchPhase::Ended, bin);
    driven.frame();
    assert_eq!(
        driven.state().dropped,
        Some(DragPayload::Text("hello".into()))
    );
}

#[test]
fn two_fingers_move_two_sliders_and_a_second_finger_cannot_steal_one() {
    let mut driven = Driven::new(ROOT, Page::default(), page);
    let left = driven
        .context
        .node(driven.context.find(&["top", "left", "slider"]).unwrap())
        .unwrap()
        .bounds;
    let right = driven
        .context
        .node(driven.context.find(&["top", "right", "slider"]).unwrap())
        .unwrap()
        .bounds;
    let middle = |bounds: Rect, share: f32| {
        at(
            bounds.x + bounds.width * share,
            bounds.y + bounds.height / 2.0,
        )
    };
    touch(
        &mut driven.context,
        1,
        TouchPhase::Started,
        middle(left, 0.1),
    );
    touch(
        &mut driven.context,
        2,
        TouchPhase::Started,
        middle(right, 0.1),
    );
    // Interleaved, as a host delivers them. Far beyond the slop: a slider
    // follows the finger instead of panning.
    touch(&mut driven.context, 1, TouchPhase::Moved, middle(left, 0.5));
    touch(
        &mut driven.context,
        2,
        TouchPhase::Moved,
        middle(right, 0.9),
    );
    touch(
        &mut driven.context,
        1,
        TouchPhase::Moved,
        middle(left, 0.25),
    );
    driven.frame();
    // The thumb is inset by `SLIDER_INSET` at both ends of the track.
    let value = |bounds: Rect, share: f32| {
        let inset = glassmere_core::kernel::SLIDER_INSET;
        f64::from(((bounds.width * share - inset) / (bounds.width - 2.0 * inset) * 100.0).round())
    };
    assert_eq!(driven.state().left, value(left, 0.25));
    assert_eq!(driven.state().right, value(right, 0.9));
    assert_ne!(driven.state().left, driven.state().right);

    // A third finger lands on the left slider, which is taken: it does nothing.
    touch(
        &mut driven.context,
        3,
        TouchPhase::Started,
        middle(left, 0.8),
    );
    touch(&mut driven.context, 3, TouchPhase::Moved, middle(left, 0.7));
    touch(&mut driven.context, 3, TouchPhase::Ended, middle(left, 0.7));
    driven.frame();
    assert_eq!(driven.state().left, value(left, 0.25));

    // The mouse is one more pointer, and it never saw any of this.
    assert_eq!(driven.context.captured(), None);
    touch(
        &mut driven.context,
        1,
        TouchPhase::Ended,
        middle(left, 0.25),
    );
    touch(
        &mut driven.context,
        2,
        TouchPhase::Cancelled,
        middle(right, 0.9),
    );
    assert_eq!(driven.context.touches().count(), 0);
}

fn gone(_: &Page, ui: &mut Ui<'_, Action<Page>>) {
    ui.label("gone");
}

#[test]
fn losing_focus_or_the_pressed_node_drops_the_contact_safely() {
    let mut driven = Driven::new(ROOT, Page::default(), page);
    let button = center(&driven.context, &["top", "tap"]);
    touch(&mut driven.context, 1, TouchPhase::Started, button);
    // The whole page goes away while the finger is down.
    driven.set_view(gone);
    driven.frame();
    touch(
        &mut driven.context,
        1,
        TouchPhase::Moved,
        at(button.x + 50.0, button.y),
    );
    touch(
        &mut driven.context,
        1,
        TouchPhase::Ended,
        at(button.x + 50.0, button.y),
    );
    driven.set_view(page);
    driven.frame();
    assert_eq!(driven.state().clicks, 0);

    touch(&mut driven.context, 2, TouchPhase::Started, button);
    driven.context.event(Event::FocusLost);
    assert_eq!(driven.context.touches().count(), 0);
    driven.frame();
    assert_eq!(driven.state().clicks, 0);
}

#[derive(Default)]
struct Field {
    typed: String,
}

fn field(state: &Field, ui: &mut Ui<'_, Action<Field>>) {
    ui.keyed("field", |ui| {
        ui.text_input(
            "Field",
            &state.typed,
            on(|s: &mut Field, text: String| s.typed = text),
        );
    });
}

#[test]
fn a_rest_or_a_second_tap_in_text_selects_a_word_and_the_drag_extends_it() {
    fn selected(context: &Context, text: &str) -> Option<String> {
        let node = context.node(context.find(&["field"]).unwrap()).unwrap();
        node.text_selection
            .filter(|selection| selection.anchor != selection.cursor)
            .map(|selection| text[selection.range()].to_owned())
    }
    let mut driven = Driven::new(
        ROOT,
        Field {
            typed: String::from("alpha beta gamma"),
        },
        field,
    );
    let bounds = driven
        .context
        .node(driven.context.find(&["field"]).unwrap())
        .unwrap()
        .bounds;
    // The first word begins at the start edge, wherever the text is measured.
    let start = at(bounds.x + 2.0, bounds.y + bounds.height / 2.0);
    let along = |across: f32| at(bounds.x + 2.0 + across, bounds.y + bounds.height / 2.0);

    // Resting in the text selects the word under the finger, without a menu.
    driven.context.set_now(Duration::ZERO);
    touch(&mut driven.context, 1, TouchPhase::Started, start);
    driven.context.set_now(Duration::from_millis(600));
    driven.frame();
    assert_eq!(
        selected(&driven.context, &driven.state().typed).as_deref(),
        Some("alpha")
    );
    assert!(
        driven.context.find(&["field", "$popup"]).is_none(),
        "no menu"
    );

    // Dragging on from there extends the selection instead of panning.
    touch(
        &mut driven.context,
        1,
        TouchPhase::Moved,
        along(bounds.width / 2.0),
    );
    driven.frame();
    let extended = selected(&driven.context, &driven.state().typed).unwrap_or_default();
    assert!(
        extended.starts_with("alpha") && extended.len() > 5,
        "{extended}"
    );
    touch(
        &mut driven.context,
        1,
        TouchPhase::Ended,
        along(bounds.width / 2.0),
    );
    driven.frame();

    // A second tap selects the word under it as well.
    driven.context.set_now(Duration::from_millis(2000));
    for when in [2000, 2100] {
        driven.context.set_now(Duration::from_millis(when));
        touch(&mut driven.context, 2, TouchPhase::Started, start);
        touch(&mut driven.context, 2, TouchPhase::Ended, start);
    }
    driven.frame();
    assert_eq!(
        selected(&driven.context, &driven.state().typed).as_deref(),
        Some("alpha")
    );
    // And typing replaces what was selected, which is the point of it.
    driven
        .context
        .event(Event::Text(TextEdit::Insert("one".into())));
    driven.frame();
    assert_eq!(driven.state().typed, "one beta gamma");
}

/// The rest moves the keyboard by the clock, and no event follows it.
#[test]
fn a_finger_that_rests_in_a_field_has_the_one_before_send_its_number() {
    type Both = (f64, String);
    let mut driven = Driven::new(ROOT, (1.0, "words".into()), |state: &Both, ui| {
        ui.keyed("number", |ui| {
            let set = on(|state: &mut Both, number: f64| state.0 = number);
            ui.number_input("Number", state.0, NumberOptions::default(), set);
        });
        ui.keyed("text", |ui| {
            let set = on(|state: &mut Both, text: String| state.1 = text);
            ui.text_input("Text", &state.1, set);
        });
    });
    let number = center(&driven.context, &["number", "$field"]);
    click(&mut driven.context, number);
    for edit in [TextEdit::SelectAll, TextEdit::Insert("5".into())] {
        driven.context.event(Event::Text(edit));
    }
    let text = center(&driven.context, &["text"]);
    touch(&mut driven.context, 1, TouchPhase::Started, text);
    driven.frame();
    assert_eq!(driven.state().0, 1.0, "it may still pan");
    driven.context.set_now(Duration::from_millis(600));
    driven.frame();
    assert_eq!(driven.context.focused(), driven.context.find(&["text"]));
    assert_eq!(driven.state().0, 5.0);
}

#[test]
fn a_resting_press_opens_the_context_menu_and_does_not_click() {
    let mut driven = Driven::new(ROOT, Page::default(), page);
    let bin = center(&driven.context, &["area", "cards", "bin"]);
    driven.context.set_now(Duration::from_secs(1));
    touch(&mut driven.context, 1, TouchPhase::Started, bin);
    assert_eq!(
        driven.context.next_wake(),
        Some(Duration::from_millis(1500)),
        "the host is asked to come back"
    );
    driven.context.set_now(Duration::from_millis(1400));
    driven.frame();
    assert!(
        driven.context.find(&["area", "$popup"]).is_none(),
        "not yet"
    );
    // One batch at the wake opens the menu and declares it.
    driven.context.set_now(Duration::from_millis(1500));
    driven.frame();
    assert!(driven.context.find(&["area", "$popup"]).is_some());
    assert_eq!(driven.context.next_wake(), None);
    // Lifting the finger neither closes the menu nor clicks what is under it.
    touch(&mut driven.context, 1, TouchPhase::Ended, bin);
    driven.frame();
    assert!(driven.context.find(&["area", "$popup"]).is_some());
    assert_eq!(driven.state().clicks, 0);
    // A tap on an item chooses it.
    let popup = driven.context.find(&["area", "$popup"]).unwrap();
    let popup = driven.context.node(popup).unwrap().bounds;
    let item = at(popup.x + 20.0, popup.y + popup.height * 0.75);
    touch(&mut driven.context, 2, TouchPhase::Started, item);
    touch(&mut driven.context, 2, TouchPhase::Ended, item);
    driven.frame();
    assert_eq!(driven.state().menu, Some(1));
}

/// The menu acts on the row under the finger, and what was selected before is
/// another one.
#[test]
fn a_resting_press_on_a_row_selects_it_for_the_menu_it_opens() {
    let state = (ListState::default(), None);
    let mut driven = Driven::new(ROOT, state, |state: &(ListState, Option<ItemId>), ui| {
        let delete = on(|s: &mut (ListState, Option<ItemId>), _: usize| s.1 = s.0.selected());
        ui.keyed("menu", |ui| {
            ui.context_menu(&[MenuItem::new("Delete")], Style::default(), delete, |ui| {
                ui.keyed("list", |ui| {
                    let select = on(|s: &mut (ListState, Option<ItemId>), what: GridMsg| {
                        if let GridMsg::Select(id) = what {
                            s.0.select(Some(id));
                        }
                    });
                    ui.virtual_list(&Many, &state.0, VirtualListOptions::default(), select);
                });
            });
        });
    });
    let row = |context: &Context, index: usize| {
        center(context, &["menu", "list", &format!("item-{index}")])
    };
    let first = row(&driven.context, 1);
    tap(&mut driven.context, 1, first, 0);
    driven.frame();
    assert_eq!(driven.state().0.selected(), Some(ItemId(1)));
    let other = row(&driven.context, 3);
    touch(&mut driven.context, 2, TouchPhase::Started, other);
    driven.frame();
    driven.context.set_now(Duration::from_secs(1));
    driven.frame();
    touch(&mut driven.context, 2, TouchPhase::Ended, other);
    driven.frame();
    assert_eq!(driven.state().0.selected(), Some(ItemId(3)));
    let delete = support::labelled(&driven.context, glassmere_core::Role::MenuItem, "Delete");
    let delete = at(delete.x + 5.0, delete.y + delete.height / 2.0);
    tap(&mut driven.context, 3, delete, 2000);
    driven.frame();
    assert_eq!(driven.state().1, Some(ItemId(3)));
}

const NOTE: &str = "Order 4711 shipped";

fn shown_note() -> Context {
    let mut context = Context::new();
    context.run(ROOT, &mut MonospaceMeasurer, |ui| {
        ui.keyed("note", |ui| ui.label(Label::new(NOTE).selectable()));
    });
    context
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
            } if text == NOTE => Some((*rect, *font_size)),
            Primitive::StyledText {
                rect, text, style, ..
            } if text == NOTE => Some((*rect, style.font_size)),
            _ => None,
        })
        .expect("the label is drawn");
    at(rect.x + 8.0 * size * 0.6 + 1.0, rect.y + size * 0.7)
}

fn tap(context: &mut Context, id: u64, position: Point, milliseconds: u64) {
    context.set_now(Duration::from_millis(milliseconds));
    touch(context, id, TouchPhase::Started, position);
    context.set_now(Duration::from_millis(milliseconds + 10));
    touch(context, id, TouchPhase::Ended, position);
}

#[test]
fn a_touch_after_a_mouse_double_click_is_a_single_press() {
    let mut context = shown_note();
    let word = on_the_word(&context);
    for when in [0, 100] {
        context.set_now(Duration::from_millis(when));
        context.event(Event::pointer_moved(word));
        context.event(Event::pointer_down());
        context.event(Event::pointer_up());
    }
    assert_eq!(context.selected_text(), Some("4711"));
    // The same spot a moment later, with a finger: it places a caret, as a
    // touch always has.
    tap(&mut context, 1, word, 200);
    assert_eq!(context.selected_text(), Some(""));
}

#[test]
fn three_taps_in_a_label_select_a_word_and_never_the_paragraph() {
    let mut context = shown_note();
    let word = on_the_word(&context);
    tap(&mut context, 1, word, 0);
    assert_eq!(context.selected_text(), Some(""));
    tap(&mut context, 2, word, 100);
    assert_eq!(context.selected_text(), Some("4711"));
    // A third tap starts a new pair.
    tap(&mut context, 3, word, 200);
    assert_eq!(context.selected_text(), Some(""));
}

struct Many;

impl ListModel for Many {
    fn len(&self) -> usize {
        10_000
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        Some(id.0 as usize)
    }
    fn label(&self, index: usize) -> String {
        format!("Row {index}")
    }
}

/// The offset moves by the clock, and the list declares its rows by it.
#[test]
fn a_fling_over_a_virtual_list_keeps_the_rows_in_view_declared() {
    let mut driven = Driven::new(ROOT, (), |_, ui: &mut Ui<'_, Action<()>>| {
        ui.keyed("list", |ui| {
            let options = VirtualListOptions {
                row_height: 30.0,
                ..VirtualListOptions::default()
            };
            ui.virtual_list(&Many, &ListState::default(), options, |_| {
                act(|_: &mut ()| {})
            });
        });
    });
    let start = center(&driven.context, &["list"]);
    driven.context.set_now(Duration::ZERO);
    touch(&mut driven.context, 1, TouchPhase::Started, start);
    for step in 1..=6u64 {
        driven.context.set_now(Duration::from_millis(step * 10));
        let to = at(start.x, start.y - 25.0 * step as f32);
        touch(&mut driven.context, 1, TouchPhase::Moved, to);
        driven.frame();
    }
    let lifted = at(start.x, start.y - 150.0);
    touch(&mut driven.context, 1, TouchPhase::Ended, lifted);
    let offset = |driven: &Driven<()>| {
        let list = driven.context.find(&["list"]).unwrap();
        driven.context.node(list).unwrap().scroll.unwrap().offset
    };
    for frame in 1..=300u64 {
        driven
            .context
            .set_now(Duration::from_millis(60 + frame * 16));
        driven.frame();
        let first = (offset(&driven) / 30.0) as usize;
        for index in first..first + 8 {
            let row = format!("item-{index}");
            assert!(
                driven.context.find(&["list", &row]).is_some(),
                "frame {frame}: row {index} is in view and not declared"
            );
        }
        if !driven.context.animating() {
            break;
        }
    }
    assert!(offset(&driven) > 600.0, "it flung: {}", offset(&driven));
}

/// A fling moves the rows under a mouse that rests over the list: the row it
/// is over is the one that shows it, as when every row is painted again.
#[test]
fn a_fling_under_a_resting_mouse_moves_the_hover_to_the_row_there() {
    let view = |_: &(), ui: &mut Ui<'_, Action<()>>| {
        ui.keyed("list", |ui| {
            let options = VirtualListOptions {
                row_height: 30.0,
                ..VirtualListOptions::default()
            };
            ui.virtual_list(&Many, &ListState::default(), options, |_| {
                act(|_: &mut ()| {})
            });
        });
    };
    let (mut kept, mut fresh) = (Driven::new(ROOT, (), view), Driven::new(ROOT, (), view));
    let start = center(&kept.context, &["list"]);
    let mut frames = 0;
    let mut hovered = std::collections::HashSet::new();
    let mut both = |change: &dyn Fn(&mut Context)| {
        for driven in [&mut kept, &mut fresh] {
            change(&mut driven.context);
        }
        // There and back leaves the look as it was and every node to paint.
        fresh.context.set_high_contrast(true);
        fresh.context.set_high_contrast(false);
        kept.frame();
        fresh.frame();
        frames += 1;
        assert_eq!(kept.context.scene(), fresh.context.scene(), "{frames}");
        hovered.insert(kept.context.hovered());
        kept.context.animating()
    };
    both(&|context| {
        context.set_now(Duration::ZERO);
        context.event(Event::pointer_moved(at(start.x - 100.0, start.y - 100.0)));
        touch(context, 1, TouchPhase::Started, start);
    });
    for step in 1..=6u64 {
        both(&|context| {
            context.set_now(Duration::from_millis(step * 10));
            let to = at(start.x, start.y - 25.0 * step as f32);
            touch(context, 1, TouchPhase::Moved, to);
        });
    }
    both(&|context| {
        touch(context, 1, TouchPhase::Ended, at(start.x, start.y - 150.0));
    });
    for frame in 1..=300u64 {
        if !both(&|context| context.set_now(Duration::from_millis(60 + frame * 16))) {
            break;
        }
    }
    assert!(hovered.len() > 10, "the rows went by under the mouse");
}

#[test]
fn a_pan_that_leaves_the_scroll_area_it_started_in_still_moves_it() {
    let mut driven = Driven::new(ROOT, Page::default(), page);
    let start = center(&driven.context, &["list", "row0"]);
    let top = at(start.x, start.y - 100.0);
    let list = driven.context.find(&["list"]).unwrap();
    assert!(top.y < driven.context.node(list).unwrap().bounds.y);
    driven.context.set_now(Duration::ZERO);
    touch(&mut driven.context, 1, TouchPhase::Started, start);
    for step in 1..=5u64 {
        driven.context.set_now(Duration::from_millis(step * 10));
        let to = at(start.x, start.y - 20.0 * step as f32);
        touch(&mut driven.context, 1, TouchPhase::Moved, to);
        driven.frame();
    }
    assert_eq!(offset(&driven.context), 100.0);
    touch(&mut driven.context, 1, TouchPhase::Ended, top);
    for frame in 1..=20u64 {
        driven
            .context
            .set_now(Duration::from_millis(50 + frame * 16));
        driven.frame();
    }
    assert!(offset(&driven.context) > 150.0, "and it flings on");
}

/// The list came to lie where the finger had gone down, and took the rest of
/// the pan and the fling.
#[test]
fn a_pan_of_a_page_goes_on_past_a_list_in_it() {
    let mut driven = Driven::new(ROOT, (), |_: &(), ui| {
        ui.keyed("page", |ui| {
            ui.scroll(sized(400.0, 500.0), |ui| {
                ui.spacer(sized(300.0, 400.0).shrink(0.0));
                ui.keyed("list", |ui| {
                    ui.scroll(sized(300.0, 200.0).shrink(0.0), |ui| {
                        ui.spacer(sized(200.0, 2000.0).shrink(0.0));
                    });
                });
                ui.spacer(sized(300.0, 3000.0).shrink(0.0));
            });
        });
    });
    let offsets = |driven: &Driven<()>| {
        [&["page"][..], &["page", "list"]].map(|path| {
            let id = driven.context.find(path).unwrap();
            driven.context.node(id).unwrap().scroll.unwrap().offset
        })
    };
    driven.context.set_now(Duration::ZERO);
    touch(
        &mut driven.context,
        1,
        TouchPhase::Started,
        at(100.0, 350.0),
    );
    for step in 1..=15u8 {
        let now = Duration::from_millis(u64::from(step) * 10);
        driven.context.set_now(now);
        let to = at(100.0, 350.0 - 20.0 * f32::from(step));
        touch(&mut driven.context, 1, TouchPhase::Moved, to);
        driven.frame();
    }
    assert_eq!(offsets(&driven), [300.0, 0.0]);
    touch(&mut driven.context, 1, TouchPhase::Ended, at(100.0, 50.0));
    driven.context.set_now(Duration::from_millis(400));
    driven.frame();
    let [page, list] = offsets(&driven);
    assert!(page > 500.0, "{page}");
    assert_eq!(list, 0.0);
}

#[derive(Default)]
struct Form {
    first: String,
    second: String,
    heard: Vec<UiEvent>,
}

/// Two fields and a button above rows, in a column that scrolls.
fn form(state: &Form, ui: &mut Ui<'_, Action<Form>>) {
    ui.keyed("page", |ui| {
        ui.scroll(sized(300.0, 200.0), |ui| {
            ui.keyed("first", |ui| {
                ui.text_input(
                    "First",
                    &state.first,
                    on(|s: &mut Form, text: String| s.first = text),
                );
            });
            ui.keyed("second", |ui| {
                ui.text_input(
                    "Second",
                    &state.second,
                    on(|s: &mut Form, text: String| s.second = text),
                );
            });
            ui.keyed("button", |ui| {
                ui.button(Button::new("Press").on_click(act(|_: &mut Form| {})));
            });
            for index in 0..30 {
                ui.keyed(format!("row{index}"), |ui| ui.label("row"));
            }
        });
    });
}

fn drag(context: &mut Context, from: Point, dx: f32, dy: f32) {
    touch(context, 9, TouchPhase::Started, from);
    for step in 1..=6 {
        let part = step as f32 / 6.0;
        touch(
            context,
            9,
            TouchPhase::Moved,
            at(from.x + dx * part, from.y + dy * part),
        );
    }
    touch(context, 9, TouchPhase::Ended, at(from.x + dx, from.y + dy));
}

#[test]
fn a_pan_leaves_the_keyboard_and_the_caret_where_they_were() {
    let mut driven = Driven::new(
        ROOT,
        Form {
            first: "alpha".into(),
            second: "beta gamma".into(),
            ..Form::default()
        },
        form,
    );
    driven.context.set_reduced_motion(true);
    let first = center(&driven.context, &["page", "first"]);
    touch(&mut driven.context, 1, TouchPhase::Started, first);
    touch(&mut driven.context, 1, TouchPhase::Ended, first);
    driven.frame();
    let kept = driven.context.find(&["page", "first"]);
    assert_eq!(driven.context.focused(), kept, "a tap takes the keyboard");

    for target in ["second", "button"] {
        let path = ["page", target];
        let before = driven
            .context
            .node(driven.context.find(&path).unwrap())
            .unwrap()
            .text_selection;
        let from = center(&driven.context, &path);
        drag(&mut driven.context, from, 0.0, -30.0);
        driven.frame();
        assert_eq!(driven.context.focused(), kept, "panned from {target}");
        let after = driven
            .context
            .node(driven.context.find(&path).unwrap())
            .unwrap()
            .text_selection;
        assert_eq!(after, before, "panned from {target}");
        drag(&mut driven.context, at(from.x, from.y - 30.0), 0.0, 30.0);
        driven.frame();
    }

    // And a tap still takes it.
    let second = center(&driven.context, &["page", "second"]);
    touch(&mut driven.context, 2, TouchPhase::Started, second);
    touch(&mut driven.context, 2, TouchPhase::Ended, second);
    driven.frame();
    assert_eq!(
        driven.context.focused(),
        driven.context.find(&["page", "second"])
    );
}

/// A widget of the application's own over rows, in a column that scrolls.
fn drawn(state: &Form, ui: &mut Ui<'_, Action<Form>>) {
    let _ = state;
    ui.keyed("page", |ui| {
        ui.scroll(sized(300.0, 200.0), |ui| {
            ui.keyed("pad", |ui| {
                ui.widget(
                    Style::default(),
                    WidgetBuilder::new(|_: &WidgetInput| CustomWidget {
                        size: Size::new(200.0, 80.0),
                        semantics: Semantics {
                            label: "pad".into(),
                            ..Semantics::default()
                        },
                        input: EventArea::pointer(),
                        ..CustomWidget::default()
                    })
                    .on_event(|event| Some(act(move |s: &mut Form| s.heard.push(event.clone())))),
                );
            });
            ui.keyed("watched", |ui| {
                ui.event_area(
                    Style::default(),
                    AreaBuilder::new(EventArea::pointer()).on_event(|event| {
                        Some(act(move |s: &mut Form| s.heard.push(event.clone())))
                    }),
                    |ui| {
                        for index in 0..30 {
                            ui.keyed(format!("row{index}"), |ui| ui.label("row"));
                        }
                    },
                );
            });
        });
    });
}

fn scrolled(context: &Context) -> f32 {
    let page = context.find(&["page"]).unwrap();
    context.node(page).unwrap().scroll.unwrap().offset
}

#[test]
fn a_finger_drives_a_widget_that_hears_the_pointer() {
    let mut driven = Driven::new(ROOT, Form::default(), drawn);
    let from = center(&driven.context, &["page", "pad"]);
    drag(&mut driven.context, from, 0.0, -30.0);
    driven.frame();
    let heard = &driven.state().heard;
    assert!(heard.contains(&heard_down(from)), "{heard:?}");
    assert!(
        heard.contains(&heard_moved(at(from.x, from.y - 15.0))),
        "{heard:?}"
    );
    assert!(
        heard.contains(&heard_up(at(from.x, from.y - 30.0))),
        "{heard:?}"
    );
    assert_eq!(scrolled(&driven.context), 0.0, "the page stays put");

    // Taken away by the system, the press still ends.
    touch(&mut driven.context, 1, TouchPhase::Started, from);
    driven.frame();
    let reported = driven.state().heard.len();
    touch(&mut driven.context, 1, TouchPhase::Cancelled, from);
    driven.frame();
    assert_eq!(driven.state().heard[reported..], [heard_up(from)]);
}

#[test]
fn a_pan_over_a_watched_part_pans_and_is_not_a_press_there() {
    let mut driven = Driven::new(ROOT, Form::default(), drawn);
    driven.context.set_reduced_motion(true);
    let row = center(&driven.context, &["page", "watched", "row1"]);
    drag(&mut driven.context, row, 0.0, -30.0);
    driven.frame();
    assert_eq!(scrolled(&driven.context), 30.0);
    assert_eq!(driven.state().heard, []);
}

#[test]
fn a_mouse_drag_stays_with_the_widget_it_started_on() {
    let mut driven = Driven::new(ROOT, Form::default(), drawn);
    let from = center(&driven.context, &["page", "pad"]);
    // Out of the widget, and still inside what scrolls around it.
    let to = at(from.x, from.y + 120.0);
    driven.context.event(Event::pointer_moved(from));
    driven.context.event(Event::pointer_down());
    driven.context.event(Event::pointer_moved(to));
    driven.context.event(Event::pointer_up());
    driven.frame();
    let heard = &driven.state().heard;
    // Relative to the widget, which is at the page's corner.
    assert!(heard.contains(&heard_moved(to)), "{heard:?}");
    assert!(heard.contains(&heard_up(to)), "{heard:?}");
}

/// With nothing around it to hold the press, too.
#[test]
fn a_mouse_drag_stays_with_a_widget_at_the_root() {
    let mut driven = Driven::new(ROOT, Form::default(), |_, ui| {
        ui.keyed("pad", |ui| {
            ui.widget(
                sized(100.0, 100.0),
                WidgetBuilder::new(|_: &WidgetInput| CustomWidget {
                    input: EventArea::pointer(),
                    ..CustomWidget::default()
                })
                .on_event(|event| Some(act(move |s: &mut Form| s.heard.push(event.clone())))),
            );
        });
    });
    let (from, to) = (at(50.0, 50.0), at(50.0, 250.0));
    driven.context.event(Event::pointer_moved(from));
    driven.context.event(Event::pointer_down());
    driven.context.event(Event::pointer_moved(to));
    driven.context.event(Event::pointer_up());
    driven.frame();
    let heard = &driven.state().heard;
    assert!(heard.contains(&heard_moved(to)), "{heard:?}");
    assert!(heard.contains(&heard_up(to)), "{heard:?}");
}

#[test]
fn a_finger_drags_a_scrollbar_thumb_as_the_mouse_does() {
    let mut driven = Driven::new(ROOT, Page::default(), page);
    let list = driven
        .context
        .node(driven.context.find(&["list"]).unwrap())
        .unwrap()
        .bounds;
    let thumb = at(list.x + list.width - 3.0, list.y + 5.0);
    drag(&mut driven.context, thumb, 0.0, 30.0);
    // The thumb goes down with the finger, and the content far further up: a
    // pan would have had nowhere to go from the top.
    assert!(
        offset(&driven.context) > 100.0,
        "{}",
        offset(&driven.context)
    );
}

/// What the embedded simulator is: a picture in an area that keeps the
/// pointer, here in a column that scrolls.
#[test]
fn a_finger_drives_an_area_that_keeps_the_pointer() {
    let mut driven = Driven::new(ROOT, Form::default(), |_, ui| {
        ui.keyed("page", |ui| {
            ui.scroll(sized(300.0, 200.0), |ui| {
                ui.keyed("panel", |ui| {
                    ui.event_area(
                        Style::default(),
                        AreaBuilder::new(EventArea::pointer().capturing().consuming()).on_event(
                            |event| Some(act(move |s: &mut Form| s.heard.push(event.clone()))),
                        ),
                        |ui| {
                            ui.container(sized(300.0, 400.0), |_| {});
                        },
                    );
                });
            });
        });
    });
    let from = at(100.0, 100.0);
    drag(&mut driven.context, from, 0.0, -30.0);
    driven.frame();
    let heard = &driven.state().heard;
    assert!(heard.contains(&heard_down(from)), "{heard:?}");
    assert!(heard.contains(&heard_up(at(100.0, 70.0))), "{heard:?}");
    assert_eq!(scrolled(&driven.context), 0.0);
}

#[test]
fn a_pan_leaves_the_text_being_composed() {
    for target in ["second", "button"] {
        let mut driven = Driven::new(ROOT, Form::default(), form);
        driven.context.set_reduced_motion(true);
        let first = center(&driven.context, &["page", "first"]);
        touch(&mut driven.context, 1, TouchPhase::Started, first);
        touch(&mut driven.context, 1, TouchPhase::Ended, first);
        driven.frame();
        driven.context.event(Event::Text(TextEdit::Preedit {
            text: "にほ".into(),
            selection: Some((6, 6)),
        }));
        driven.frame();
        let from = center(&driven.context, &["page", target]);
        drag(&mut driven.context, from, 0.0, -30.0);
        driven.frame();
        assert!(driven.context.composing_text(), "panned from {target}");
    }
}

#[test]
fn a_press_that_has_only_gone_down_does_not_scroll_the_page() {
    let buttons = |_: &Form, ui: &mut Ui<'_, Action<Form>>| {
        ui.keyed("page", |ui| {
            ui.scroll(sized(300.0, 100.0), |ui| {
                for index in 0..10 {
                    ui.keyed(format!("b{index}"), |ui| {
                        ui.button(Button::new("Press").on_click(act(|_: &mut Form| {})));
                    });
                }
            });
        });
    };
    let mut driven = Driven::new(ROOT, Form::default(), buttons);
    let bounds = |driven: &Driven<Form>, index: usize| {
        let path = ["page", &format!("b{index}")];
        let id = driven.context.find(&path).unwrap();
        driven.context.node(id).unwrap().bounds
    };
    // The first button that sticks out at the bottom.
    let index = (0..10)
        .find(|&index| bounds(&driven, index).y + bounds(&driven, index).height > 100.0)
        .unwrap();
    let before = bounds(&driven, index);
    let on = at(before.x + 10.0, before.y + 4.0);
    touch(&mut driven.context, 1, TouchPhase::Started, on);
    driven.frame();
    assert_eq!(bounds(&driven, index), before, "a finger");
    touch(&mut driven.context, 1, TouchPhase::Cancelled, on);
    driven.context.event(Event::pointer_moved(on));
    driven.context.event(Event::pointer_down());
    driven.frame();
    assert_eq!(bounds(&driven, index), before, "the mouse");
}

#[test]
fn two_fingers_drive_two_widgets_that_scroll_together() {
    let pads = |_: &Form, ui: &mut Ui<'_, Action<Form>>| {
        ui.keyed("page", |ui| {
            ui.scroll(sized(300.0, 200.0), |ui| {
                for name in ["left", "right"] {
                    ui.keyed(name, |ui| {
                        ui.widget(
                            Style::default(),
                            WidgetBuilder::new(|_: &WidgetInput| CustomWidget {
                                size: Size::new(200.0, 80.0),
                                input: EventArea::pointer(),
                                ..CustomWidget::default()
                            })
                            .on_event(|event| {
                                Some(act(move |s: &mut Form| s.heard.push(event.clone())))
                            }),
                        );
                    });
                }
            });
        });
    };
    let mut driven = Driven::new(ROOT, Form::default(), pads);
    let fingers = [(1, "left"), (2, "right")]
        .map(|(id, name)| (id, center(&driven.context, &["page", name])));
    for (id, from) in fingers {
        touch(&mut driven.context, id, TouchPhase::Started, from);
    }
    for (id, from) in fingers {
        touch(
            &mut driven.context,
            id,
            TouchPhase::Moved,
            at(from.x + 20.0, from.y),
        );
    }
    driven.frame();
    let heard = &driven.state().heard;
    // Each pad hears its own finger, in its own coordinates.
    let (down, moved) = (at(100.0, 40.0), at(120.0, 40.0));
    for event in [heard_down(down), heard_moved(moved)] {
        let times = heard.iter().filter(|heard| **heard == event).count();
        assert_eq!(times, 2, "{heard:?}");
    }
}

#[test]
fn a_second_finger_on_a_driven_widget_is_not_heard() {
    let mut driven = Driven::new(ROOT, Form::default(), drawn);
    let from = center(&driven.context, &["page", "pad"]);
    touch(&mut driven.context, 1, TouchPhase::Started, from);
    driven.frame();
    let reported = driven.state().heard.len();
    touch(
        &mut driven.context,
        2,
        TouchPhase::Started,
        at(from.x + 20.0, from.y),
    );
    driven.frame();
    assert_eq!(driven.state().heard.len(), reported);
}

#[derive(Default)]
struct Covered {
    popover: bool,
    dialog: bool,
    heard: Vec<UiEvent>,
}

/// A pad with a popover of the button above it, or a dialog, over it.
fn covered(state: &Covered, ui: &mut Ui<'_, Action<Covered>>) {
    ui.keyed("anchor", |ui| ui.button("Open"));
    ui.keyed("pop", |ui| {
        ui.popover(
            state.popover,
            PopoverOptions::default(),
            |_| act(|_: &mut Covered| {}),
            |ui| {
                ui.keyed("in", |ui| {
                    ui.button(Button::new("In").style(sized(100.0, 100.0)));
                });
            },
        );
    });
    ui.keyed("pad", |ui| {
        ui.widget(
            sized(100.0, 100.0),
            WidgetBuilder::new(|_: &WidgetInput| CustomWidget {
                input: EventArea::pointer(),
                ..CustomWidget::default()
            })
            .on_event(|event| Some(act(move |s: &mut Covered| s.heard.push(event.clone())))),
        );
    });
    ui.dialog(
        "dialog",
        state.dialog,
        DialogOptions::default(),
        |_| act(|_: &mut Covered| {}),
        |ui| ui.label("Dialog"),
    );
}

#[test]
fn what_lies_under_a_layer_hears_nothing_of_the_pointer() {
    for (popover, dialog) in [(true, false), (false, true)] {
        let state = Covered {
            popover,
            dialog,
            heard: Vec::new(),
        };
        let mut driven = Driven::new(ROOT, state, covered);
        let pad = driven.context.find(&["pad"]).unwrap();
        let pad = driven.context.node(pad).unwrap().bounds;
        // Inside the popover where there is one, and on the pad in any case.
        let over = at(pad.x + 20.0, pad.y + 20.0);
        driven.context.event(Event::pointer_moved(over));
        driven.context.event(Event::pointer_down());
        driven.context.event(Event::pointer_up());
        driven.context.event(Event::PointerLeft);
        touch(&mut driven.context, 1, TouchPhase::Started, over);
        touch(&mut driven.context, 1, TouchPhase::Ended, over);
        driven.frame();
        let heard = &driven.state().heard;
        assert!(heard.is_empty(), "popover {popover}: {heard:?}");
    }
}

/// A file drop target and a draggable card in a context menu, all under a
/// popover.
fn buried(_: &Page, ui: &mut Ui<'_, Action<Page>>) {
    ui.keyed("anchor", |ui| ui.button("Open"));
    ui.keyed("pop", |ui| {
        ui.popover(
            true,
            PopoverOptions::default(),
            |_| act(|_: &mut Page| {}),
            |ui| {
                ui.keyed("in", |ui| {
                    ui.button(Button::new("In").style(sized(150.0, 150.0)));
                });
            },
        );
    });
    let items = [MenuItem::new("Copy")];
    ui.keyed("menu", |ui| {
        ui.context_menu(
            &items,
            sized(150.0, 150.0),
            |_| act(|_: &mut Page| {}),
            |ui| {
                ui.drop_target(
                    sized(150.0, 150.0),
                    DropTargetBuilder::new("Bin", DropKind::Text),
                    |ui| {
                        ui.drag_source(
                            sized(150.0, 150.0),
                            DragSourceBuilder::new("Card", DragPayload::Text("hello".into())),
                            |ui| ui.label("Card"),
                        );
                    },
                );
            },
        );
    });
}

#[test]
fn what_lies_under_a_layer_is_not_dragged_dropped_on_or_asked_for_its_menu() {
    let mut driven = Driven::new(ROOT, Page::default(), buried);
    let menu = driven.context.find(&["menu"]).unwrap();
    let menu = driven.context.node(menu).unwrap().bounds;
    // Inside the popover and on all three.
    let over = at(menu.x + 20.0, menu.y + 20.0);
    driven.context.event(Event::pointer_moved(over));
    driven.context.event(Event::pointer_down());
    driven
        .context
        .event(Event::pointer_moved(at(over.x + 30.0, over.y)));
    assert!(driven.context.dragging().is_none(), "dragged");
    driven.context.event(Event::pointer_up());
    assert!(
        !driven.context.event(Event::DropAt {
            position: over,
            payload: DragPayload::Text("hello".into()),
        }),
        "dropped on"
    );
    assert!(!driven.context.event(Event::ContextMenu(over)), "its menu");
}

#[test]
fn a_press_on_a_popover_leaves_the_scrollbar_under_it_alone() {
    let mut driven = Driven::new(ROOT, Page::default(), |_, ui| {
        ui.keyed("list", |ui| {
            ui.scroll(sized(100.0, 200.0), |ui| {
                ui.keyed("anchor", |ui| ui.button("Open"));
                ui.keyed("pop", |ui| {
                    ui.popover(
                        true,
                        PopoverOptions::default(),
                        |_| act(|_: &mut Page| {}),
                        |ui| {
                            ui.keyed("in", |ui| {
                                ui.button(Button::new("In").style(sized(200.0, 150.0)));
                            });
                        },
                    );
                });
                for index in 0..20 {
                    ui.keyed(format!("b{index}"), |ui| ui.button("Row"));
                }
            });
        });
    });
    let list = driven.context.find(&["list"]).unwrap();
    let list = driven.context.node(list).unwrap().bounds;
    // On the track, below the thumb, and under the popover.
    let over = at(list.x + list.width - 3.0, list.y + 120.0);
    driven.context.event(Event::pointer_moved(over));
    driven.context.event(Event::pointer_down());
    driven.context.event(Event::pointer_up());
    driven.frame();
    assert_eq!(offset(&driven.context), 0.0);
}

#[test]
fn a_gesture_area_in_a_popover_is_found_over_one_under_it() {
    let mut driven = Driven::new(ROOT, Form::default(), |_, ui| {
        let area = |name: &'static str| {
            GestureBuilder::new()
                .on_gesture(move |_| act(move |s: &mut Form| s.first = name.to_owned()))
        };
        ui.keyed("anchor", |ui| ui.button("Open"));
        ui.keyed("pop", |ui| {
            ui.popover(
                true,
                PopoverOptions::default(),
                |_| act(|_: &mut Form| {}),
                |ui| ui.gesture_area(sized(150.0, 150.0), area("over"), |_| {}),
            );
        });
        ui.gesture_area(sized(150.0, 150.0), area("under"), |_| {});
    });
    let anchor = driven.context.find(&["anchor"]).unwrap();
    let anchor = driven.context.node(anchor).unwrap().bounds;
    let over = at(40.0, anchor.y + anchor.height + 40.0);
    touch(&mut driven.context, 1, TouchPhase::Started, over);
    driven.frame();
    touch(
        &mut driven.context,
        1,
        TouchPhase::Moved,
        at(over.x + 40.0, over.y),
    );
    driven.frame();
    assert_eq!(driven.state().first, "over");
}

#[test]
fn what_lies_under_a_toast_hears_nothing_of_the_pointer() {
    let mut driven = Driven::new(ROOT, Form::default(), |_, ui| {
        ui.keyed("pad", |ui| {
            ui.widget(
                sized(600.0, 500.0),
                WidgetBuilder::new(|_: &WidgetInput| CustomWidget {
                    input: EventArea::pointer(),
                    ..CustomWidget::default()
                })
                .on_event(|event| Some(act(move |s: &mut Form| s.heard.push(event.clone())))),
            );
        });
    });
    driven.context.push_toast(Toast::new("Saved").sticky());
    driven.frame();
    driven.frame();
    let toast = driven.context.find(&["$toasts", "1"]).unwrap();
    let toast = driven.context.node(toast).unwrap().bounds;
    let over = at(toast.x + 4.0, toast.y + 4.0);
    driven.context.event(Event::pointer_moved(over));
    driven.context.event(Event::pointer_down());
    driven.context.event(Event::pointer_up());
    driven.frame();
    let heard = &driven.state().heard;
    assert!(heard.is_empty(), "{heard:?}");
}

/// A finger that stops before it lifts throws nothing: the speed is that of
/// its last moves, and there are none while it rests.
#[test]
fn a_finger_that_rested_before_lifting_does_not_fling() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("list", |ui| {
            ui.scroll(sized(300.0, 200.0), |ui| {
                ui.keyed("tall", |ui| ui.column(sized(200.0, 3000.0), |_| {}));
            });
        });
    };
    let frame = |context: &mut Context| {
        context.run(ROOT, &mut MonospaceMeasurer, view);
    };
    context.set_now(Duration::ZERO);
    frame(&mut context);
    touch(&mut context, 1, TouchPhase::Started, at(100.0, 150.0));
    for step in 1..=5_u8 {
        context.set_now(Duration::from_millis(u64::from(step) * 10));
        let to = at(100.0, 150.0 - f32::from(step) * 20.0);
        touch(&mut context, 1, TouchPhase::Moved, to);
    }
    context.set_now(Duration::from_secs(1));
    touch(&mut context, 1, TouchPhase::Ended, at(100.0, 50.0));
    frame(&mut context);
    let tall = |context: &Context| {
        let id = context.find(&["list", "tall"]).unwrap();
        context.node(id).unwrap().bounds.y
    };
    let rested = tall(&context);
    context.set_now(Duration::from_millis(1100));
    frame(&mut context);
    assert!((tall(&context) - rested).abs() < 0.1, "it flung");
}

/// Two taps on two widgets are no double tap, however near they land: the
/// field tapped second keeps its caret and selects no word.
#[test]
fn taps_on_two_widgets_are_not_a_double_tap() {
    let mut app = Driven::new(ROOT, String::from("hello world"), |text, ui| {
        ui.keyed("button", |ui| {
            ui.button(Button::new("Above").style(sized(100.0, 20.0)));
        });
        ui.keyed("field", |ui| {
            ui.column(sized(200.0, 40.0), |ui| {
                ui.text_input(
                    "Greeting",
                    text,
                    on(|state: &mut String, text: String| *state = text),
                );
            });
        });
    });
    let bounds = |app: &Driven<String>, key: &str| {
        let id = app.context.find(&[key]).unwrap();
        app.context.node(id).unwrap().bounds
    };
    let button = bounds(&app, "button");
    let above = at(20.0, button.y + button.height - 2.0);
    let below = at(20.0, bounds(&app, "field").y + 10.0);
    for point in [above, below] {
        touch(&mut app.context, 1, TouchPhase::Started, point);
        touch(&mut app.context, 1, TouchPhase::Ended, point);
        app.frame();
    }
    app.context.event(Event::Text(TextEdit::Insert("X".into())));
    app.frame();
    // The word stays: what was typed went in at the caret.
    assert_eq!(
        app.state().len(),
        "hello world".len() + 1,
        "{}",
        app.state()
    );
}

/// Where a finger lands says what it taps: lifted a little further on, over
/// the field that was tapped before, it still taps the button alone.
#[test]
fn a_tap_that_ends_over_a_field_tapped_before_is_not_its_double_tap() {
    let mut app = Driven::new(ROOT, String::from("hello world"), |text, ui| {
        ui.keyed("button", |ui| {
            ui.button(Button::new("Above").style(sized(100.0, 20.0)));
        });
        ui.keyed("field", |ui| {
            ui.text_input(
                "Greeting",
                text,
                on(|state: &mut String, text: String| *state = text),
            );
        });
    });
    let button = app.context.find(&["button"]).unwrap();
    let field = app.context.find(&["field"]).unwrap();
    let top = app.context.node(field).unwrap().bounds.y;
    let edge = app.context.node(button).unwrap().bounds;
    let (above, below) = (at(20.0, edge.y + edge.height - 1.0), at(20.0, top + 1.0));
    touch(&mut app.context, 1, TouchPhase::Started, below);
    touch(&mut app.context, 1, TouchPhase::Ended, below);
    app.frame();
    assert_eq!(app.context.focused(), Some(field));
    touch(&mut app.context, 1, TouchPhase::Started, above);
    touch(&mut app.context, 1, TouchPhase::Ended, below);
    app.frame();
    assert_eq!(app.context.focused(), Some(button));
}

#[test]
fn a_double_tap_on_the_start_of_a_word_selects_that_word() {
    let mut driven = Driven::new(ROOT, String::from("hello world"), |value: &String, ui| {
        ui.keyed("name", |ui| {
            ui.column(sized(300.0, 40.0), |ui| {
                ui.text_input("Name", value, on(|s: &mut String, text: String| *s = text));
            });
        });
    });
    driven.frame();
    let field = driven.context.find(&["name"]).unwrap();
    let field = driven.context.node(field).unwrap().bounds;
    // Find the caret at the start of "world", and press just right of it.
    driven.context.event(Event::pointer_moved(at(
        field.x + field.width / 2.0,
        field.y + 10.0,
    )));
    driven.context.event(Event::pointer_down());
    driven.context.event(Event::pointer_up());
    driven.context.event(Event::Text(TextEdit::Select {
        anchor: 6,
        cursor: 6,
    }));
    driven.frame();
    let caret = driven.context.ime_cursor_rect().unwrap();
    let on_w = at(caret.x + 1.0, caret.y + caret.height / 2.0);
    for seconds in [10_000, 10_100] {
        driven.context.set_now(Duration::from_millis(seconds));
        touch(&mut driven.context, 1, TouchPhase::Started, on_w);
        touch(&mut driven.context, 1, TouchPhase::Ended, on_w);
    }
    driven
        .context
        .event(Event::Text(TextEdit::Insert("there".into())));
    driven.frame();
    assert_eq!(driven.state(), "hello there");
}

#[derive(Default)]
struct Held {
    off: bool,
    clicks: usize,
    dropped: usize,
}

fn held(state: &Held, ui: &mut Ui<'_, Action<Held>>) {
    ui.keyed("button", |ui| {
        ui.enabled(!state.off, |ui| {
            ui.button(
                Button::new("Tap")
                    .style(sized(100.0, 40.0))
                    .on_click(act(|s: &mut Held| s.clicks += 1)),
            );
        });
    });
    ui.keyed("card", |ui| {
        ui.enabled(!state.off, |ui| {
            ui.drag_source(
                sized(100.0, 60.0),
                DragSourceBuilder::new("Card", DragPayload::Text("card".into())),
                |ui| ui.label("Card"),
            );
        });
    });
    ui.keyed("bin", |ui| {
        ui.drop_target(
            sized(100.0, 60.0),
            DropTargetBuilder::new("Bin", DropKind::Text)
                .on_drop(on(|s: &mut Held, _: DragPayload| s.dropped += 1)),
            |_| {},
        );
    });
}

#[test]
fn what_a_declaration_disables_under_a_finger_is_let_go_of_at_once() {
    let mut driven = Driven::new(ROOT, Held::default(), held);
    let button = driven.context.find(&["button"]).unwrap();
    let at_button = center(&driven.context, &["button"]);
    touch(&mut driven.context, 1, TouchPhase::Started, at_button);
    assert!(driven.context.pressed(button));
    driven.state_mut().off = true;
    driven.frame();
    assert!(!driven.context.pressed(button));
    // The press is over, as the mouse's is: enabled again, the lift that
    // follows clicks nothing.
    driven.state_mut().off = false;
    driven.frame();
    touch(&mut driven.context, 1, TouchPhase::Ended, at_button);
    driven.frame();
    assert_eq!(driven.state().clicks, 0);

    let card = center(&driven.context, &["card"]);
    let bin = center(&driven.context, &["bin"]);
    driven.context.set_now(Duration::from_secs(10));
    touch(&mut driven.context, 2, TouchPhase::Started, card);
    driven.context.set_now(Duration::from_millis(10_500));
    driven.frame();
    touch(&mut driven.context, 2, TouchPhase::Moved, bin);
    driven.state_mut().off = true;
    driven.frame();
    driven.state_mut().off = false;
    driven.frame();
    touch(&mut driven.context, 2, TouchPhase::Ended, bin);
    driven.frame();
    assert_eq!(driven.state().dropped, 0, "the drag ended with its source");
}

/// A finger gives the keyboard when it lifts or rests, and what it came down
/// on may not take it any more by then.
#[test]
fn a_finger_gives_no_keyboard_to_what_was_disabled_or_hidden_under_it() {
    for change in ["none", "disabled", "hidden"] {
        for lifts in [true, false] {
            let mut driven = Driven::new(ROOT, "none", |change: &&str, ui| {
                let style = sized(100.0, 40.0).hidden(*change == "hidden");
                let button = Button::new("Tap").enabled(*change != "disabled");
                ui.keyed("tap", |ui| ui.button(button.style(style)));
            });
            let button = driven.context.find(&["tap"]);
            let place = center(&driven.context, &["tap"]);
            touch(&mut driven.context, 1, TouchPhase::Started, place);
            *driven.state_mut() = change;
            driven.frame();
            if lifts {
                touch(&mut driven.context, 1, TouchPhase::Ended, place);
            } else {
                driven.context.set_now(Duration::from_secs(1));
                driven.frame();
            }
            let given = button.filter(|_| change == "none");
            assert_eq!(driven.context.focused(), given, "{change}, lifts: {lifts}");
        }
    }
}

/// As a mouse held past the edge does: the clock scrolls the field on while
/// the finger rests there.
#[test]
fn a_selecting_finger_held_past_a_field_keeps_scrolling_it() {
    let text = "alpha beta gamma delta ".repeat(20);
    let mut driven = Driven::new(
        ROOT,
        Field {
            typed: text.clone(),
        },
        field,
    );
    let id = driven.context.find(&["field"]).unwrap();
    let bounds = driven.context.node(id).unwrap().bounds;
    let middle = bounds.y + bounds.height / 2.0;
    let selected = |context: &Context| context.node(id).unwrap().text_selection.unwrap().cursor;
    driven.context.set_now(Duration::ZERO);
    touch(
        &mut driven.context,
        1,
        TouchPhase::Started,
        at(bounds.x + bounds.width - 12.0, middle),
    );
    driven.context.set_now(Duration::from_millis(600));
    driven.frame();
    touch(
        &mut driven.context,
        1,
        TouchPhase::Moved,
        at(bounds.x - 8.0, middle),
    );
    driven.frame();
    let held = selected(&driven.context);
    for tick in 1..30 {
        assert!(driven.context.next_wake().is_some(), "tick {tick}");
        driven
            .context
            .set_now(Duration::from_millis(600 + tick * 50));
        driven.frame();
    }
    assert!(selected(&driven.context) < held, "{held}");
    touch(
        &mut driven.context,
        1,
        TouchPhase::Ended,
        at(bounds.x - 8.0, middle),
    );
    driven.frame();
    let ended = selected(&driven.context);
    driven.context.set_now(Duration::from_secs(5));
    driven.frame();
    assert_eq!(selected(&driven.context), ended);
}

#[test]
fn a_divider_that_has_not_moved_sends_nothing() {
    let mut driven = Driven::new(ROOT, Vec::<f32>::new(), |_, ui| {
        // The minimum holds the first pane wider than its share, so the
        // press is off the share's own place.
        ui.split(
            0.0,
            glassmere_core::Axis::Horizontal,
            glassmere_core::SplitOptions::default(),
            |ratio| act(move |sent: &mut Vec<f32>| sent.push(ratio)),
            |ui| ui.label("first"),
            |ui| ui.label("second"),
        );
    });
    driven.frame();
    let divider = support::labelled(&driven.context, glassmere_core::Role::Splitter, "Splitter");
    let on_it = at(divider.x + 3.0, divider.y + 3.0);

    driven.context.event(Event::pointer_moved(on_it));
    driven.context.event(Event::pointer_down());
    driven.context.event(Event::pointer_moved(on_it));
    driven.context.event(Event::pointer_up());
    driven.frame();
    touch(&mut driven.context, 1, TouchPhase::Started, on_it);
    touch(&mut driven.context, 1, TouchPhase::Ended, on_it);
    driven.frame();

    assert_eq!(driven.state(), &Vec::<f32>::new());
}

#[derive(Default)]
struct Asked {
    open: bool,
    sent: Vec<f64>,
}

fn asked(state: &Asked, ui: &mut Ui<'_, Action<Asked>>) {
    ui.slider("Level", 0.0, 0.0..=100.0, 1.0, |value| {
        act(move |s: &mut Asked| s.sent.push(value))
    });
    ui.dialog(
        "ask",
        state.open,
        DialogOptions::default(),
        |_| act(|_: &mut Asked| {}),
        |ui| ui.label("Really?"),
    );
}

#[test]
fn a_dialog_that_opens_over_a_held_slider_takes_it_away() {
    for finger in [false, true] {
        let mut driven = Driven::new(ROOT, Asked::default(), asked);
        driven.frame();
        let slider = support::labelled(&driven.context, glassmere_core::Role::Slider, "Level");
        let from = at(slider.x + 10.0, slider.y + slider.height / 2.0);
        let to = at(from.x + 40.0, from.y);
        let started = |context: &mut Context| {
            if finger {
                touch(context, 1, TouchPhase::Started, from);
            } else {
                context.event(Event::pointer_moved(from));
                context.event(Event::pointer_down());
            }
        };
        started(&mut driven.context);
        driven.frame();
        let before = driven.state().sent.len();
        driven.state_mut().open = true;
        driven.frame();
        if finger {
            touch(&mut driven.context, 1, TouchPhase::Moved, to);
        } else {
            driven.context.event(Event::pointer_moved(to));
            assert_eq!(driven.context.captured(), None);
        }
        driven.frame();
        assert_eq!(driven.state().sent.len(), before, "finger: {finger}");
    }
}

/// An area hears a tap when the finger lifts, and the one that the dialog
/// showed there heard this one.
#[test]
fn a_finger_that_is_down_when_a_modal_dialog_opens_taps_nothing_in_it() {
    let mut driven = Driven::new(ROOT, (true, 0), |state: &(bool, usize), ui| {
        let options = DialogOptions::default();
        ui.dialog(
            "ask",
            state.0,
            options,
            |_| act(|_| {}),
            |ui| {
                ui.keyed("area", |ui| {
                    let area = AreaBuilder::new(EventArea::pointer());
                    let area = area.on_event(|_| Some(act(|s: &mut (bool, usize)| s.1 += 1)));
                    ui.event_area(sized(100.0, 100.0), area, |ui| ui.label("Here"));
                });
            },
        );
    });
    driven.frame();
    let there = support::labelled(&driven.context, glassmere_core::Role::Label, "Here");
    let there = at(there.x + 1.0, there.y + 1.0);
    driven.state_mut().0 = false;
    driven.frame();
    touch(&mut driven.context, 1, TouchPhase::Started, there);
    driven.state_mut().0 = true;
    driven.frame();
    touch(&mut driven.context, 1, TouchPhase::Ended, there);
    driven.frame();
    assert_eq!(driven.state().1, 0);
}
