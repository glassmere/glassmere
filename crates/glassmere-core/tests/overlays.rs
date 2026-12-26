mod support;

use glassmere_core::{
    Action, Axis, Button, Context, DialogOptions, Direction, Edges, Event, Key, Length, MenuItem,
    Modifiers, MonospaceMeasurer, PopoverOptions, Role, SplitOptions, Style, TOOLTIP_DELAY, Tab,
    TextEdit, TextMeasurer, TooltipPlacement, TouchPhase, Ui,
};
use glassmere_scene::{Color, Point, Primitive, Rect, Size};
use std::time::Duration;
use support::{Driven, act, bounds, center, click, key, on, shows};

const ROOT: Size = Size::new(500.0, 400.0);

/// The message type of a `Driven` view over state `S`.
type Handler<S> = glassmere_core::app::Action<S>;

fn frame(context: &mut Context, view: impl FnOnce(&mut Ui<'_>)) -> glassmere_core::FrameStats {
    context.run(ROOT, &mut MonospaceMeasurer, view)
}

fn focused_key(context: &Context) -> String {
    context
        .focused()
        .and_then(|id| context.details(id))
        .map_or_else(|| "none".into(), |details| details.key)
}

fn click_at(context: &mut Context, path: &[&str]) {
    let point = center(context, path);
    click(context, point);
}

/// Where in the scene the text `needle` is painted.
fn painted_at(context: &Context, needle: &str) -> Option<usize> {
    context.scene().primitives.iter().position(|primitive| {
        matches!(primitive, Primitive::StyledText { text, .. } | Primitive::Text { text, .. } if text == needle)
    })
}

fn scene_text(context: &Context, needle: &str) -> bool {
    painted_at(context, needle).is_some()
}

#[test]
fn tooltips_appear_after_a_dwell_request_a_wake_and_hide_on_movement_or_input() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("page", |ui| {
            ui.column(Style::default(), |ui| {
                ui.keyed("save", |ui| ui.button("Save"));
                ui.tooltip("Saves the document");
                ui.keyed("plain", |ui| ui.button("Plain"));
            });
        });
    };
    context.set_now(Duration::ZERO);
    frame(&mut context, view);
    let save = context.find(&["page", "save"]).unwrap();
    assert_eq!(
        context.node(save).unwrap().description.as_deref(),
        Some("Saves the document")
    );
    assert_eq!(context.next_wake(), None);
    context.event(Event::pointer_moved(center(&context, &["page", "save"])));
    assert_eq!(context.next_wake(), Some(TOOLTIP_DELAY));
    frame(&mut context, view);
    assert!(!scene_text(&context, "Saves the document"), "not yet due");
    context.set_now(TOOLTIP_DELAY + Duration::from_millis(100));
    let stats = frame(&mut context, view);
    assert!(stats.scene_rebuilt);
    assert!(scene_text(&context, "Saves the document"));
    assert_eq!(context.next_wake(), None, "nothing pending while shown");
    // Moving onto a widget without a tooltip hides it and requests no wake.
    context.event(Event::pointer_moved(center(&context, &["page", "plain"])));
    frame(&mut context, view);
    assert!(!scene_text(&context, "Saves the document"));
    assert_eq!(context.next_wake(), None);
    // Pressing hides an active tooltip and does not re-arm until the pointer moves on.
    context.event(Event::pointer_moved(center(&context, &["page", "save"])));
    context.set_now(Duration::from_secs(2));
    frame(&mut context, view);
    assert!(scene_text(&context, "Saves the document"));
    context.event(Event::pointer_down());
    context.event(Event::pointer_up());
    frame(&mut context, view);
    assert!(!scene_text(&context, "Saves the document"));
    assert_eq!(context.next_wake(), None);
}

#[derive(Default)]
struct Tabs {
    selected: usize,
    closed: Vec<usize>,
}

fn tabs_page(state: &Tabs, ui: &mut Ui<'_, Handler<Tabs>>) {
    let tabs = [Tab::new("One"), Tab::closable("Two"), Tab::new("Three")];
    ui.keyed("before", |ui| ui.button("Before"));
    ui.keyed("tabs", |ui| {
        ui.tabs_close(
            state.selected,
            &tabs,
            on(|s: &mut Tabs, index: usize| s.selected = index),
            on(|s: &mut Tabs, index: usize| s.closed.push(index)),
            |ui, index| {
                ui.keyed("body", |ui| ui.label(format!("panel {index}")));
                ui.keyed("inner", |ui| ui.button("Inner"));
            },
        );
    });
    ui.keyed("after", |ui| ui.button("After"));
}

#[test]
fn tabs_select_by_click_and_arrows_expose_roles_and_report_closes() {
    let mut driven = Driven::new(ROOT, Tabs::default(), tabs_page);
    let context = &driven.context;
    let strip = context.find(&["tabs", "$strip"]).unwrap();
    assert_eq!(context.node(strip).unwrap().semantics.role, Role::TabList);
    let first = context.find(&["tabs", "$strip", "0"]).unwrap();
    assert_eq!(context.node(first).unwrap().semantics.role, Role::Tab);
    assert_eq!(context.node(first).unwrap().selected, Some(true));
    // Assistive technology reads "1 of 3".
    let place = context.node(first).unwrap().collection.unwrap();
    assert_eq!((place.index, place.total), (0, 3));
    let panel = context.find(&["tabs", "$panel"]).unwrap();
    assert_eq!(context.node(panel).unwrap().semantics.role, Role::TabPanel);
    assert!(scene_text(context, "panel 0"));
    // Click the second tab.
    click_at(&mut driven.context, &["tabs", "$strip", "1"]);
    driven.frame();
    assert_eq!(driven.state().selected, 1);
    assert!(scene_text(&driven.context, "panel 1"));
    // Only the selected tab is in the Tab order; Tab then enters the panel.
    let before = driven.context.find(&["before"]).unwrap();
    driven.context.action(before, Action::Focus);
    key(&mut driven.context, Key::Tab);
    assert_eq!(focused_key(&driven.context), "1");
    key(&mut driven.context, Key::Tab);
    assert_eq!(focused_key(&driven.context), "$close-1");
    key(&mut driven.context, Key::Tab);
    assert_eq!(focused_key(&driven.context), "inner");
    // Arrows on the focused tab switch immediately and keep focus on the strip.
    let tab = driven.context.find(&["tabs", "$strip", "1"]).unwrap();
    driven.context.action(tab, Action::Focus);
    key(&mut driven.context, Key::ArrowRight);
    driven.frame();
    assert_eq!(
        (
            driven.state().selected,
            focused_key(&driven.context).as_str()
        ),
        (2, "2")
    );
    key(&mut driven.context, Key::Home);
    driven.frame();
    assert_eq!(
        (
            driven.state().selected,
            focused_key(&driven.context).as_str()
        ),
        (0, "0")
    );
    key(&mut driven.context, Key::End);
    driven.frame();
    assert_eq!(driven.state().selected, 2);
    key(&mut driven.context, Key::ArrowLeft);
    driven.frame();
    assert_eq!(driven.state().selected, 1);
    assert!(driven.state().closed.is_empty());
    // Close through the button, and through Delete on the focused closable tab.
    click_at(&mut driven.context, &["tabs", "$strip", "$close-1"]);
    driven.frame();
    assert_eq!(driven.state().closed, [1]);
    driven.frame();
    assert_eq!(driven.state().closed, [1], "a close is sent once");
    let tab = driven.context.find(&["tabs", "$strip", "1"]).unwrap();
    driven.context.action(tab, Action::Focus);
    key(&mut driven.context, Key::Delete);
    driven.frame();
    assert_eq!(driven.state().closed, [1, 1]);
    // Delete on a non-closable tab does nothing.
    key(&mut driven.context, Key::ArrowRight);
    driven.frame();
    key(&mut driven.context, Key::Delete);
    driven.frame();
    assert_eq!(driven.state().closed, [1, 1]);
}

/// Files in tabs. The one shown may have changes, and is not left then
/// before the user has said what is to become of them.
struct Files {
    names: Vec<&'static str>,
    shown: usize,
    changed: bool,
    asking: bool,
}

fn files_page(state: &Files, ui: &mut Ui<'_, Handler<Files>>) {
    let tabs: Vec<Tab> = state
        .names
        .iter()
        .map(|name| Tab::closable(*name))
        .collect();
    ui.keyed("tabs", |ui| {
        ui.tabs_close(
            state.shown,
            &tabs,
            on(|s: &mut Files, index: usize| {
                s.asking = s.changed;
                if !s.changed {
                    s.shown = index;
                }
            }),
            on(|s: &mut Files, index: usize| {
                s.names.remove(index);
                s.shown = s.shown.min(s.names.len().saturating_sub(1));
            }),
            |_, _| {},
        );
    });
    let close = |_| act(|s: &mut Files| s.asking = false);
    let options = DialogOptions::new("Unsaved changes");
    ui.dialog("ask", state.asking, options, close, |ui| {
        ui.keyed("cancel", |ui| ui.button("Cancel"));
    });
}

/// The keyboard on the shown tab, the third of three.
fn files(changed: bool) -> Driven<Files> {
    let state = Files {
        names: vec!["One", "Two", "Three"],
        shown: 2,
        changed,
        asking: false,
    };
    let mut driven = Driven::new(ROOT, state, files_page);
    let tab = driven.context.find(&["tabs", "$strip", "2"]).unwrap();
    driven.context.action(tab, Action::Focus);
    driven
}

