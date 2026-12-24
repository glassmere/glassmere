//! What has the focus while a modal dialog is open, and once it has closed.
mod support;

use glassmere_core::{
    Action, Button, Context, DialogOptions, Event, Key, Length, Modifiers, NodeId, NumberOptions,
    PopoverOptions, Style, TextEdit, Ui,
};
use glassmere_scene::Size;
use support::{Driven, act, key, on};

const ROOT: Size = Size::new(700.0, 500.0);

/// The message type of a `Driven` view over state `S`.
type Handler<S> = glassmere_core::app::Action<S>;

#[derive(Default)]
struct Page {
    /// A dialog without anything that takes the focus.
    busy: bool,
    lower: bool,
    upper: bool,
    /// As `busy`, above the others.
    empty: bool,
    /// Two that float, each with a button.
    windows: bool,
    popover: bool,
    /// The opener, as while what it started goes on.
    disabled: bool,
    other_gone: bool,
    amount: f64,
    clicks: u32,
}

fn page(state: &Page, ui: &mut Ui<'_, Handler<Page>>) {
    ui.keyed("opener", |ui| {
        ui.button(Button::new("Opener").enabled(!state.disabled))
    });
    if !state.other_gone {
        ui.keyed("other", |ui| ui.button("Other"));
    }
    let ignored = |_| act(|_: &mut Page| {});
    ui.popover(state.popover, PopoverOptions::default(), ignored, |ui| {
        ui.keyed("inside", |ui| ui.button("Inside"));
    });
    let dialog = DialogOptions::new;
    ui.dialog("busy", state.busy, dialog("Busy"), ignored, |ui| {
        ui.label("Please wait");
    });
    ui.dialog("lower", state.lower, dialog("Lower"), ignored, |ui| {
        let options = NumberOptions::default().range(10.0, 100.0);
        let amount = on(|state: &mut Page, amount| state.amount = amount);
        ui.number_input("Amount", state.amount, options, amount);
        ui.keyed("kind", |ui| {
            ui.combo_box("Kind", 0, &["Red", "Green"], |_| act(|_: &mut Page| {}))
        });
        let ok = Button::new("OK").on_click(act(|state: &mut Page| state.clicks += 1));
        ui.keyed("ok", |ui| ui.button(ok));
    });
    ui.dialog("upper", state.upper, dialog("Upper"), ignored, |ui| {
        ui.keyed("yes", |ui| ui.button("Yes"));
    });
    ui.dialog("empty", state.empty, dialog("Empty"), ignored, |ui| {
        ui.label("Please wait");
    });
    for key in ["one", "two"] {
        let floating = dialog(key).modal(false);
        ui.dialog(
            format!("window-{key}"),
            state.windows,
            floating,
            ignored,
            |ui| {
                ui.keyed(key, |ui| ui.button(key));
            },
        );
    }
}

/// The page with the focus on the button that opens what is opened next.
fn started() -> Driven<Page> {
    let state = Page {
        amount: 20.0,
        ..Page::default()
    };
    let mut driven = Driven::new(ROOT, state, page);
    let opener = named(&driven.context, "opener");
    driven.context.action(opener, Action::Focus);
    settle(&mut driven);
    driven
}

/// Changes the state and runs the frames that a host runs.
fn change(driven: &mut Driven<Page>, change: impl FnOnce(&mut Page)) {
    change(driven.state_mut());
    settle(driven);
}

fn request(driven: &mut Driven<Page>, key: &'static str) {
    driven.effects(move |_, effects| effects.request_focus(key));
    settle(driven);
}

fn settle(driven: &mut Driven<Page>) {
    driven.frame();
    for _ in 0..10 {
        if !driven.context.animating() {
            return;
        }
        driven.frame();
    }
    panic!("the view is declared without end");
}

fn named(context: &Context, key: &str) -> NodeId {
    let mut left = vec![context.root()];
    while let Some(id) = left.pop() {
        if context.details(id).unwrap().key == key {
            return id;
        }
        left.extend(context.node(id).unwrap().children);
    }
    panic!("nothing is declared with the key {key}");
}

fn focused(driven: &Driven<Page>) -> String {
    driven.context.focused().map_or_else(
        || "none".into(),
        |id| driven.context.details(id).unwrap().key,
    )
}