#[test]
fn the_shown_tab_has_the_focus_when_the_application_does_not_show_another() {
    let mut driven = files(true);
    key(&mut driven.context, Key::ArrowLeft);
    driven.frame();
    assert_eq!(focused_key(&driven.context), "cancel");
    key(&mut driven.context, Key::Escape);
    driven.frame();
    assert!(!driven.state().asking);
    assert_eq!(
        (driven.state().shown, focused_key(&driven.context)),
        (2, "2".into())
    );
}

#[test]
fn the_shown_tab_has_the_focus_after_the_last_one_is_closed() {
    let mut driven = files(false);
    key(&mut driven.context, Key::Delete);
    driven.frame();
    assert_eq!(driven.state().names, ["One", "Two"]);
    assert_eq!(focused_key(&driven.context), "1");

    let close = driven
        .context
        .find(&["tabs", "$strip", "$close-1"])
        .unwrap();
    driven.context.action(close, Action::Focus);
    key(&mut driven.context, Key::Enter);
    driven.frame();
    assert_eq!(driven.state().names, ["One"]);
    assert_eq!(focused_key(&driven.context), "0");
}

#[derive(Default)]
struct Split {
    fraction: f32,
}

fn split_page(state: &Split, ui: &mut Ui<'_, Handler<Split>>) {
    ui.keyed("split", |ui| {
        ui.split(
            state.fraction,
            Axis::Horizontal,
            SplitOptions {
                min_first: 100.0,
                min_second: 100.0,
                divider: 10.0,
                style: Style::default()
                    .width(Length::Px(500.0))
                    .height(Length::Px(200.0)),
            },
            on(|s: &mut Split, fraction: f32| s.fraction = fraction),
            |ui| ui.keyed("a", |ui| ui.label("A")),
            |ui| ui.keyed("b", |ui| ui.label("B")),
        );
    });
}

#[test]
fn split_dividers_drag_within_minimums_move_with_keys_and_accept_semantic_values() {
    let mut driven = Driven::new(ROOT, Split { fraction: 0.5 }, split_page);
    let first = bounds(&driven.context, &["split", "$first"]);
    let divider = driven.context.find(&["split", "$divider"]).unwrap();
    let second = bounds(&driven.context, &["split", "$second"]);
    assert_eq!((first.x, first.width), (0.0, 250.0));
    assert_eq!(driven.context.node(divider).unwrap().bounds.x, 250.0);
    assert_eq!((second.x, second.width), (260.0, 240.0));
    let snapshot = driven.context.node(divider).unwrap();
    assert_eq!(snapshot.semantics.role, Role::Splitter);
    assert_eq!(snapshot.orientation, Some(Axis::Horizontal));
    assert_eq!(snapshot.numeric.unwrap().value, 50.0);
    // Drag to the right, then past the second pane's minimum.
    driven
        .context
        .event(Event::pointer_moved(Point { x: 255.0, y: 100.0 }));
    driven.context.event(Event::pointer_down());
    assert_eq!(driven.context.captured(), Some(divider));
    driven
        .context
        .event(Event::pointer_moved(Point { x: 300.0, y: 100.0 }));
    driven.frame();
    let fraction = driven.state().fraction;
    assert!((fraction - 295.0 / 500.0).abs() < 0.001, "{fraction}");
    let first = bounds(&driven.context, &["split", "$first"]);
    assert!((first.width - 500.0 * fraction).abs() < 1.0);
    driven
        .context
        .event(Event::pointer_moved(Point { x: 480.0, y: 100.0 }));
    driven.frame();
    let fraction = driven.state().fraction;
    assert!(
        (fraction - 390.0 / 500.0).abs() < 0.001,
        "clamped: {fraction}"
    );
    driven.context.event(Event::pointer_up());
    // Keyboard: ten logical pixels per step, Home to the first minimum.
    driven.context.action(divider, Action::Focus);
    let before = driven.state().fraction;
    key(&mut driven.context, Key::ArrowLeft);
    driven.frame();
    assert!((before - driven.state().fraction - 10.0 / 500.0).abs() < 0.001);
    key(&mut driven.context, Key::Home);
    driven.frame();
    assert!((driven.state().fraction - 100.0 / 500.0).abs() < 0.001);
    // Accessibility sets a percentage.
    assert!(driven.context.action(divider, Action::SetNumber(50.0)));
    driven.frame();
    assert_eq!(driven.state().fraction, 0.5);
}

#[derive(Default)]
struct Menu {
    picks: Vec<usize>,
}

fn menu_page(_: &Menu, ui: &mut Ui<'_, Handler<Menu>>) {
    let items = [
        MenuItem::new("Copy"),
        MenuItem::disabled("Cut"),
        MenuItem::new("Paste"),
    ];
    ui.keyed("outside", |ui| ui.button("Outside"));
    ui.keyed("area", |ui| {
        ui.context_menu(
            &items,
            Style::default()
                .width(Length::Px(400.0))
                .height(Length::Px(200.0)),
            on(|s: &mut Menu, index: usize| s.picks.push(index)),
            |ui| {
                ui.keyed("text", |ui| ui.label("Right-click me"));
                ui.keyed("inner", |ui| ui.button("Inner"));
            },
        );
    });
}

#[test]
fn context_menus_open_at_the_pointer_or_focus_navigate_and_choose_once() {
    let mut driven = Driven::new(ROOT, Menu::default(), menu_page);
    assert!(driven.context.find(&["area", "$popup"]).is_none());
    assert!(
        !driven
            .context
            .event(Event::ContextMenu(Point { x: 10.0, y: 10.0 })),
        "outside the area"
    );
    assert!(
        driven
            .context
            .event(Event::ContextMenu(Point { x: 100.0, y: 120.0 }))
    );
    driven.frame();
    let popup = driven.context.find(&["area", "$popup"]).unwrap();
    let rect = driven.context.node(popup).unwrap().bounds;
    assert_eq!((rect.x, rect.y), (100.0, 120.0), "anchored at the pointer");
    assert!(driven.context.node(popup).unwrap().is_popup);
    // Opened by the pointer, nothing is lit: the first Down lights Copy.
    key(&mut driven.context, Key::ArrowDown);
    key(&mut driven.context, Key::ArrowDown);
    key(&mut driven.context, Key::Enter);
    driven.frame();
    assert_eq!(driven.state().picks, [2], "skips the disabled item, once");
    driven.frame();
    assert_eq!(driven.state().picks, [2], "a choice is sent once");
    assert!(driven.context.find(&["area", "$popup"]).is_none());
    // Escape closes without a choice; near the right edge the menu stays on screen.
    driven
        .context
        .event(Event::ContextMenu(Point { x: 395.0, y: 100.0 }));
    driven.frame();
    let rect = bounds(&driven.context, &["area", "$popup"]);
    assert!(rect.x + rect.width <= ROOT.width + 0.5);
    key(&mut driven.context, Key::Escape);
    driven.frame();
    assert_eq!(driven.state().picks, [2]);
    assert!(driven.context.find(&["area", "$popup"]).is_none());
    // The keyboard opens the menu below the focused control inside the area.
    let inner = driven.context.find(&["area", "inner"]).unwrap();
    driven.context.action(inner, Action::Focus);
    let inner_bounds = driven.context.node(inner).unwrap().bounds;
    key(&mut driven.context, Key::ContextMenu);
    driven.frame();
    let rect = bounds(&driven.context, &["area", "$popup"]);
    assert_eq!(
        (rect.x, rect.y),
        (inner_bounds.x, inner_bounds.y + inner_bounds.height)
    );
    key(&mut driven.context, Key::Enter);
    driven.frame();
    assert_eq!(driven.state().picks, [2, 0]);
    assert_eq!(
        focused_key(&driven.context),
        "inner",
        "focus returns to where the menu was opened"
    );
}

#[test]
fn a_menu_the_pointer_opens_lights_no_row_and_one_the_keyboard_opens_lights_the_first() {
    let mut driven = Driven::new(ROOT, Menu::default(), menu_page);
    let area = driven.context.find(&["area"]).unwrap();
    let lit = |driven: &Driven<Menu>| driven.context.node(area).unwrap().active_descendant;
    driven
        .context
        .event(Event::ContextMenu(Point { x: 100.0, y: 120.0 }));
    driven.frame();
    assert!(driven.context.find(&["area", "$popup"]).is_some());
    assert_eq!(
        lit(&driven),
        None,
        "the pointer lights a row by going to it"
    );
    // Closed by a press, so the key below is the first after the pointer.
    click(&mut driven.context, Point { x: 480.0, y: 380.0 });
    driven.frame();
    assert!(driven.context.find(&["area", "$popup"]).is_none());

    let inner = driven.context.find(&["area", "inner"]).unwrap();
    driven.context.action(inner, Action::Focus);
    key(&mut driven.context, Key::ContextMenu);
    driven.frame();
    let copy = driven.context.find(&["area", "$popup", "0"]).unwrap();
    assert_eq!(
        lit(&driven),
        Some(copy),
        "the keyboard starts on the first row"
    );
}

/// The highlight is declared with the rows, and moving the pointer alone does
/// not run the view.
#[test]
fn the_menu_row_that_enter_would_pick_is_the_one_that_is_lit() {
    let mut driven = Driven::new(ROOT, Menu::default(), menu_page);
    driven
        .context
        .event(Event::ContextMenu(Point { x: 100.0, y: 120.0 }));
    driven.frame();
    let lit = |driven: &Driven<Menu>| -> Vec<&'static str> {
        let selection = driven.context.theme().selection;
        let filled = |key: &&str| {
            let row = bounds(&driven.context, &["area", "$popup", key]);
            driven.context.scene().primitives.iter().any(|primitive| {
                matches!(primitive, Primitive::Quad { rect, color, .. }
                    if *rect == row && *color == selection)
            })
        };
        ["0", "1", "2"].into_iter().filter(filled).collect()
    };
    assert!(lit(&driven).is_empty(), "the pointer is on no row yet");
    for key in ["0", "2"] {
        let middle = center(&driven.context, &["area", "$popup", key]);
        driven.context.event(Event::pointer_moved(middle));
        driven.frame();
        assert_eq!(lit(&driven), [key]);
    }
    let outside = Point { x: 480.0, y: 380.0 };
    driven.context.event(Event::pointer_moved(outside));
    driven.frame();
    assert_eq!(lit(&driven), ["2"], "Enter still picks it");
    key(&mut driven.context, Key::Enter);
    driven.frame();
    assert_eq!(driven.state().picks, [2]);
}

#[test]
fn a_press_on_empty_space_outside_an_open_context_menu_closes_and_repaints_it_at_once() {
    let mut driven = Driven::new(ROOT, Menu::default(), menu_page);
    driven
        .context
        .event(Event::ContextMenu(Point { x: 100.0, y: 120.0 }));
    driven.frame();
    assert!(driven.context.find(&["area", "$popup"]).is_some());
    assert!(shows(&driven.context, "Paste"));

    // Nothing is under the pointer here, so the press itself changes nothing else.
    let empty = Point { x: 480.0, y: 380.0 };
    driven.context.event(Event::pointer_moved(empty));
    assert!(
        driven.context.event(Event::pointer_down()),
        "a host redraws only for a handled event"
    );
    driven.frame();
    assert!(driven.context.find(&["area", "$popup"]).is_none());
    assert!(
        !shows(&driven.context, "Paste"),
        "the menu is no longer drawn"
    );
    assert!(driven.state().picks.is_empty());
}

#[test]
fn a_context_menu_asked_for_elsewhere_while_it_is_open_opens_there() {
    let mut driven = Driven::new(ROOT, Menu::default(), menu_page);
    let outside = driven.context.find(&["outside"]).unwrap();
    driven.context.action(outside, Action::Focus);
    for (x, y) in [(100.0, 120.0), (200.0, 60.0)] {
        driven.context.event(Event::ContextMenu(Point { x, y }));
        driven.frame();
        let menu = driven.context.find(&["area", "$popup"]);
        let place = menu.map(|menu| driven.context.node(menu).unwrap().bounds);
        assert_eq!(place.map(|place| (place.x, place.y)), Some((x, y)));
    }
    key(&mut driven.context, Key::Escape);
    driven.frame();
    assert_eq!(driven.context.focused(), Some(outside));
}

#[test]
fn a_context_menu_is_wide_enough_for_its_longest_label_and_the_hint_beside_it() {
    // How wide the open menu of one item is.
    let width = |label: &'static str, hint: &'static str, window: Size| {
        let page = move |_: &Menu, ui: &mut Ui<'_, Handler<Menu>>| {
            let mut item = MenuItem::new(label);
            item.hint = hint.into();
            ui.keyed("area", |ui| {
                ui.context_menu(
                    &[item],
                    Style::default()
                        .width(Length::Px(200.0))
                        .height(Length::Px(100.0)),
                    on(|s: &mut Menu, index: usize| s.picks.push(index)),
                    |ui| ui.label("Right-click me"),
                );
            });
        };
        let mut driven = Driven::new(window, Menu::default(), page);
        let at = Point { x: 20.0, y: 20.0 };
        driven.context.event(Event::ContextMenu(at));
        driven.frame();
        let size = driven.context.theme().font_size;
        let text = |text: &str| MonospaceMeasurer.measure(text, size).width;
        let texts = text(label) + text(hint);
        (bounds(&driven.context, &["area", "$popup"]).width, texts)
    };
    assert_eq!(width("Copy", "Ctrl+C", ROOT).0, 220.0, "short items");
    let (label, hint) = ("Remember this payment for later", "Ctrl+Shift+R");
    let (menu, texts) = width(label, hint, ROOT);
    assert!(menu >= texts + 24.0, "{menu} for {texts} of text");
    assert!(menu <= texts + 60.0, "no wider than it has to be: {menu}");
    // A window with no room for all of it keeps the menu inside.
    let (menu, _) = width(label, hint, Size::new(260.0, 300.0));
    assert_eq!(menu, 260.0);
}

#[derive(Default)]
struct Pops {
    open: bool,
    second: bool,
    dismissed: usize,
}

fn pop_page(state: &Pops, ui: &mut Ui<'_, Handler<Pops>>) {
    ui.keyed("bar", |ui| {
        ui.row(Style::default(), |ui| {
            ui.keyed("share", |ui| ui.button("Share"));
            ui.keyed("pop", |ui| {
                ui.popover(
                    state.open,
                    PopoverOptions::default(),
                    on(|s: &mut Pops, open: bool| {
                        if !open {
                            s.dismissed += 1;
                        }
                        s.open = open;
                    }),
                    |ui| {
                        ui.keyed("hint", |ui| ui.label("Share this"));
                        ui.keyed("copy", |ui| ui.button("Copy link"));
                    },
                );
            });
            ui.keyed("more", |ui| ui.button("More"));
            ui.keyed("pop2", |ui| {
                ui.popover(
                    state.second,
                    PopoverOptions::default(),
                    on(|s: &mut Pops, open: bool| s.second = open),
                    |ui| {
                        ui.keyed("extra", |ui| ui.button("Extra"));
                    },
                );
            });
            ui.keyed("other", |ui| ui.button("Other"));
        });
    });
}

#[test]
fn popovers_anchor_below_their_widget_take_focus_and_dismiss_on_escape_or_outside_press() {
    let mut driven = Driven::new(ROOT, Pops::default(), pop_page);
    assert!(driven.context.find(&["bar", "share", "pop"]).is_none());
    driven.state_mut().open = true;
    driven.frame();
    let share = bounds(&driven.context, &["bar", "share"]);
    let popover = driven.context.find(&["bar", "share", "pop"]).unwrap();
    let rect = driven.context.node(popover).unwrap().bounds;
    assert_eq!((rect.x, rect.y), (share.x, share.y + share.height));
    assert!(driven.context.node(popover).unwrap().is_popup);
    assert_eq!(focused_key(&driven.context), "copy", "focus moves inside");
    assert!(scene_text(&driven.context, "Share this"));
    // The panel blocks clicks to whatever is under it, and a press inside keeps it open.
    assert_eq!(
        driven.context.hit_test(Point {
            x: rect.x + 4.0,
            y: rect.y + 4.0
        }),
        Some(popover)
    );
    click_at(&mut driven.context, &["bar", "share", "pop", "copy"]);
    driven.frame();
    assert!(driven.state().open && driven.state().dismissed == 0);
    // Escape dismisses (one message) and restores focus to the anchor.
    key(&mut driven.context, Key::Escape);
    driven.frame();
    assert!(!driven.state().open);
    assert_eq!(driven.state().dismissed, 1);
    assert_eq!(focused_key(&driven.context), "share");
    assert!(driven.context.find(&["bar", "share", "pop"]).is_none());
    // An outside press dismisses too; the pressed control takes focus.
    driven.state_mut().open = true;
    driven.frame();
    click_at(&mut driven.context, &["bar", "other"]);
    driven.frame();
    assert!(!driven.state().open);
    assert_eq!(driven.state().dismissed, 2);
    assert_eq!(focused_key(&driven.context), "other");
    // Two popovers can be open at once; pressing the first's anchor keeps it.
    driven.state_mut().open = true;
    driven.state_mut().second = true;
    driven.frame();
    assert!(driven.context.find(&["bar", "share", "pop"]).is_some());
    assert!(driven.context.find(&["bar", "more", "pop2"]).is_some());
    click_at(&mut driven.context, &["bar", "share"]);
    driven.frame();
    assert!(driven.state().open, "pressing the anchor does not dismiss");
    assert!(
        !driven.state().second,
        "but it is outside the other popover"
    );
}

#[test]
fn a_popover_that_opens_with_a_modal_dialog_leaves_it_the_focus() {
    let view = |&(popover, dialog): &(bool, bool), ui: &mut Ui<'_, Handler<_>>| {
        ui.keyed("share", |ui| ui.button("Share"));
        ui.popover(popover, PopoverOptions::default(), on(|_, _| ()), |ui| {
            ui.keyed("copy", |ui| ui.button("Copy link"));
        });
        let options = DialogOptions::new("Delete?");
        ui.dialog("confirm", dialog, options, on(|_, _| ()), |ui| {
            ui.keyed("cancel", |ui| ui.button("Cancel"));
        });
    };
    let mut driven = Driven::new(ROOT, (false, false), view);
    *driven.state_mut() = (true, true);
    driven.frame();
    assert_eq!(focused_key(&driven.context), "cancel");
    *driven.state_mut() = (true, false);
    driven.frame();
    assert_eq!(
        focused_key(&driven.context),
        "copy",
        "it gets it after that"
    );
}

#[derive(Default)]
struct Covered {
    popover: bool,
    dialog: bool,
    copied: u32,
    deleted: u32,
}