fn insert(driven: &mut Driven<Page>, text: &str) {
    driven
        .context
        .event(Event::Text(TextEdit::Insert(text.into())));
    settle(driven);
}

/// The field would send what it holds as soon as it lost the focus: 10 for
/// the 1 of a 15.
#[test]
fn a_request_beneath_a_modal_dialog_leaves_what_is_typed_in_it() {
    let mut driven = started();
    change(&mut driven, |state| state.lower = true);
    assert_eq!(focused(&driven), "$field");
    driven.context.event(Event::Text(TextEdit::SelectAll));
    insert(&mut driven, "1");
    request(&mut driven, "other");
    insert(&mut driven, "5");
    let field = driven.context.node(named(&driven.context, "$field"));
    assert_eq!(field.unwrap().value.as_deref(), Some("15"));
    assert_eq!(driven.state().amount, 20.0);
}

#[test]
fn a_request_beneath_a_modal_dialog_leaves_a_held_key_its_click() {
    let mut driven = started();
    change(&mut driven, |state| state.lower = true);
    request(&mut driven, "ok");
    driven.context.event(Event::KeyDown {
        key: Key::Space,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    settle(&mut driven);
    request(&mut driven, "other");
    driven.context.event(Event::KeyUp(Key::Space));
    settle(&mut driven);
    assert_eq!(driven.state().clicks, 1);
}

#[test]
fn a_popover_that_opens_beneath_a_modal_dialog_leaves_its_list_open() {
    let mut driven = started();
    change(&mut driven, |state| state.lower = true);
    let kind = named(&driven.context, "kind");
    driven.context.action(kind, Action::Focus);
    driven.context.action(kind, Action::Expand);
    settle(&mut driven);
    change(&mut driven, |state| state.popover = true);
    assert_eq!(driven.context.focused(), Some(kind));
    assert_eq!(driven.context.node(kind).unwrap().expanded, Some(true));
}

/// Each in turn, the last to ask first.
#[test]
fn a_popover_that_opened_beneath_a_modal_dialog_has_the_focus_after_it() {
    let mut driven = started();
    change(&mut driven, |state| state.lower = true);
    change(&mut driven, |state| state.popover = true);
    change(&mut driven, |state| state.lower = false);
    assert_eq!(focused(&driven), "inside");
    change(&mut driven, |state| state.popover = false);
    assert_eq!(focused(&driven), "opener");
}

/// As a button in the dialog does that closes it and opens the other.
#[test]
fn the_opener_has_the_focus_after_what_opened_as_a_dialog_closed() {
    for (popover, last) in [(true, "inside"), (false, "yes")] {
        let mut driven = started();
        change(&mut driven, |state| state.lower = true);
        change(&mut driven, |state| {
            state.lower = false;
            state.popover = popover;
            state.upper = !popover;
        });
        assert_eq!(focused(&driven), last);
        change(&mut driven, |state| {
            state.popover = false;
            state.upper = false;
        });
        assert_eq!(focused(&driven), "opener", "after {last}");
    }
}

#[test]
fn an_opener_that_is_disabled_until_the_dialog_closes_has_the_focus_after_it() {
    let mut driven = started();
    for open in [true, false] {
        change(&mut driven, |state| {
            state.lower = open;
            state.disabled = open;
        });
    }
    assert_eq!(focused(&driven), "opener");
}

#[test]
fn a_dialog_with_nothing_to_focus_gives_the_focus_back() {
    let mut driven = started();
    change(&mut driven, |state| state.busy = true);
    assert_eq!(focused(&driven), "none");
    change(&mut driven, |state| state.busy = false);
    assert_eq!(focused(&driven), "opener");
    change(&mut driven, |state| state.busy = true);
    request(&mut driven, "other");
    assert_eq!(focused(&driven), "none");
    change(&mut driven, |state| state.busy = false);
    assert_eq!(focused(&driven), "other");
}

/// Nothing has the focus then, and the windows above it are in reach.
#[test]
fn tab_goes_round_the_windows_above_a_dialog_with_nothing_to_focus() {
    let mut driven = started();
    change(&mut driven, |state| state.windows = true);
    change(&mut driven, |state| state.empty = true);
    assert_eq!(focused(&driven), "none");
    for next in ["one", "two", "one"] {
        key(&mut driven.context, Key::Tab);
        settle(&mut driven);
        assert_eq!(focused(&driven), next);
    }
    // And what had the focus before the dialog has it after them.
    change(&mut driven, |state| state.empty = false);
    change(&mut driven, |state| state.windows = false);
    assert_eq!(focused(&driven), "opener");
}

#[test]
fn a_request_into_the_lower_of_two_dialogs_is_met_when_the_upper_closes() {
    let mut driven = started();
    change(&mut driven, |state| state.lower = true);
    change(&mut driven, |state| state.upper = true);
    request(&mut driven, "ok");
    assert_eq!(focused(&driven), "yes");
    change(&mut driven, |state| state.upper = false);
    assert_eq!(focused(&driven), "ok");
    change(&mut driven, |state| state.lower = false);
    assert_eq!(focused(&driven), "opener");
}

/// As a button in the upper one that saves and closes all does.
#[test]
fn a_request_beneath_two_dialogs_that_close_at_once_is_met() {
    for (over, last) in [("upper", "yes"), ("empty", "none")] {
        let mut driven = started();
        change(&mut driven, |state| state.lower = true);
        change(&mut driven, |state| {
            state.upper = over == "upper";
            state.empty = over == "empty";
        });
        request(&mut driven, "other");
        assert_eq!(focused(&driven), last);
        change(&mut driven, |state| {
            state.lower = false;
            state.upper = false;
            state.empty = false;
        });
        assert_eq!(focused(&driven), "other", "{over}");
    }
}

/// Whichever of them is declared first.
#[test]
fn what_had_the_focus_last_has_it_after_two_windows_that_close_at_once() {
    for order in [["one", "two"], ["two", "one"]] {
        let mut driven = started();
        change(&mut driven, |state| state.windows = true);
        for key in ["opener", order[0], "other", order[1]] {
            let widget = named(&driven.context, key);
            driven.context.action(widget, Action::Focus);
            settle(&mut driven);
        }
        change(&mut driven, |state| state.windows = false);
        assert_eq!(focused(&driven), "other", "{order:?}");
    }
}

#[test]
fn the_opener_has_the_focus_after_two_dialogs_of_which_the_lower_closes_first() {
    let mut driven = started();
    change(&mut driven, |state| state.lower = true);
    change(&mut driven, |state| state.upper = true);
    change(&mut driven, |state| state.lower = false);
    assert_eq!(focused(&driven), "yes");
    change(&mut driven, |state| state.upper = false);
    assert_eq!(focused(&driven), "opener");
}

#[test]
fn the_opener_has_the_focus_when_what_asked_for_it_is_gone() {
    for upper in [false, true] {
        let mut driven = started();
        change(&mut driven, |state| state.lower = true);
        change(&mut driven, |state| state.upper = upper);
        request(&mut driven, "other");
        change(&mut driven, |state| state.upper = false);
        change(&mut driven, |state| state.other_gone = true);
        assert_eq!(focused(&driven), "$field", "under another one: {upper}");
        change(&mut driven, |state| state.lower = false);
        assert_eq!(focused(&driven), "opener", "under another one: {upper}");
    }
}

/// What had it is hidden, or has nothing left to scroll.
#[test]
fn a_modal_dialog_has_the_keyboard_when_what_had_it_there_takes_it_no_longer() {
    fn terms(read: &bool, ui: &mut Ui<'_, Handler<bool>>) {
        let ignored = |_| act(|_: &mut bool| {});
        ui.dialog("terms", true, DialogOptions::new("Terms"), ignored, |ui| {
            let lines = if *read { 20.0 } else { 200.0 };
            ui.keyed("text", |ui| {
                ui.scroll(Style::default().height(Length::Px(60.0)), |ui| {
                    let text = Style::default().height(Length::Px(lines)).shrink(0.0);
                    ui.container(text, |_| {});
                });
            });
            ui.keyed("later", |ui| {
                ui.button(Button::new("Later").style(Style::button().hidden(*read)))
            });
            ui.keyed("agree", |ui| ui.button("Agree"));
        });
    }
    for from in ["later", "text"] {
        let mut driven = Driven::new(ROOT, false, terms);
        let id = named(&driven.context, from);
        driven.context.action(id, Action::Focus);
        driven.frame();
        assert_eq!(driven.context.focused(), Some(id));
        *driven.state_mut() = true;
        driven.frame();
        let agree = named(&driven.context, "agree");
        assert_eq!(driven.context.focused(), Some(agree), "from the {from}");
    }
}