/// A popover with a button, and a modal dialog declared in the popover's own
/// content or beside it.
fn covered(inside: bool, state: &Covered, ui: &mut Ui<'_, Handler<Covered>>) {
    let dialog = |ui: &mut Ui<'_, Handler<Covered>>| {
        let close = on(|state: &mut Covered, open| state.dialog = open);
        let options = DialogOptions::new("Delete?");
        ui.dialog("confirm", state.dialog, options, close, |ui| {
            let yes = Button::new("Yes").on_click(act(|state: &mut Covered| state.deleted += 1));
            ui.keyed("yes", |ui| ui.button(yes));
        });
    };
    ui.keyed("share", |ui| ui.button("Share"));
    let close = on(|state: &mut Covered, open| state.popover = open);
    ui.keyed("pop", |ui| {
        ui.popover(state.popover, PopoverOptions::default(), close, |ui| {
            let copy = Button::new("Copy").on_click(act(|state: &mut Covered| state.copied += 1));
            ui.keyed("copy", |ui| ui.button(copy));
            if inside {
                dialog(ui);
            }
        });
    });
    if !inside {
        dialog(ui);
    }
}

/// The dialog's scrim lies over the popover: a press in the dialog neither
/// closes the popover nor reaches it, until the dialog is closed.
#[test]
fn a_popover_beneath_a_modal_dialog_waits_until_it_closes() {
    for inside in [false, true] {
        let mut driven = Driven::new(ROOT, Covered::default(), move |state, ui| {
            covered(inside, state, ui);
        });
        driven.state_mut().popover = true;
        driven.frame();
        driven.state_mut().dialog = true;
        driven.frame();
        let context = &driven.context;
        assert!(painted_at(context, "Copy") < painted_at(context, "Delete?"));
        // A press and its release are frames apart.
        let yes = center(context, &["$dialog:confirm", "$panel", "yes"]);
        driven.context.event(Event::pointer_moved(yes));
        for event in [Event::pointer_down(), Event::pointer_up()] {
            driven.context.event(event);
            driven.frame();
        }
        let state = driven.state();
        assert_eq!((state.deleted, state.popover), (1, true), "{inside}");
        let copy = ["share", "pop", "copy"];
        click_at(&mut driven.context, &copy);
        driven.frame();
        let state = driven.state();
        assert_eq!(
            (state.popover, state.dialog, state.copied),
            (true, false, 0)
        );
        click_at(&mut driven.context, &copy);
        driven.frame();
        assert_eq!(driven.state().copied, 1);
    }
}

/// Of two dialogs with a popover each, the second lies over both popovers.
#[test]
fn a_popover_is_painted_beneath_the_first_dialog_that_lies_over_it() {
    let popover = |ui: &mut Ui<'_>, text: &str| {
        ui.keyed("anchor", |ui| ui.button("Anchor"));
        ui.popover(true, PopoverOptions::default(), |_| (), |ui| ui.label(text));
    };
    let mut context = Context::new();
    frame(&mut context, |ui| {
        popover(ui, "on the page");
        for (key, text) in [("first", "in the first"), ("second", "in the second")] {
            let options = DialogOptions::new(key);
            ui.dialog(key, true, options, |_| (), |ui| popover(ui, text));
        }
    });
    let order = [
        "on the page",
        "first",
        "in the first",
        "second",
        "in the second",
    ];
    let places = order.map(|text| painted_at(&context, text).expect(text));
    assert!(places.is_sorted(), "{places:?}");
}

#[test]
fn a_plain_tab_strip_with_more_tabs_than_fit_scrolls_to_the_selected_tab() {
    let mut driven = Driven::new(ROOT, Tabs::default(), |state: &Tabs, ui| {
        let tabs: Vec<Tab> = (0..30).map(|n| Tab::new(format!("Tab {n}"))).collect();
        ui.keyed("tabs", |ui| {
            ui.tabs(
                state.selected,
                &tabs,
                on(|s: &mut Tabs, index: usize| s.selected = index),
                |ui, index| ui.label(format!("panel {index}")),
            );
        });
    });
    let strip = bounds(&driven.context, &["tabs", "$strip"]);
    assert!(strip.width <= ROOT.width);
    assert_eq!(bounds(&driven.context, &["tabs", "$strip", "0"]).x, strip.x);
    let last = bounds(&driven.context, &["tabs", "$strip", "29"]);
    assert!(last.x > strip.x + strip.width);
    // No scrollbar is drawn for it.
    let bars = |context: &Context| {
        let color = context.theme().scrollbar;
        context
            .scene()
            .primitives
            .iter()
            .filter(
                |primitive| matches!(primitive, Primitive::Quad { color: c, .. } if *c == color),
            )
            .count()
    };
    assert_eq!(bars(&driven.context), 0);

    // The app selects the last tab: it is shown, up to the end of the strip.
    driven.state_mut().selected = 29;
    driven.frame();
    let last = bounds(&driven.context, &["tabs", "$strip", "29"]);
    assert!(last.x >= strip.x && last.x + last.width <= strip.x + strip.width + 0.5);
    assert!(bounds(&driven.context, &["tabs", "$strip", "0"]).x < strip.x);
    assert_eq!(bars(&driven.context), 0);
    assert!(scene_text(&driven.context, "panel 29"));

    // A sideways wheel moves it back too.
    let point = center(&driven.context, &["tabs", "$strip"]);
    driven
        .context
        .event(glassmere_core::Event::pointer_moved(point));
    driven
        .context
        .event(glassmere_core::Event::scroll(-100_000.0, 0.0));
    driven.frame();
    assert_eq!(bounds(&driven.context, &["tabs", "$strip", "0"]).x, strip.x);
}

/// A plain tab strip of `count` tabs, in a 500 px wide window.
fn strip_of(count: usize) -> Driven<Tabs> {
    Driven::new(ROOT, Tabs::default(), move |state: &Tabs, ui| {
        let tabs: Vec<Tab> = (0..count).map(|n| Tab::new(format!("Tab {n}"))).collect();
        ui.keyed("tabs", |ui| {
            ui.tabs(
                state.selected,
                &tabs,
                on(|s: &mut Tabs, index: usize| s.selected = index),
                |ui, index| ui.label(format!("panel {index}")),
            );
        });
    })
}

const START: [&str; 3] = ["tabs", "$strip", "$scroll-start"];
const END: [&str; 3] = ["tabs", "$strip", "$scroll-end"];

/// Whether the strip shows this scroll button: it takes room, and is both
/// reported to assistive technology and reachable by the pointer.
fn button_shown(context: &Context, path: &[&str]) -> bool {
    let id = context.find(path).unwrap();
    let node = context.node(id).unwrap();
    let shown = node.clip.width > 0.0 && node.clip.height > 0.0;
    let reported = context.snapshots().iter().any(|snapshot| snapshot.id == id);
    let reachable = context.hit_test(center(context, path)) == Some(id);
    assert_eq!(shown, reported, "{path:?} is reported only while shown");
    assert_eq!(shown, reachable, "{path:?} is reachable only while shown");
    if shown {
        // Nothing of a tab is drawn under a button, so none shows through
        // its edge.
        let strip = context.find(&["tabs", "$strip"]).unwrap();
        for child in context.node(strip).unwrap().children {
            let other = context.node(child).unwrap();
            let (left, right) = (other.clip.x, other.clip.x + other.clip.width);
            let drawn = other.clip.width > 0.0 && other.clip.height > 0.0 && child != id;
            assert!(
                !drawn
                    || right <= node.bounds.x + 0.001
                    || left >= node.bounds.x + node.bounds.width - 0.001,
                "{:?} is drawn under {path:?}: {:?} over {:?}",
                other.semantics.label,
                other.clip,
                node.bounds
            );
        }
    }
    shown
}

fn shades(context: &Context) -> usize {
    context
        .scene()
        .primitives
        .iter()
        .filter(|primitive| matches!(primitive, Primitive::Gradient { .. }))
        .count()
}

fn first_tab_x(context: &Context) -> f32 {
    bounds(context, &["tabs", "$strip", "0"]).x
}

#[test]
fn a_tab_strip_whose_tabs_fit_has_no_scroll_buttons_or_shades() {
    let driven = strip_of(3);
    assert!(!button_shown(&driven.context, &START));
    assert!(!button_shown(&driven.context, &END));
    assert_eq!(shades(&driven.context), 0);
    assert!(!scene_text(&driven.context, "‹") && !scene_text(&driven.context, "›"));
    // The buttons take no room: the tabs are as wide as ever.
    let strip = bounds(&driven.context, &["tabs", "$strip"]);
    let last = bounds(&driven.context, &["tabs", "$strip", "2"]);
    assert!(last.x + last.width <= strip.x + strip.width);
}

#[test]
fn scroll_buttons_and_shades_show_only_on_the_sides_with_hidden_tabs_and_are_named() {
    let mut driven = strip_of(30);
    let strip = bounds(&driven.context, &["tabs", "$strip"]);
    // At the start only the end has tabs past it.
    assert!(!button_shown(&driven.context, &START));
    assert!(button_shown(&driven.context, &END));
    assert_eq!(shades(&driven.context), 1);
    let end = bounds(&driven.context, &END);
    // The button ends exactly where the strip does, with nothing beyond it.
    assert!(
        (end.x + end.width - (strip.x + strip.width)).abs() < 0.001,
        "{end:?}"
    );
    assert!((end.height - strip.height).abs() < 0.001, "{end:?}");
    assert!(scene_text(&driven.context, "›") && !scene_text(&driven.context, "‹"));
    let named = |context: &Context, path: &[&str]| {
        let node = context.node(context.find(path).unwrap()).unwrap();
        (
            node.semantics.role,
            node.semantics.label,
            node.semantics.focusable,
        )
    };
    assert_eq!(
        named(&driven.context, &END),
        (Role::Button, "Show later tabs".into(), false)
    );

    // In the middle both have.
    let point = center(&driven.context, &["tabs", "$strip"]);
    driven.context.event(Event::pointer_moved(point));
    driven.context.event(Event::scroll(0.0, 200.0));
    driven.frame();
    assert!(button_shown(&driven.context, &START));
    assert!(button_shown(&driven.context, &END));
    assert_eq!(shades(&driven.context), 2);
    assert_eq!(
        named(&driven.context, &START),
        (Role::Button, "Show earlier tabs".into(), false)
    );
    let start = bounds(&driven.context, &START);
    assert!((start.x - strip.x).abs() < 0.001, "{start:?}");

    // At the end only the start has.
    driven.context.event(Event::scroll(0.0, 100_000.0));
    driven.frame();
    assert!(button_shown(&driven.context, &START));
    assert!(!button_shown(&driven.context, &END));
    assert_eq!(shades(&driven.context), 1);
    assert!(scene_text(&driven.context, "‹") && !scene_text(&driven.context, "›"));
}

#[test]
fn a_click_on_a_scroll_button_scrolls_by_about_a_tab_and_neither_selects_nor_takes_focus() {
    let mut driven = strip_of(30);
    let tab = driven.context.find(&["tabs", "$strip", "0"]).unwrap();
    driven.context.action(tab, Action::Focus);
    assert_eq!(focused_key(&driven.context), "0");
    let width = bounds(&driven.context, &["tabs", "$strip", "29"]).width;
    let strip = bounds(&driven.context, &["tabs", "$strip"]);

    click_at(&mut driven.context, &END);
    driven.frame();
    let moved = strip.x - first_tab_x(&driven.context);
    assert!(
        moved > 0.0 && moved <= width + 2.0,
        "moved {moved} for tabs {width} wide"
    );
    assert_eq!(driven.state().selected, 0, "no tab was selected");
    assert_eq!(
        focused_key(&driven.context),
        "0",
        "the strip keeps the keyboard"
    );
    assert!(
        button_shown(&driven.context, &START),
        "tabs are hidden before now"
    );

    // The start button goes back.
    click_at(&mut driven.context, &START);
    driven.frame();
    assert_eq!(first_tab_x(&driven.context), strip.x);
    assert!(!button_shown(&driven.context, &START));
    assert_eq!(driven.state().selected, 0);
    assert_eq!(focused_key(&driven.context), "0");
}

#[test]
fn the_scroll_buttons_are_not_in_the_tab_order_and_assistive_technology_can_press_them() {
    let mut driven = strip_of(30);
    let tab = driven.context.find(&["tabs", "$strip", "0"]).unwrap();
    driven.context.action(tab, Action::Focus);
    key(&mut driven.context, Key::Tab);
    assert_ne!(focused_key(&driven.context), "$scroll-end");
    assert_ne!(focused_key(&driven.context), "$scroll-start");
    let end = driven.context.find(&END).unwrap();
    assert!(!driven.context.action(end, Action::Focus));
    assert!(driven.context.action(end, Action::Activate));
    driven.frame();
    assert!(first_tab_x(&driven.context) < bounds(&driven.context, &["tabs", "$strip"]).x);
}

#[test]
fn scroll_buttons_reach_both_ends_and_then_give_way() {
    let mut driven = strip_of(30);
    let strip = bounds(&driven.context, &["tabs", "$strip"]);
    let mut clicks = 0;
    while button_shown(&driven.context, &END) {
        click_at(&mut driven.context, &END);
        driven.frame();
        clicks += 1;
        assert!(clicks < 40, "the end button never went away");
    }
    assert!(
        clicks > 3,
        "a click moves by about a tab, not the whole strip"
    );
    let last = bounds(&driven.context, &["tabs", "$strip", "29"]);
    assert!(
        last.x + last.width <= strip.x + strip.width + 0.5,
        "{last:?}"
    );
    assert!(last.x >= strip.x);
    assert!(button_shown(&driven.context, &START));
    assert_eq!(driven.state().selected, 0);

    while button_shown(&driven.context, &START) {
        click_at(&mut driven.context, &START);
        driven.frame();
        clicks -= 1;
        assert!(clicks > -40, "the start button never went away");
    }
    assert_eq!(first_tab_x(&driven.context), strip.x);
    assert!(button_shown(&driven.context, &END));
    assert_eq!(driven.state().selected, 0);
}

#[test]
fn a_tab_beside_a_scroll_button_still_takes_the_click() {
    let mut driven = strip_of(30);
    let end = bounds(&driven.context, &END);
    // The tab just before the button, cut by it.
    let beside = Point {
        x: end.x - 3.0,
        y: end.y + end.height / 2.0,
    };
    let under = (0..30)
        .find(|n| {
            let tab = bounds(&driven.context, &["tabs", "$strip", &n.to_string()]);
            tab.x <= beside.x && beside.x < tab.x + tab.width
        })
        .expect("a tab ends under the button");
    click(&mut driven.context, beside);
    driven.frame();
    assert_eq!(driven.state().selected, under);
    // The selected tab is brought clear of the button, and a click on the
    // button itself selects nothing.
    let tab = bounds(&driven.context, &["tabs", "$strip", &under.to_string()]);
    if button_shown(&driven.context, &END) {
        let end = bounds(&driven.context, &END);
        assert!(tab.x + tab.width <= end.x + 0.5, "{tab:?} under {end:?}");
        click_at(&mut driven.context, &END);
        driven.frame();
        assert_eq!(driven.state().selected, under);
    }
}

#[test]
fn a_press_held_on_a_scroll_button_repeats_like_a_scrollbar_track() {
    let mut driven = strip_of(30);
    let at = |driven: &mut Driven<Tabs>, milliseconds: u64| {
        driven.context.set_now(Duration::from_millis(milliseconds));
        driven.frame();
    };
    at(&mut driven, 1000);
    let point = center(&driven.context, &END);
    driven.context.event(Event::pointer_moved(point));
    driven.context.event(Event::pointer_down());
    driven.frame();
    let once = first_tab_x(&driven.context);
    assert!(once < bounds(&driven.context, &["tabs", "$strip"]).x);
    assert_eq!(
        driven.context.next_wake(),
        Some(Duration::from_millis(1400))
    );
    at(&mut driven, 1399);
    assert_eq!(
        first_tab_x(&driven.context),
        once,
        "nothing before the delay"
    );
    at(&mut driven, 1400);
    let twice = first_tab_x(&driven.context);
    assert!(twice < once, "scrolled again after the delay");
    at(&mut driven, 1450);
    assert!(
        first_tab_x(&driven.context) < twice,
        "then at a steady interval"
    );
    driven.context.event(Event::pointer_up());
    assert_eq!(driven.context.next_wake(), None);
    let held = first_tab_x(&driven.context);
    at(&mut driven, 5000);
    assert_eq!(first_tab_x(&driven.context), held, "release stops it");
    assert_eq!(driven.state().selected, 0);

    // It stops where the button goes away: the end of the strip.
    let point = center(&driven.context, &END);
    driven.context.event(Event::pointer_moved(point));
    driven.context.event(Event::pointer_down());
    for step in 0..60 {
        at(&mut driven, 6000 + step * 50);
    }
    assert!(!button_shown(&driven.context, &END));
    assert_eq!(driven.context.next_wake(), None);
}

#[test]
fn a_right_to_left_strip_mirrors_its_buttons_and_arrows() {
    let mut driven = strip_of(30);
    driven.context.set_direction(glassmere_core::Direction::Rtl);
    driven.frame();
    let strip = bounds(&driven.context, &["tabs", "$strip"]);
    // The first tab is at the right, so the hidden ones are past the left.
    assert!(!button_shown(&driven.context, &START));
    assert!(button_shown(&driven.context, &END));
    let end = bounds(&driven.context, &END);
    assert!((end.x - strip.x).abs() < 0.001, "{end:?} in {strip:?}");
    assert!(scene_text(&driven.context, "‹") && !scene_text(&driven.context, "›"));
    click_at(&mut driven.context, &END);
    driven.frame();
    assert!(button_shown(&driven.context, &START));
    let start = bounds(&driven.context, &START);
    assert!(
        (start.x + start.width - (strip.x + strip.width)).abs() < 0.001,
        "{start:?}"
    );
    click_at(&mut driven.context, &START);
    driven.frame();
    assert!(!button_shown(&driven.context, &START));
    let first = bounds(&driven.context, &["tabs", "$strip", "0"]);
    assert!((first.x + first.width - (strip.x + strip.width)).abs() < 0.5);
}

/// The theme's popup shadow and edge under an open drop-down list, which is
/// rounded; and the theme's dialog shadow and edge on a dialog's panel.
#[test]
fn floating_panels_cast_the_themes_shadow_and_have_an_edge() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("pick", |ui| {
            ui.combo_box("Theme", 0, &["Dark", "Light"], |_| ());
        });
    };
    frame(&mut context, view);
    click_at(&mut context, &["pick"]);
    frame(&mut context, view);
    let theme = context.theme().clone();
    let shadows: Vec<_> = context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Shadow {
                color,
                blur,
                radius,
                ..
            } => Some((*color, *blur, *radius)),
            _ => None,
        })
        .collect();
    assert_eq!(shadows, [(theme.shadow, 8.0, 6.0)]);
    assert!(context.scene().primitives.iter().any(|primitive| matches!(
        primitive,
        Primitive::Path { stroke: Some(stroke), .. } if stroke.color == theme.popup_border
    )));

    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.dialog(
            "ask",
            true,
            glassmere_core::DialogOptions::new("Delete?"),
            |_| (),
            |ui| ui.label("Gone for good."),
        );
    });
    assert!(context.scene().primitives.iter().any(|primitive| matches!(
        primitive,
        Primitive::Shadow { color, blur, .. } if *color == theme.shadow && *blur == 16.0
    )));
}

/// A change to a node that casts a shadow repaints as far as the shadow
/// reaches, not only its box.
#[test]
fn repainting_a_node_with_a_shadow_damages_where_the_shadow_falls() {
    let mut context = Context::new();
    let card = |on: bool| {
        move |ui: &mut Ui<'_>| {
            ui.keyed("card", |ui| {
                ui.column(
                    Style::default()
                        .width(Length::Px(100.0))
                        .height(Length::Px(60.0))
                        .margin(100.0)
                        .background(if on {
                            glassmere_scene::Color::rgb(200, 0, 0)
                        } else {
                            glassmere_scene::Color::rgb(0, 0, 200)
                        })
                        .shadow(glassmere_core::Shadow::lift(
                            glassmere_scene::Color(0, 0, 0, 100),
                            10.0,
                            0.0,
                        )),
                    |_| {},
                );
            });
        }
    };
    frame(&mut context, card(false));
    frame(&mut context, card(true));
    let card = bounds(&context, &["card"]);
    let damaged = context.damage_regions();
    assert!(
        damaged.iter().any(|rect| rect.x <= card.x - 30.0
            && rect.y <= card.y - 30.0
            && rect.x + rect.width >= card.x + card.width + 30.0),
        "{damaged:?} does not reach 30 px past {card:?}"
    );
}

/// A press outside a menu closes it, whatever it lands on, also a widget that
/// takes the press for itself.
#[cfg(feature = "std")]
#[test]
fn a_press_on_a_text_area_outside_an_open_menu_closes_it() {
    let text = glassmere_core::TextDocument::from_text("one\ntwo");
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("menu", |ui| {
            ui.menu("Menu", &[MenuItem::new("Item")], |_| ());
        });
        ui.keyed("gap", |ui| {
            ui.column(Style::default().height(Length::Px(200.0)), |_| {});
        });
        ui.keyed("notes", |ui| {
            let size = Style::default()
                .width(Length::Px(300.0))
                .height(Length::Px(100.0));
            ui.column(size.clone(), |ui| {
                let options = glassmere_core::CodeEditorOptions {
                    style: size,
                    ..Default::default()
                };
                ui.text_area(&text, options, |_| ());
            });
        });
    };
    frame(&mut context, view);
    click_at(&mut context, &["menu"]);
    frame(&mut context, view);
    assert!(scene_text(&context, "Item"));
    click_at(&mut context, &["notes"]);
    frame(&mut context, view);
    frame(&mut context, view);
    assert!(!scene_text(&context, "Item"), "the menu stayed open");
}

#[derive(Default)]
struct Escapes {
    popover: u32,
    dialog: u32,
}

/// Escape closes a popover that holds nothing to focus, also over a dialog,
/// which stays.
#[test]
fn escape_closes_a_popover_with_nothing_to_focus() {
    for in_dialog in [false, true] {
        let mut app = Driven::new(ROOT, Escapes::default(), move |_, ui| {
            let popover = |ui: &mut Ui<'_, Handler<Escapes>>| {
                ui.keyed("anchor", |ui| {
                    ui.button("Info");
                });
                ui.keyed("pop", |ui| {
                    ui.popover(
                        true,
                        PopoverOptions::default(),
                        |_| support::act(|state: &mut Escapes| state.popover += 1),
                        |ui| {
                            ui.label("Sorted by name");
                        },
                    );
                });
            };
            if in_dialog {
                ui.dialog(
                    "settings",
                    true,
                    glassmere_core::DialogOptions::new("Settings"),
                    |_| support::act(|state: &mut Escapes| state.dialog += 1),
                    popover,
                );
            } else {
                popover(ui);
            }
        });
        key(&mut app.context, Key::Escape);
        app.frame();
        let heard = (app.state().popover, app.state().dialog);
        assert_eq!(heard, (1, 0), "in a dialog: {in_dialog}");
    }
}

/// The list was not drawn any more, and the keys still went to it.
#[test]
fn a_list_closes_when_its_combo_box_is_hidden() {
    let mut driven = Driven::new(ROOT, (false, 0), |state: &(bool, usize), ui| {
        ui.keyed("group", |ui| {
            ui.column(Style::default().hidden(state.0), |ui| {
                ui.keyed("fruit", |ui| {
                    let pick = on(|state: &mut (bool, usize), index| state.1 = index);
                    ui.combo_box("Fruit", state.1, &["Apple", "Pear"], pick);
                });
            });
        });
    });
    click_at(&mut driven.context, &["group", "fruit"]);
    driven.frame();
    assert!(shows(&driven.context, "Pear"));
    driven.send(|state| state.0 = true);
    driven.frame();
    key(&mut driven.context, Key::ArrowDown);
    key(&mut driven.context, Key::Enter);
    driven.send(|state| state.0 = false);
    driven.frame();
    assert_eq!(driven.state().1, 0);
    assert!(!shows(&driven.context, "Pear"));
}

#[test]
fn a_menu_whose_owner_is_left_below_the_window_stays_inside_it() {
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("above", |ui| {
            ui.label(
                glassmere_core::Label::new("").style(Style::default().height(Length::Px(300.0))),
            );
        });
        ui.keyed("menu", |ui| {
            ui.menu(
                "Menu",
                &[MenuItem::new("One"), MenuItem::new("Two")],
                |_| (),
            )
        });
    };
    let mut context = Context::new();
    frame(&mut context, view);
    let menu = context.find(&["menu"]).unwrap();
    context.action(menu, Action::Activate);
    frame(&mut context, view);
    context.run(Size::new(600.0, 200.0), &mut MonospaceMeasurer, view);
    context.run(Size::new(600.0, 200.0), &mut MonospaceMeasurer, view);
    let popup = context.find(&["menu", "$popup"]).expect("the menu is open");
    let bounds = context.node(popup).unwrap().bounds;
    assert!(bounds.y >= 0.0, "{bounds:?}");
    assert!(bounds.y + bounds.height <= 200.0, "{bounds:?}");
}

#[test]
fn the_keys_of_a_split_too_small_for_its_minimums_keep_their_proportion() {
    // 100 and 300 px minimums, lowered to the 194 px the panes have.
    fn page(width: f32, state: &Split, ui: &mut Ui<'_, Handler<Split>>) {
        ui.keyed("split", |ui| {
            ui.split(
                state.fraction,
                Axis::Horizontal,
                SplitOptions {
                    min_first: 100.0,
                    min_second: 300.0,
                    divider: 6.0,
                    style: Style::default()
                        .width(Length::Px(width))
                        .height(Length::Px(200.0)),
                },
                on(|s: &mut Split, fraction: f32| s.fraction = fraction),
                |_| {},
                |_| {},
            );
        });
    }
    for width in (100..400_u16).map(f32::from) {
        let view = move |state: &Split, ui: &mut Ui<'_, Handler<Split>>| page(width, state, ui);
        let mut driven = Driven::new(ROOT, Split { fraction: 0.5 }, view);
        driven.frame();
        let divider = driven.context.find(&["split", "$divider"]).unwrap();
        driven.context.action(divider, Action::Focus);
        for pressed in [Key::Home, Key::End, Key::ArrowRight] {
            key(&mut driven.context, pressed);
            driven.frame();
            let share = driven.state().fraction;
            let expected = (width - 6.0) / 4.0 / width;
            assert!(
                (share - expected).abs() < 0.001,
                "{width} {pressed:?}: {share}"
            );
        }
    }
}

#[test]
fn a_split_smaller_than_the_window_fits_its_minimums_without_an_event() {
    fn page(_: &Split, ui: &mut Ui<'_, Handler<Split>>) {
        ui.keyed("split", |ui| {
            ui.split(
                0.5,
                Axis::Horizontal,
                SplitOptions {
                    min_first: 100.0,
                    min_second: 300.0,
                    divider: 6.0,
                    style: Style::default()
                        .width(Length::Px(200.0))
                        .height(Length::Px(200.0)),
                },
                on(|_: &mut Split, _| {}),
                |_| {},
                |_| {},
            );
        });
    }
    let mut driven = Driven::new(ROOT, Split::default(), page);
    driven.frame();
    let second = bounds(&driven.context, &["split", "$second"]);
    assert!(second.x + second.width < 200.5, "{second:?}");
}

/// The split was as wide as the page and the window, so it took the width of
/// the larger window for the room its panes have.
#[test]
fn a_split_in_a_page_of_limited_width_stays_in_it_when_the_window_grows() {
    let mut driven = Driven::new(Size::new(400.0, 300.0), Split::default(), |_, ui| {
        ui.keyed("page", |ui| {
            ui.column(Style::default().max_width(Length::Px(400.0)), |ui| {
                let options = SplitOptions {
                    min_first: 300.0,
                    min_second: 300.0,
                    ..SplitOptions::default()
                };
                ui.keyed("split", |ui| {
                    ui.split(
                        0.5,
                        Axis::Horizontal,
                        options,
                        on(|_: &mut Split, _| {}),
                        |_| {},
                        |_| {},
                    );
                });
            });
        });
    });
    driven.frame();
    driven.size = Size::new(900.0, 300.0);
    driven.frame();
    driven.frame();
    let second = bounds(&driven.context, &["page", "split", "$second"]);
    assert!(second.x + second.width < 400.5, "{second:?}");
}

#[derive(Default)]
struct Lists {
    fruit: String,
    city: usize,
    presses: usize,
    /// A modal dialog is open: with a button in it, or with only text.
    dialog: Option<bool>,
}

fn lists_page(state: &Lists, ui: &mut Ui<'_, Handler<Lists>>) {
    let press = || act(|s: &mut Lists| s.presses += 1);
    ui.keyed("fruit", |ui| {
        ui.autocomplete(
            "Fruit",
            &state.fruit,
            &["apple", "pear"],
            on(|s: &mut Lists, text: String| s.fruit = text),
        );
    });
    ui.keyed("city", |ui| {
        ui.combo_box(
            "City",
            state.city,
            &["Brno", "Vienna"],
            on(|s: &mut Lists, city: usize| s.city = city),
        );
    });
    ui.keyed("button", |ui| {
        ui.button(Button::new("Save").on_click(press()));
    });
    ui.dialog(
        "dialog",
        state.dialog.is_some(),
        DialogOptions::new("Done"),
        on(|s: &mut Lists, open: bool| s.dialog = open.then_some(true)),
        |ui| {
            ui.keyed("text", |ui| ui.label("The export is ready."));
            if state.dialog == Some(true) {
                ui.keyed("ok", |ui| ui.button(Button::new("OK").on_click(press())));
            }
        },
    );
}

/// The page with the list of `field` open, and the focus on `field`.
fn with_open_list(field: &'static str) -> Driven<Lists> {
    let mut driven = Driven::new(ROOT, Lists::default(), lists_page);
    let id = driven.context.find(&[field]).unwrap();
    driven.context.action(id, Action::Focus);
    if field == "fruit" {
        let typed = TextEdit::Insert("a".into());
        driven.context.event(Event::Text(typed));
    } else {
        key(&mut driven.context, Key::ArrowDown);
    }
    settle(&mut driven);
    assert!(driven.context.find(&[field, "$popup"]).is_some());
    driven
}

/// The frames a host draws while the context asks for them.
fn settle(driven: &mut Driven<Lists>) {
    driven.frame();
    while driven.context.animating() {
        driven.frame();
    }
}

/// Assistive technology and `Ui::request_focus` move the focus without a
/// press outside the list, which would have closed it.
#[test]
fn an_open_list_closes_when_the_focus_leaves_it_and_takes_no_more_keys() {
    for field in ["fruit", "city"] {
        let mut driven = with_open_list(field);
        let button = driven.context.find(&["button"]).unwrap();
        assert!(driven.context.action(button, Action::Focus));
        settle(&mut driven);
        assert_eq!(driven.context.focused(), Some(button), "{field}");
        assert_eq!(driven.context.find(&[field, "$popup"]), None, "{field}");
        key(&mut driven.context, Key::ArrowDown);
        key(&mut driven.context, Key::Enter);
        settle(&mut driven);
        let state = driven.state();
        assert_eq!(
            (state.fruit.len(), state.city),
            (usize::from(field == "fruit"), 0)
        );
        assert_eq!(state.presses, 1, "{field}: Enter is the button's");
    }
}

/// As assistive technology does. The list would not be shown, and still take
/// the keys of what has the focus.
#[test]
fn a_text_set_in_a_field_without_the_focus_opens_no_list() {
    let mut driven = Driven::new(ROOT, Lists::default(), lists_page);
    let [button, fruit] = ["button", "fruit"].map(|key| driven.context.find(&[key]).unwrap());
    driven.context.action(button, Action::Focus);
    assert!(driven.context.action(fruit, Action::SetText("a".into())));
    settle(&mut driven);
    key(&mut driven.context, Key::ArrowDown);
    key(&mut driven.context, Key::Enter);
    settle(&mut driven);
    let state = driven.state();
    assert_eq!((state.fruit.as_str(), state.presses), ("a", 1));
}

#[test]
fn a_held_key_that_comes_up_leaves_a_list_that_another_key_opened() {
    let mut driven = Driven::new(ROOT, Lists::default(), lists_page);
    let city = driven.context.find(&["city"]).unwrap();
    driven.context.action(city, Action::Focus);
    driven.context.event(Event::KeyDown {
        key: Key::Space,
        repeat: false,
        modifiers: Modifiers::default(),
    });
    key(&mut driven.context, Key::ArrowDown);
    settle(&mut driven);
    assert!(driven.context.find(&["city", "$popup"]).is_some());
    driven.context.event(Event::KeyUp(Key::Space));
    settle(&mut driven);
    assert!(driven.context.find(&["city", "$popup"]).is_some());
}

/// The view declares the list of an autocomplete while its field has the
/// focus, and it runs between the press and the release.
#[test]
fn a_press_in_a_list_leaves_the_focus_with_its_field_until_the_release_picks() {
    for (field, picked) in [("fruit", ("pear", 0)), ("city", ("", 1))] {
        let mut driven = with_open_list(field);
        let owner = driven.context.find(&[field]).unwrap();
        let row = center(&driven.context, &[field, "$popup", "1"]);
        driven.context.event(Event::pointer_moved(row));
        settle(&mut driven);
        driven.context.event(Event::pointer_down());
        settle(&mut driven);
        assert_eq!(driven.context.focused(), Some(owner), "{field}");
        driven.context.event(Event::pointer_up());
        settle(&mut driven);
        let state = driven.state();
        assert_eq!((state.fruit.as_str(), state.city), picked);
        assert_eq!(driven.context.focused(), Some(owner), "{field}");
    }
}

/// A finger moves the focus when it is lifted, here to nothing at all.
#[test]
fn a_list_that_is_left_for_nothing_takes_no_more_keys() {
    let mut driven = with_open_list("fruit");
    key(&mut driven.context, Key::Escape);
    settle(&mut driven);
    let finger = |phase| Event::Touch {
        id: 1,
        phase,
        position: Point { x: 480.0, y: 380.0 },
        force: None,
        pen: None,
    };
    driven.context.event(finger(TouchPhase::Started));
    driven
        .context
        .event(Event::Text(TextEdit::Insert("p".into())));
    settle(&mut driven);
    assert!(driven.context.find(&["fruit", "$popup"]).is_some());
    driven.context.event(finger(TouchPhase::Ended));
    settle(&mut driven);
    assert_eq!(driven.context.focused(), None);
    key(&mut driven.context, Key::ArrowDown);
    key(&mut driven.context, Key::Enter);
    settle(&mut driven);
    assert_eq!(driven.state().fruit, "ap");
}

/// The clock finds the finger's rest, and the focus it moves is seen to have
/// left the list only once the view has declared the list again.
#[test]
fn a_list_that_closes_or_opens_with_its_rows_declared_is_painted_again() {
    let mut driven = with_open_list("city");
    let list = bounds(&driven.context, &["city", "$popup"]);
    let corner = Point {
        x: list.x + list.width - 1.0,
        y: list.y + list.height - 1.0,
    };
    key(&mut driven.context, Key::Escape);
    settle(&mut driven);
    let button = driven.context.find(&["button"]).unwrap();
    driven.context.event(Event::Touch {
        id: 1,
        phase: TouchPhase::Started,
        position: center(&driven.context, &["button"]),
        force: None,
        pen: None,
    });
    driven.frame();
    key(&mut driven.context, Key::ArrowDown);
    settle(&mut driven);
    assert!(driven.context.find(&["city", "$popup"]).is_some());
    driven.context.set_now(Duration::from_secs(1));
    driven.frame();
    assert_eq!(driven.context.focused(), Some(button));
    let painted = |driven: &Driven<_>| {
        let mut damage = driven.context.damage_regions().iter();
        damage.any(|region| region.contains(corner))
    };
    assert!(painted(&driven), "it covers the page no more");

    let field = driven.context.find(&["city"]).unwrap();
    driven.context.action(field, Action::Focus);
    key(&mut driven.context, Key::ArrowDown);
    driven.frame();
    assert!(driven.context.node(field).unwrap().expanded.unwrap());
    assert!(painted(&driven), "it covers the page again");
}

#[test]
fn an_open_list_closes_when_a_modal_dialog_opens_over_it() {
    for field in ["fruit", "city"] {
        for with_button in [true, false] {
            let mut driven = with_open_list(field);
            driven.state_mut().dialog = Some(with_button);
            settle(&mut driven);
            assert_eq!(driven.context.find(&[field, "$popup"]), None, "{field}");
            key(&mut driven.context, Key::ArrowDown);
            key(&mut driven.context, Key::Enter);
            settle(&mut driven);
            let state = driven.state();
            assert_eq!(
                (state.fruit.len(), state.city),
                (usize::from(field == "fruit"), 0)
            );
            assert_eq!(state.presses, usize::from(with_button), "{field}");
        }
    }
}

/// The panel style of a popover or dialog that is taken as it is.
fn bare_popover() -> PopoverOptions {
    PopoverOptions {
        width: Length::Px(100.0),
        ..PopoverOptions::bare()
    }
}

/// What the scene paints over `rect`: its fill, edges and shadow.
fn painted_on(context: &Context, rect: Rect) -> usize {
    context
        .scene()
        .primitives
        .iter()
        .filter(|primitive| match primitive {
            Primitive::Quad { rect: r, .. } | Primitive::Shadow { rect: r, .. } => *r == rect,
            Primitive::Path { .. } => true,
            _ => false,
        })
        .count()
}

#[test]
fn a_bare_popover_has_only_the_style_it_is_given() {
    let view = |style: Style| {
        move |ui: &mut Ui<'_>| {
            ui.keyed("anchor", |ui| ui.button("Share"));
            ui.keyed("pop", |ui| {
                let options = PopoverOptions {
                    style: style.clone(),
                    ..bare_popover()
                };
                ui.popover(
                    true,
                    options,
                    |_| (),
                    |ui| {
                        ui.keyed("text", |ui| ui.label("hi"));
                    },
                );
            });
        }
    };
    let mut context = Context::new();
    frame(&mut context, view(Style::default()));
    let rect = bounds(&context, &["anchor", "pop"]);
    let text = bounds(&context, &["anchor", "pop", "text"]);
    assert_eq!((text.x, text.y), (rect.x, rect.y), "no padding");
    assert_eq!(painted_on(&context, rect), 0, "nothing is drawn around it");
    // What is asked for is there.
    let mut context = Context::new();
    frame(
        &mut context,
        view(
            Style::default()
                .background(Color(1, 2, 3, 255))
                .padding(4.0),
        ),
    );
    let rect = bounds(&context, &["anchor", "pop"]);
    let text = bounds(&context, &["anchor", "pop", "text"]);
    assert_eq!((text.x, text.y), (rect.x + 4.0, rect.y + 4.0));
    let quads = context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Quad {
                rect: r,
                color,
                radius,
                ..
            } if *r == rect => Some((*color, *radius)),
            _ => None,
        });
    assert_eq!(quads.collect::<Vec<_>>(), [(Color(1, 2, 3, 255), 0.0)]);
}

#[test]
fn a_bare_dialog_has_no_heading_but_keeps_its_name() {
    let mut context = Context::new();
    frame(&mut context, |ui: &mut Ui<'_>| {
        ui.dialog(
            "d",
            true,
            DialogOptions::bare("Preview"),
            |_| (),
            |ui| {
                ui.keyed("text", |ui| ui.label("hi"));
            },
        );
    });
    let panel = bounds(&context, &["$dialog:d", "$panel"]);
    let text = bounds(&context, &["$dialog:d", "$panel", "text"]);
    assert_eq!((text.x, text.y), (panel.x, panel.y));
    assert_eq!(panel.height, text.height);
    assert_eq!(panel.width, 420.0);
    assert_eq!(painted_on(&context, panel), 0);
    assert!(!scene_text(&context, "Preview"));
    let dialog = context.find(&["$dialog:d"]).unwrap();
    assert_eq!(context.node(dialog).unwrap().semantics.label, "Preview");
}

/// Where a popover 100 wide and 50 tall goes, beside a button 60 by 24 at
/// `(x, y)`.
#[derive(Clone, Copy)]
struct Placed {
    x: f32,
    y: f32,
    placement: TooltipPlacement,
    margin: f32,
    direction: Direction,
}

impl Placed {
    fn new(x: f32, y: f32, placement: TooltipPlacement) -> Self {
        Self {
            x,
            y,
            placement,
            margin: 0.0,
            direction: Direction::Ltr,
        }
    }

    fn view(self) -> impl FnOnce(&mut Ui<'_>) {
        move |ui| {
            let room = Edges::new(self.y, ROOT.width - self.x - 60.0, 0.0, self.x);
            let page = Style::default()
                .width(Length::Percent(1.0))
                .padding_sides(room);
            ui.keyed("page", |ui| {
                ui.column(page, |ui| {
                    let size = Style::button()
                        .width(Length::Px(60.0))
                        .height(Length::Px(24.0));
                    ui.keyed("anchor", |ui| ui.button(Button::new("A").style(size)));
                    ui.keyed("pop", |ui| {
                        let options = PopoverOptions {
                            placement: self.placement,
                            style: Style::default().margin(self.margin),
                            ..bare_popover()
                        };
                        ui.popover(
                            true,
                            options,
                            |_| (),
                            |ui| {
                                ui.column(Style::default().height(Length::Px(50.0)), |_| ());
                            },
                        );
                    });
                });
            });
        }
    }

    fn corner(self) -> (f32, f32) {
        let mut context = Context::new();
        context.set_direction(self.direction);
        frame(&mut context, self.view());
        let anchor = bounds(&context, &["page", "anchor"]);
        assert_eq!((anchor.x, anchor.y), (self.x, self.y));
        let rect = bounds(&context, &["page", "anchor", "pop"]);
        assert_eq!((rect.width, rect.height), (100.0, 50.0));
        (rect.x, rect.y)
    }
}

#[test]
fn a_popover_opens_on_the_side_of_its_anchor_that_it_prefers() {
    use TooltipPlacement::{Above, After, Auto, Before, Below};
    let at = |placement| Placed::new(200.0, 150.0, placement);
    for (placement, ltr, rtl) in [
        (Auto, (200.0, 174.0), (160.0, 174.0)),
        (Below, (200.0, 174.0), (160.0, 174.0)),
        (Above, (200.0, 100.0), (160.0, 100.0)),
        (Before, (100.0, 150.0), (260.0, 150.0)),
        (After, (260.0, 150.0), (100.0, 150.0)),
    ] {
        assert_eq!(at(placement).corner(), ltr, "{placement:?}");
        let mirrored = Placed {
            direction: Direction::Rtl,
            ..at(placement)
        };
        assert_eq!(mirrored.corner(), rtl, "{placement:?} right to left");
    }
}

#[test]
fn a_popover_flips_where_there_is_no_room_and_stays_in_the_window() {
    use TooltipPlacement::{Above, After, Auto, Before, Below};
    let corner = |x, y, placement| Placed::new(x, y, placement).corner();
    assert_eq!(corner(200.0, 370.0, Auto), (200.0, 320.0));
    assert_eq!(corner(200.0, 370.0, Below), (200.0, 320.0));
    assert_eq!(corner(200.0, 10.0, Above), (200.0, 34.0));
    assert_eq!(corner(20.0, 150.0, Before), (80.0, 150.0));
    assert_eq!(corner(430.0, 150.0, After), (330.0, 150.0));
    // No room under the anchor's top edge: it goes up as far as it must.
    assert_eq!(corner(200.0, 380.0, After), (260.0, 350.0));
}

#[test]
fn the_margin_of_a_popover_is_the_gap_to_its_anchor() {
    use TooltipPlacement::{Above, After, Auto, Before, Below};
    let corner = |y, placement| {
        Placed {
            margin: 8.0,
            ..Placed::new(200.0, y, placement)
        }
        .corner()
    };
    // Below it shifts the panel along as well, as it always has.
    assert_eq!(corner(150.0, Auto), (208.0, 182.0));
    assert_eq!(corner(150.0, Above), (208.0, 92.0));
    assert_eq!(corner(150.0, Before), (92.0, 150.0));
    assert_eq!(corner(150.0, After), (268.0, 150.0));
    // `Auto` flips with no gap, as before; `Below` keeps it.
    assert_eq!(corner(370.0, Auto), (208.0, 320.0));
    assert_eq!(corner(370.0, Below), (208.0, 312.0));
}

#[test]
fn an_open_popover_follows_a_new_placement_and_a_scrolled_anchor() {
    let view = |placement| {
        move |ui: &mut Ui<'_>| {
            let room = Edges::new(150.0, 0.0, 400.0, 200.0);
            let style = Style::default()
                .width(Length::Percent(1.0))
                .height(Length::Px(300.0));
            let page = Style::default()
                .width(Length::Percent(1.0))
                .padding_sides(room);
            ui.keyed("list", |ui| {
                ui.scroll(style, |ui| {
                    ui.keyed("page", |ui| {
                        ui.column(page, |ui| {
                            let size = Style::button()
                                .width(Length::Px(60.0))
                                .height(Length::Px(24.0));
                            ui.keyed("anchor", |ui| ui.button(Button::new("A").style(size)));
                            ui.keyed("pop", |ui| {
                                let options = PopoverOptions {
                                    placement,
                                    ..bare_popover()
                                };
                                ui.popover(
                                    true,
                                    options,
                                    |_| (),
                                    |ui| {
                                        ui.column(
                                            Style::default().height(Length::Px(50.0)),
                                            |_| (),
                                        );
                                    },
                                );
                            });
                        });
                    });
                });
            });
        }
    };
    let corner = |context: &Context| {
        let rect = bounds(context, &["list", "page", "anchor", "pop"]);
        (rect.x, rect.y)
    };
    let mut context = Context::new();
    frame(&mut context, view(TooltipPlacement::After));
    assert_eq!(corner(&context), (260.0, 150.0));
    // Nothing but the placement changes.
    frame(&mut context, view(TooltipPlacement::Above));
    assert_eq!(corner(&context), (200.0, 100.0));
    frame(&mut context, view(TooltipPlacement::Before));
    context.event(Event::pointer_moved(Point { x: 10.0, y: 10.0 }));
    context.event(Event::scroll(0.0, 100.0));
    frame(&mut context, view(TooltipPlacement::Before));
    assert_eq!(corner(&context), (100.0, 50.0));
}
