mod support;

use glassmere_core::{
    Action, Axis, Button, ComboBox, Context, CustomWidget, Date, DialogOptions, Event, FocusRing,
    FocusScope, ItemId, Key, Label, Length, ListModel, ListState, Modifiers, MonospaceMeasurer,
    NumberOptions, Role, Semantics, SplitOptions, Style, TextEdit, TextInput, Ui,
    VirtualListOptions, WidgetBuilder, WidgetInput,
};
use glassmere_scene::{Color, Point, Primitive, Rect, Size};
use glassmere_widgets::UiWidgets;
use support::{Driven, act, center, click, key, misuse_reported, on};

const ROOT: Size = Size::new(600.0, 400.0);

/// The message type of a `Driven` view over state `S`.
type Handler<S> = glassmere_core::app::Action<S>;

fn frame(context: &mut Context, view: impl FnOnce(&mut Ui<'_>)) -> glassmere_core::FrameStats {
    context.run(ROOT, &mut MonospaceMeasurer, view)
}

fn shift_tab(context: &mut Context) {
    context.event(Event::KeyDown {
        key: Key::Tab,
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
        repeat: false,
    });
}

fn focused_key(context: &Context) -> String {
    context
        .focused()
        .and_then(|id| context.details(id))
        .map_or_else(|| "none".into(), |details| details.key)
}

#[test]
fn trapping_scopes_cycle_tab_and_remembered_scopes_reenter_on_their_last_child() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("page", |ui| {
            ui.column(Style::default(), |ui| {
                ui.keyed("before", |ui| ui.button("Before"));
                ui.keyed("group", |ui| {
                    ui.focus_scope(FocusScope::default(), Style::default(), |ui| {
                        ui.keyed("g1", |ui| ui.button("One"));
                        ui.keyed("g2", |ui| ui.button("Two"));
                        ui.keyed("g3", |ui| ui.button("Three"));
                    });
                });
                ui.keyed("after", |ui| ui.button("After"));
                ui.keyed("trap", |ui| {
                    ui.focus_scope(
                        FocusScope {
                            trap: true,
                            ..FocusScope::default()
                        },
                        Style::default(),
                        |ui| {
                            ui.keyed("t1", |ui| ui.button("T1"));
                            ui.keyed("t2", |ui| ui.button("T2"));
                        },
                    );
                });
            });
        });
    };
    frame(&mut context, view);
    // Remember: focus the middle child, leave, and re-enter from either side.
    let g2 = context.find(&["page", "group", "g2"]).unwrap();
    context.action(g2, Action::Focus);
    key(&mut context, Key::Tab);
    assert_eq!(
        focused_key(&context),
        "g3",
        "Tab inside a plain scope moves normally"
    );
    key(&mut context, Key::Tab);
    assert_eq!(focused_key(&context), "after");
    shift_tab(&mut context);
    assert_eq!(
        focused_key(&context),
        "g3",
        "the scope remembers its last child"
    );
    context.action(g2, Action::Focus);
    let before = context.find(&["page", "before"]).unwrap();
    context.action(before, Action::Focus);
    key(&mut context, Key::Tab);
    assert_eq!(
        focused_key(&context),
        "g2",
        "entering from the front lands on the memory"
    );
    // Trap: once inside, Tab and Shift+Tab never leave.
    let t1 = context.find(&["page", "trap", "t1"]).unwrap();
    context.action(t1, Action::Focus);
    key(&mut context, Key::Tab);
    assert_eq!(focused_key(&context), "t2");
    key(&mut context, Key::Tab);
    assert_eq!(focused_key(&context), "t1");
    shift_tab(&mut context);
    assert_eq!(focused_key(&context), "t2");
    // Outside the trap, traversal still reaches it and passes through.
    let after = context.find(&["page", "after"]).unwrap();
    context.action(after, Action::Focus);
    key(&mut context, Key::Tab);
    assert_eq!(focused_key(&context), "t2", "the trap remembers T2");
}

#[test]
fn restoring_scopes_return_focus_when_they_disappear() {
    let mut context = Context::new();
    let view = |show: bool| {
        move |ui: &mut Ui<'_>| {
            ui.keyed("page", |ui| {
                ui.column(Style::default(), |ui| {
                    ui.keyed("opener", |ui| ui.button("Open"));
                    if show {
                        ui.keyed("panel", |ui| {
                            ui.focus_scope(
                                FocusScope {
                                    restore: true,
                                    ..FocusScope::default()
                                },
                                Style::default(),
                                |ui| {
                                    ui.keyed("inside", |ui| ui.button("Inside"));
                                },
                            );
                        });
                    }
                    ui.keyed("other", |ui| ui.button("Other"));
                });
            });
        }
    };
    frame(&mut context, view(true));
    let opener = context.find(&["page", "opener"]).unwrap();
    context.action(opener, Action::Focus);
    let inside = context.find(&["page", "panel", "inside"]).unwrap();
    context.action(inside, Action::Focus);
    frame(&mut context, view(true));
    frame(&mut context, view(false));
    assert_eq!(
        focused_key(&context),
        "opener",
        "focus returns to the opener"
    );
    // Without `restore`, a vanished focus is cleared.
    let plain = |show: bool| {
        move |ui: &mut Ui<'_>| {
            ui.keyed("opener", |ui| ui.button("Open"));
            if show {
                ui.keyed("panel", |ui| {
                    ui.focus_scope(FocusScope::default(), Style::default(), |ui| {
                        ui.keyed("inside", |ui| ui.button("Inside"));
                    });
                });
            }
        }
    };
    let mut context = Context::new();
    frame(&mut context, plain(true));
    context.action(context.find(&["opener"]).unwrap(), Action::Focus);
    context.action(context.find(&["panel", "inside"]).unwrap(), Action::Focus);
    frame(&mut context, plain(false));
    assert_eq!(focused_key(&context), "none");
}

#[derive(Default)]
struct Dialogs {
    open: bool,
    dismissed: usize,
    dismissible: bool,
    modal: bool,
}

/// A page behind one dialog. A dismissal (scrim or Escape) is `on_open(false)`
/// and is counted; the Cancel button is an ordinary click that closes it.
fn dialog_page(state: &Dialogs, ui: &mut Ui<'_, Handler<Dialogs>>) {
    ui.keyed("page", |ui| {
        ui.column(Style::default(), |ui| {
            ui.keyed("behind", |ui| ui.button("Behind"));
            ui.keyed("list", |ui| {
                ui.scroll(
                    Style::default()
                        .width(Length::Px(200.0))
                        .height(Length::Px(60.0)),
                    |ui| {
                        for index in 0..20 {
                            ui.keyed(format!("row-{index}"), |ui| {
                                ui.label(format!("Row {index}"));
                            });
                        }
                    },
                );
            });
        });
    });
    ui.dialog(
        "confirm",
        state.open,
        DialogOptions::new("Delete file?")
            .dismissible(state.dismissible)
            .modal(state.modal),
        on(|s: &mut Dialogs, open: bool| {
            if !open {
                s.dismissed += 1;
            }
            s.open = open;
        }),
        |ui| {
            ui.keyed("question", |ui| ui.label("This cannot be undone."));
            ui.keyed("actions", |ui| {
                ui.row(Style::default(), |ui| {
                    ui.keyed("cancel", |ui| {
                        ui.button(
                            Button::new("Cancel").on_click(act(|s: &mut Dialogs| s.open = false)),
                        )
                    });
                    ui.keyed("delete", |ui| ui.button("Delete"));
                });
            });
        },
    );
}

/// Escape closes a dismissible dialog and a button inside it closes it through
/// its own message, after a first dismissal.
fn assert_escape_and_buttons_close_the_dialog(driven: &mut Driven<Dialogs>) {
    // Escape dismisses too, but not when the dialog is not dismissible.
    driven.state_mut().open = true;
    driven.state_mut().dismissible = false;
    driven.frame();
    key(&mut driven.context, Key::Escape);
    driven.frame();
    assert!(driven.state().open, "non-dismissible dialogs ignore Escape");
    assert_eq!(driven.state().dismissed, 1);
    driven.state_mut().dismissible = true;
    driven.frame();
    key(&mut driven.context, Key::Escape);
    driven.frame();
    assert!(!driven.state().open);
    assert_eq!(driven.state().dismissed, 2);
    // A button inside the dialog closes it through its own message, which is
    // not a dismissal.
    driven.state_mut().open = true;
    driven.frame();
    let cancel = driven
        .context
        .find(&["$dialog:confirm", "$panel", "actions", "cancel"])
        .unwrap();
    assert!(driven.context.action(cancel, Action::Activate));
    driven.frame();
    assert!(!driven.state().open);
    assert_eq!(driven.state().dismissed, 2, "Cancel is not a dismissal");
}

#[test]
fn modal_dialogs_take_focus_trap_tab_block_pointer_and_wheel_and_restore_on_close() {
    let mut driven = Driven::new(
        ROOT,
        Dialogs {
            dismissible: true,
            modal: true,
            ..Dialogs::default()
        },
        dialog_page,
    );
    let behind = driven.context.find(&["page", "behind"]).unwrap();
    driven.context.action(behind, Action::Focus);
    driven.state_mut().open = true;
    driven.frame();
    let dialog = driven.context.find(&["$dialog:confirm"]).unwrap();
    let snapshot = driven.context.node(dialog).unwrap();
    assert_eq!(snapshot.semantics.role, Role::Dialog);
    assert_eq!(snapshot.semantics.label, "Delete file?");
    assert!(snapshot.modal);
    assert_eq!(
        snapshot.bounds.width, ROOT.width,
        "the layer covers the window"
    );
    let panel = driven
        .context
        .node(driven.context.find(&["$dialog:confirm", "$panel"]).unwrap())
        .unwrap();
    assert!(
        (panel.bounds.x + panel.bounds.width / 2.0 - ROOT.width / 2.0).abs() < 1.0,
        "centered"
    );
    assert_eq!(
        focused_key(&driven.context),
        "cancel",
        "initial focus lands on the first control"
    );
    key(&mut driven.context, Key::Tab);
    assert_eq!(focused_key(&driven.context), "delete");
    key(&mut driven.context, Key::Tab);
    assert_eq!(
        focused_key(&driven.context),
        "cancel",
        "Tab is trapped inside the dialog"
    );
    // The scrim wins hit testing over content behind it, and wheel input is blocked.
    let behind_point = center(&driven.context, &["page", "behind"]);
    assert_eq!(driven.context.hit_test(behind_point), Some(dialog));
    let scrim_quads = driven
        .context
        .scene()
        .primitives
        .iter()
        .filter(|primitive| matches!(primitive, Primitive::Quad { rect, .. } if rect.width == ROOT.width && rect.height == ROOT.height))
        .count();
    assert!(scrim_quads >= 1, "a scrim quad covers the window");
    let list = driven.context.find(&["page", "list"]).unwrap();
    driven.context.event(Event::pointer_moved(center(
        &driven.context,
        &["page", "list"],
    )));
    assert!(!driven.context.event(Event::scroll(0.0, 40.0)));
    assert_eq!(
        driven.context.node(list).unwrap().scroll.unwrap().offset,
        0.0
    );
    // Clicking the scrim dismisses: one message, the flag clears, the dialog goes.
    click(&mut driven.context, behind_point);
    driven.frame();
    assert_eq!(driven.state().dismissed, 1);
    assert!(!driven.state().open);
    assert_eq!(
        focused_key(&driven.context),
        "behind",
        "focus returns to the opener"
    );
    assert!(driven.context.find(&["$dialog:confirm"]).is_none());
    driven.frame();
    assert_eq!(driven.state().dismissed, 1, "dismissal is reported once");
    assert_escape_and_buttons_close_the_dialog(&mut driven);
}

/// Neither the pointer nor the keyboard reaches it there.
#[test]
fn assistive_technology_reaches_nothing_beneath_a_modal_dialog() {
    let state = Dialogs {
        open: true,
        modal: true,
        ..Dialogs::default()
    };
    let mut driven = Driven::new(ROOT, state, dialog_page);
    let behind = driven.context.find(&["page", "behind"]).unwrap();
    let list = driven.context.find(&["page", "list"]).unwrap();
    for (beneath, action) in [
        (behind, Action::Focus),
        (behind, Action::Activate),
        (list, Action::ScrollBy(40.0)),
    ] {
        assert!(
            !driven.context.action(beneath, action.clone()),
            "{action:?}"
        );
    }
    assert_eq!(focused_key(&driven.context), "cancel");
    driven.state_mut().modal = false;
    driven.frame();
    assert!(driven.context.action(behind, Action::Focus));
    assert_eq!(focused_key(&driven.context), "behind");
}

#[test]
fn non_modal_dialogs_float_without_blocking_and_dialogs_stack_in_order() {
    let mut driven = Driven::new(
        ROOT,
        Dialogs {
            open: true,
            dismissible: true,
            ..Dialogs::default()
        },
        dialog_page,
    );
    let dialog = driven.context.find(&["$dialog:confirm"]).unwrap();
    assert!(!driven.context.node(dialog).unwrap().modal);
    let behind = driven.context.find(&["page", "behind"]).unwrap();
    assert_eq!(
        driven
            .context
            .hit_test(center(&driven.context, &["page", "behind"])),
        Some(behind)
    );
    driven.context.action(behind, Action::Focus);
    key(&mut driven.context, Key::Tab);
    assert_ne!(focused_key(&driven.context), "behind");
    // Tab from content walks into the floating dialog and out again.
    let keys: Vec<_> = (0..4)
        .map(|_| {
            key(&mut driven.context, Key::Tab);
            focused_key(&driven.context)
        })
        .collect();
    assert!(keys.contains(&"cancel".to_owned()) && keys.contains(&"behind".to_owned()));
    // Escape closes the window that has the keyboard: not the dialog while
    // focus is in the content behind it, the dialog once focus is in it.
    driven.context.action(behind, Action::Focus);
    key(&mut driven.context, Key::Escape);
    driven.frame();
    assert!(driven.state().open, "Escape in the content leaves it open");
    let cancel = driven
        .context
        .find(&["$dialog:confirm", "$panel", "actions", "cancel"])
        .unwrap();
    driven.context.action(cancel, Action::Focus);
    key(&mut driven.context, Key::Escape);
    driven.frame();
    assert!(!driven.state().open, "Escape in the dialog closes it");
}

/// The scrim does not cover it, so its field can be pressed and typed in.
#[test]
fn a_dialog_that_floats_above_a_modal_one_keeps_the_focus_a_press_gives_it() {
    let mut driven = floating_above_a_modal_one(|ui| {
        ui.keyed("ok", |ui| ui.button("OK"));
    });
    assert_eq!(focused_key(&driven.context), "ok", "the modal one opened");
    let name = center(&driven.context, &["$dialog:floating", "$panel", "name"]);
    click(&mut driven.context, name);
    type_letters(&mut driven);
}

#[test]
fn a_dialog_that_floats_above_a_modal_one_with_nothing_to_focus_keeps_the_focus() {
    let mut driven = floating_above_a_modal_one(|ui| ui.label("Please wait"));
    type_letters(&mut driven);
    for next in ["clear", "name"] {
        key(&mut driven.context, Key::Tab);
        driven.frame();
        assert_eq!(focused_key(&driven.context), next);
    }
}

fn type_letters(driven: &mut Driven<(bool, String)>) {
    for letter in ["a", "b"] {
        driven.frame();
        assert_eq!(focused_key(&driven.context), "name");
        let edit = TextEdit::Insert(letter.into());
        driven.context.event(Event::Text(edit));
    }
    driven.frame();
    assert_eq!(driven.state().1, "ab");
}

/// The field of the floating dialog had the focus when the modal one opened.
fn floating_above_a_modal_one(
    content: impl Fn(&mut Ui<'_, Handler<(bool, String)>>) + 'static,
) -> Driven<(bool, String)> {
    let state = (false, String::new());
    let mut driven = Driven::new(ROOT, state, move |(modal, text): &(bool, String), ui| {
        let over = DialogOptions::new("Modal");
        ui.dialog("modal", *modal, over, on(|_, _| ()), &content);
        let floating = DialogOptions::new("Floating").modal(false);
        ui.dialog("floating", true, floating, on(|_, _| ()), |ui| {
            let typed = on(|state: &mut (bool, String), text| state.1 = text);
            ui.keyed("name", |ui| {
                ui.text_input(TextInput::new("Name"), text, typed)
            });
            ui.keyed("clear", |ui| ui.button("Clear"));
        });
    });
    let name = center(&driven.context, &["$dialog:floating", "$panel", "name"]);
    click(&mut driven.context, name);
    driven.frame();
    assert_eq!(focused_key(&driven.context), "name");
    driven.state_mut().0 = true;
    driven.frame();
    driven
}

#[derive(Default)]
struct Saving {
    saving: bool,
    dismissed: bool,
    behind: u32,
}

/// Neither do the pointer and assistive technology.
#[test]
fn the_keyboard_does_not_reach_what_a_disabled_modal_dialog_covers() {
    let mut driven = Driven::new(ROOT, Saving::default(), |state: &Saving, ui| {
        let click = act(|state: &mut Saving| state.behind += 1);
        ui.keyed("behind", |ui| {
            ui.button(Button::new("Behind").on_click(click))
        });
        ui.enabled(!state.saving, |ui| {
            let dismiss = on(|state: &mut Saving, _| state.dismissed = true);
            ui.dialog("save", true, DialogOptions::new("Save"), dismiss, |ui| {
                ui.keyed("save", |ui| ui.button("Save"));
            });
        });
    });
    assert_eq!(focused_key(&driven.context), "save");
    driven.state_mut().saving = true;
    driven.frame();
    for pressed in [Key::Space, Key::Tab, Key::Space, Key::Escape] {
        key(&mut driven.context, pressed);
        driven.context.event(Event::KeyUp(pressed));
        driven.frame();
        assert_eq!(focused_key(&driven.context), "none", "{pressed:?}");
    }
    assert_eq!(driven.state().behind, 0);
    assert!(
        !driven.state().dismissed,
        "a disabled dialog cannot be left"
    );
    driven.state_mut().saving = false;
    driven.frame();
    assert_eq!(focused_key(&driven.context), "save");
}

#[derive(Default)]
struct Stack {
    outer: bool,
    inner: bool,
}

fn stacked(state: &Stack, ui: &mut Ui<'_, Handler<Stack>>) {
    ui.keyed("behind", |ui| ui.button("Behind"));
    ui.dialog(
        "outer",
        state.outer,
        DialogOptions::new("Outer"),
        on(|s: &mut Stack, open: bool| s.outer = open),
        |ui| {
            ui.keyed("outer-ok", |ui| ui.button("OK"));
            ui.dialog(
                "inner",
                state.inner,
                DialogOptions::new("Inner"),
                on(|s: &mut Stack, open: bool| s.inner = open),
                |ui| {
                    ui.keyed("inner-ok", |ui| ui.button("OK"));
                },
            );
        },
    );
}

#[test]
fn stacked_modals_keep_the_top_one_in_front_and_escape_closes_only_it() {
    let mut driven = Driven::new(
        ROOT,
        Stack {
            outer: true,
            inner: true,
        },
        stacked,
    );
    let root_children = driven.context.node(driven.context.root()).unwrap().children;
    let names: Vec<_> = root_children
        .iter()
        .map(|id| driven.context.details(*id).unwrap().key)
        .collect();
    assert_eq!(
        names,
        ["behind", "$dialog:outer", "$dialog:inner"],
        "inner paints last"
    );
    assert_eq!(focused_key(&driven.context), "inner-ok");
    key(&mut driven.context, Key::Tab);
    assert_eq!(
        focused_key(&driven.context),
        "inner-ok",
        "trapped in the top modal"
    );
    key(&mut driven.context, Key::Escape);
    driven.frame();
    assert!(driven.state().outer && !driven.state().inner);
    assert_eq!(
        focused_key(&driven.context),
        "outer-ok",
        "focus falls back into the remaining modal"
    );
}

#[derive(Default)]
struct Nested {
    outer: bool,
    inner: bool,
    opener_gone: bool,
}

/// The shape of the `dialogs` example: a button opens a dialog whose own
/// button opens a second one over it.
fn nested(state: &Nested, ui: &mut Ui<'_, Handler<Nested>>) {
    if !state.opener_gone {
        ui.keyed("open", |ui| {
            ui.button(Button::new("Delete file").on_click(act(|s: &mut Nested| s.outer = true)));
        });
    }
    ui.keyed("other", |ui| ui.button("Other"));
    ui.dialog(
        "outer",
        state.outer,
        DialogOptions::new("Outer"),
        on(|s: &mut Nested, open: bool| s.outer = open),
        |ui| {
            ui.keyed("more", |ui| {
                ui.button(Button::new("More").on_click(act(|s: &mut Nested| s.inner = true)));
            });
            ui.keyed("cancel", |ui| {
                ui.button(Button::new("Cancel").on_click(act(|s: &mut Nested| s.outer = false)));
            });
            ui.dialog(
                "inner",
                state.inner,
                DialogOptions::new("Inner"),
                on(|s: &mut Nested, open: bool| s.inner = open),
                |ui| {
                    ui.keyed("done", |ui| {
                        ui.button(
                            Button::new("Done").on_click(act(|s: &mut Nested| s.inner = false)),
                        );
                    });
                    ui.keyed("close-all", |ui| {
                        ui.button(Button::new("Close all").on_click(act(|s: &mut Nested| {
                            s.inner = false;
                            s.outer = false;
                        })));
                    });
                },
            );
        },
    );
}

/// Presses Enter on the focused control and runs the view it changes.
fn enter(driven: &mut Driven<Nested>) {
    key(&mut driven.context, Key::Enter);
    driven.frame();
}

#[test]
fn closing_nested_dialogs_returns_focus_to_each_opener() {
    let mut driven = Driven::new(ROOT, Nested::default(), nested);
    let open = driven.context.find(&["open"]).unwrap();
    driven.context.action(open, Action::Focus);
    enter(&mut driven);
    assert_eq!(focused_key(&driven.context), "more");
    enter(&mut driven);
    assert_eq!(focused_key(&driven.context), "done");
    key(&mut driven.context, Key::Escape);
    driven.frame();
    assert_eq!(
        focused_key(&driven.context),
        "more",
        "closing the inner dialog returns to its opener"
    );
    key(&mut driven.context, Key::Escape);
    driven.frame();
    assert!(!driven.state().outer);
    assert_eq!(
        focused_key(&driven.context),
        "open",
        "closing the outer dialog returns to its opener"
    );

    // Done and Cancel, by pointer, end in the same place.
    enter(&mut driven);
    enter(&mut driven);
    let done = center(&driven.context, &["$dialog:inner", "$panel", "done"]);
    click(&mut driven.context, done);
    driven.frame();
    assert_eq!(focused_key(&driven.context), "more");
    let cancel = center(&driven.context, &["$dialog:outer", "$panel", "cancel"]);
    click(&mut driven.context, cancel);
    driven.frame();
    assert_eq!(focused_key(&driven.context), "open");

    // Both closing at once also lands on the first opener.
    enter(&mut driven);
    enter(&mut driven);
    key(&mut driven.context, Key::Tab);
    assert_eq!(focused_key(&driven.context), "close-all");
    enter(&mut driven);
    assert!(!driven.state().outer && !driven.state().inner);
    assert_eq!(focused_key(&driven.context), "open");
}

/// The question goes and the answer comes in one frame.
#[test]
fn a_dialog_that_replaces_another_gives_the_focus_back_to_the_opener() {
    let mut driven = Driven::new(ROOT, "", |open: &&'static str, ui| {
        ui.keyed("opener", |ui| ui.button("Delete"));
        for name in ["question", "answer"] {
            let options = DialogOptions::new(name);
            ui.dialog(name, *open == name, options, on(|_, _| ()), |ui| {
                ui.keyed(name, |ui| ui.button("OK"));
            });
        }
    });
    let opener = driven.context.find(&["opener"]).unwrap();
    driven.context.action(opener, Action::Focus);
    for (open, focused) in [
        ("question", "question"),
        ("answer", "answer"),
        ("", "opener"),
    ] {
        *driven.state_mut() = open;
        driven.frame();
        assert_eq!(focused_key(&driven.context), focused);
    }
}

#[test]
fn a_dialog_whose_opener_is_gone_closes_without_a_stale_focus() {
    let mut driven = Driven::new(ROOT, Nested::default(), nested);
    let open = driven.context.find(&["open"]).unwrap();
    driven.context.action(open, Action::Focus);
    enter(&mut driven);
    driven.state_mut().opener_gone = true;
    driven.frame();
    enter(&mut driven);
    key(&mut driven.context, Key::Escape);
    driven.frame();
    assert_eq!(focused_key(&driven.context), "more");
    key(&mut driven.context, Key::Escape);
    driven.frame();
    assert!(!driven.state().outer);
    assert_eq!(
        focused_key(&driven.context),
        "none",
        "no focus on a removed node"
    );
    key(&mut driven.context, Key::Tab);
    assert_eq!(focused_key(&driven.context), "other", "Tab starts over");
}

#[derive(Default)]
struct Pad {
    volume: f64,
}

fn pad(state: &Pad, ui: &mut Ui<'_, Handler<Pad>>) {
    ui.keyed("pad", |ui| {
        ui.focus_scope(
            FocusScope {
                arrows: true,
                ..FocusScope::default()
            },
            Style::default().gap(10.0),
            |ui| {
                ui.keyed("top", |ui| {
                    ui.row(Style::default().gap(10.0), |ui| {
                        ui.keyed("nw", |ui| ui.button("NW"));
                        ui.keyed("ne", |ui| ui.button("NE"));
                    });
                });
                ui.keyed("bottom", |ui| {
                    ui.row(Style::default().gap(10.0), |ui| {
                        ui.keyed("sw", |ui| ui.button("SW"));
                        ui.keyed("se", |ui| ui.button("SE"));
                    });
                });
                ui.keyed("volume", |ui| {
                    ui.slider(
                        "Volume",
                        state.volume,
                        0.0..=100.0,
                        10.0,
                        on(|s: &mut Pad, value: f64| s.volume = value),
                    );
                });
            },
        );
    });
    ui.keyed("outside", |ui| ui.button("Outside"));
}

#[test]
fn arrow_navigation_moves_between_scope_children_by_geometry_but_leaves_arrow_controls_alone() {
    let mut driven = Driven::new(ROOT, Pad { volume: 50.0 }, pad);
    driven.context.action(
        driven.context.find(&["pad", "top", "nw"]).unwrap(),
        Action::Focus,
    );
    key(&mut driven.context, Key::ArrowRight);
    assert_eq!(focused_key(&driven.context), "ne");
    key(&mut driven.context, Key::ArrowDown);
    assert_eq!(focused_key(&driven.context), "se");
    key(&mut driven.context, Key::ArrowLeft);
    assert_eq!(focused_key(&driven.context), "sw");
    key(&mut driven.context, Key::ArrowUp);
    assert_eq!(focused_key(&driven.context), "nw");
    assert!(
        !driven.context.event(Event::KeyDown {
            key: Key::ArrowLeft,
            modifiers: Modifiers::default(),
            repeat: false
        }),
        "nothing to the left"
    );
    assert_eq!(focused_key(&driven.context), "nw");
    // The slider keeps its arrows; focus stays and the value changes.
    let slider = driven.context.find(&["pad", "volume"]).unwrap();
    driven.context.action(slider, Action::Focus);
    key(&mut driven.context, Key::ArrowRight);
    driven.frame();
    assert_eq!(driven.state().volume, 60.0);
    assert_eq!(focused_key(&driven.context), "volume");
    // So does Home: the scope's first button is not where it goes.
    key(&mut driven.context, Key::Home);
    driven.frame();
    assert_eq!(driven.state().volume, 0.0);
    assert_eq!(focused_key(&driven.context), "volume");
    // Outside any arrow scope, arrows do not move focus.
    driven
        .context
        .action(driven.context.find(&["outside"]).unwrap(), Action::Focus);
    key(&mut driven.context, Key::ArrowUp);
    assert_eq!(focused_key(&driven.context), "outside");
}

/// Forty 30 px buttons in a scope whose arrows move the focus, in a 200 px
/// scroll view.
fn long_list(ui: &mut Ui<'_>) {
    ui.keyed("view", |ui| {
        let view = Style::default()
            .width(Length::Px(300.0))
            .height(Length::Px(200.0));
        ui.scroll(view, |ui| {
            let arrows = FocusScope {
                arrows: true,
                ..FocusScope::default()
            };
            ui.keyed("list", |ui| {
                ui.focus_scope(arrows, Style::default().gap(0.0), |ui| {
                    for index in 0..40 {
                        ui.keyed(index.to_string(), |ui| {
                            ui.button(
                                Button::new(format!("Row {index}"))
                                    .style(Style::default().height(Length::Px(30.0))),
                            )
                        });
                    }
                });
            });
        });
    });
}

/// The row of `long_list` that has the focus, if it is whole in the view.
fn focused_row_in_view(context: &Context) -> Option<usize> {
    let id = context.focused()?;
    let node = context.node(id)?;
    let row = context.details(id)?.key.parse().ok()?;
    (node.clip.height >= node.bounds.height).then_some(row)
}

#[test]
fn page_keys_and_home_and_end_move_focus_through_an_arrow_scope_and_keep_it_in_view() {
    let mut context = Context::new();
    frame(&mut context, long_list);
    context.action(context.find(&["view", "list", "0"]).unwrap(), Action::Focus);
    let mut visited = vec![0];
    for _ in 0..3 {
        key(&mut context, Key::PageDown);
        frame(&mut context, long_list);
        let row = focused_row_in_view(&context).expect("the focused row is out of view");
        assert!(row > *visited.last().unwrap(), "{row} after {visited:?}");
        visited.push(row);
    }
    // A page is most of the view, 200 px of 30 px rows, and not one row.
    assert!(visited[1] >= 4 && visited[1] <= 7, "{visited:?}");
    key(&mut context, Key::PageUp);
    frame(&mut context, long_list);
    assert_eq!(focused_row_in_view(&context), Some(visited[2]));

    key(&mut context, Key::End);
    frame(&mut context, long_list);
    assert_eq!(focused_row_in_view(&context), Some(39));
    // Past the last row there is nothing to go to, and the page stays put.
    key(&mut context, Key::PageDown);
    frame(&mut context, long_list);
    assert_eq!(focused_row_in_view(&context), Some(39));
    key(&mut context, Key::Home);
    frame(&mut context, long_list);
    assert_eq!(focused_row_in_view(&context), Some(0));
}

#[test]
fn home_moves_focus_to_the_first_row_when_the_wheel_scrolled_the_focused_one_away() {
    let mut context = Context::new();
    frame(&mut context, long_list);
    context.action(
        context.find(&["view", "list", "20"]).unwrap(),
        Action::Focus,
    );
    context.event(Event::pointer_moved(Point { x: 100.0, y: 100.0 }));
    context.event(Event::scroll(0.0, -10_000.0));
    frame(&mut context, long_list);
    assert_eq!(
        focused_row_in_view(&context),
        None,
        "the row is out of view"
    );
    key(&mut context, Key::Home);
    frame(&mut context, long_list);
    assert_eq!(focused_row_in_view(&context), Some(0));
}

#[test]
fn a_toolbar_row_takes_home_and_end_for_its_ends_and_leaves_page_keys_to_the_scroll_view() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| {
        ui.keyed("view", |ui| {
            ui.scroll(
                Style::default()
                    .width(Length::Px(300.0))
                    .height(Length::Px(100.0)),
                |ui| {
                    ui.keyed("bar", |ui| {
                        ui.focus_scope(
                            FocusScope {
                                arrows: true,
                                ..FocusScope::default()
                            },
                            Style::default(),
                            |ui| {
                                ui.keyed("row", |ui| {
                                    ui.row(Style::default().gap(4.0), |ui| {
                                        for name in ["a", "b", "c"] {
                                            ui.keyed(name, |ui| ui.button(name));
                                        }
                                    });
                                });
                            },
                        );
                    });
                    ui.keyed("tall", |ui| {
                        ui.label(Label::new("").style(Style::default().height(Length::Px(500.0))));
                    });
                },
            );
        });
    };
    frame(&mut context, view);
    context.action(
        context.find(&["view", "bar", "row", "b"]).unwrap(),
        Action::Focus,
    );
    key(&mut context, Key::End);
    assert_eq!(focused_key(&context), "c");
    key(&mut context, Key::Home);
    assert_eq!(focused_key(&context), "a");
    // Nothing is a page below in a row of buttons: the view scrolls.
    let offset = |context: &Context| {
        let view = context.find(&["view"]).unwrap();
        context.node(view).unwrap().scroll.unwrap().offset
    };
    assert_eq!(offset(&context), 0.0);
    key(&mut context, Key::PageDown);
    frame(&mut context, view);
    assert!(offset(&context) > 0.0);
    assert_eq!(focused_key(&context), "a");
}

/// A split between two buttons, in a scope whose arrows move the focus.
fn divided(_: &(), ui: &mut Ui<'_, Handler<()>>) {
    ui.keyed("pad", |ui| {
        ui.focus_scope(
            FocusScope {
                arrows: true,
                ..FocusScope::default()
            },
            Style::default(),
            |ui| {
                ui.keyed("above", |ui| ui.button("Above"));
                ui.keyed("split", |ui| {
                    ui.split(
                        0.5,
                        Axis::Horizontal,
                        SplitOptions {
                            style: Style::default()
                                .width(Length::Px(300.0))
                                .height(Length::Px(100.0)),
                            ..SplitOptions::default()
                        },
                        on(|_: &mut (), _: f32| ()),
                        |ui| ui.keyed("a", |ui| ui.label("A")),
                        |ui| ui.keyed("b", |ui| ui.label("B")),
                    );
                });
                ui.keyed("below", |ui| ui.button("Below"));
            },
        );
    });
}

#[test]
fn an_arrow_a_split_divider_does_not_take_leaves_the_focus_on_it() {
    let mut driven = Driven::new(ROOT, (), divided);
    let divider = driven.context.find(&["pad", "split", "$divider"]).unwrap();
    driven.context.action(divider, Action::Focus);
    // A horizontal divider moves with Left and Right; Up and Down are no
    // key of its own, and the scope must not take them to the buttons.
    for arrow in [Key::ArrowUp, Key::ArrowDown] {
        key(&mut driven.context, arrow);
        assert_eq!(focused_key(&driven.context), "$divider", "{arrow:?}");
    }
}

#[test]
#[cfg_attr(debug_assertions, should_panic(expected = "duplicate dialog key"))]
fn duplicate_dialog_keys_are_rejected() {
    let mut context = Context::new();
    frame(&mut context, |ui| {
        ui.dialog("same", true, DialogOptions::new("A"), |_: bool| (), |_| {});
        ui.dialog("same", true, DialogOptions::new("B"), |_: bool| (), |_| {});
    });
    assert!(
        misuse_reported(&context, "duplicate dialog key"),
        "not reported"
    );
}

/// What the scene draws in the theme's focus colour: bars and stroked paths.
fn rings(context: &Context) -> Vec<Primitive> {
    let focus = context.theme().focus;
    ring_primitives(context, focus)
}

fn ring_primitives(context: &Context, focus: Color) -> Vec<Primitive> {
    context
        .scene()
        .primitives
        .iter()
        .filter(|primitive| match primitive {
            Primitive::Quad { color, .. } => *color == focus,
            Primitive::Path {
                stroke: Some(stroke),
                ..
            } => stroke.color == focus,
            _ => false,
        })
        .cloned()
        .collect()
}

fn page_and_button(ui: &mut Ui<'_>) {
    let page = Style {
        width: Length::Percent(1.0),
        height: Length::Percent(1.0),
        padding: 40.0,
        ..Style::default()
    };
    ui.keyed("page", |ui| {
        ui.scroll(page, |ui| {
            ui.keyed("save", |ui| ui.button("Save"));
            // Taller than the window, so the page scrolls and can be focused.
            ui.keyed("tall", |ui| {
                ui.container(Style::default().height(Length::Px(900.0)), |_| {});
            });
        });
    });
}

#[test]
fn a_focus_ring_never_floods_a_node_that_has_no_opaque_background() {
    let mut context = Context::new();
    frame(&mut context, page_and_button);
    let page = context.find(&["page"]).unwrap();
    context.action(page, Action::Focus);
    frame(&mut context, page_and_button);
    assert_eq!(focused_key(&context), "page");
    let ring = rings(&context);
    assert_eq!(ring.len(), 4, "four edges");
    let middle = Point { x: 300.0, y: 300.0 };
    for edge in &ring {
        let Primitive::Quad { rect, .. } = edge else {
            panic!("a square node is ringed by bars, got {edge:?}");
        };
        assert!(!rect.contains(middle), "the ring must not cover the page");
        assert!(rect.width.min(rect.height) <= 2.0);
    }
}

/// A list of labels in a scroll area with room around it, as the memo
/// example has.
fn padded_list(ui: &mut Ui<'_>) {
    ui.keyed("panel", |ui| {
        ui.column(Style::default().padding(24.0), |ui| {
            ui.keyed("list", |ui| {
                ui.scroll(
                    Style::default()
                        .width(Length::Px(200.0))
                        .height(Length::Px(100.0)),
                    |ui| {
                        for i in 0..20 {
                            ui.label(format!("Item {i:03}"));
                        }
                    },
                );
            });
        });
    });
}

#[test]
fn a_scroll_areas_ring_goes_around_it_and_never_over_what_it_scrolls() {
    let mut context = Context::new();
    frame(&mut context, padded_list);
    let list = context.find(&["panel", "list"]).unwrap();
    context.action(list, Action::Focus);
    frame(&mut context, padded_list);
    assert_eq!(focused_key(&context), "list");
    let bounds = context.node(list).unwrap().bounds;
    let ring = rings(&context);
    assert_eq!(ring.len(), 4, "four edges");
    for edge in &ring {
        let Primitive::Quad { rect, .. } = edge else {
            panic!("a square node is ringed by bars, got {edge:?}");
        };
        let over = rect.intersect(bounds);
        assert!(
            over.width * over.height == 0.0,
            "{rect:?} lies over the list {bounds:?}"
        );
    }
}

#[test]
fn a_rounded_node_is_ringed_by_a_stroked_path_over_its_own_fill() {
    let mut context = Context::new();
    frame(&mut context, page_and_button);
    let save = context.find(&["page", "save"]).unwrap();
    context.action(save, Action::Focus);
    frame(&mut context, page_and_button);
    assert_eq!(focused_key(&context), "save");
    let ring = rings(&context);
    let [Primitive::Path { fill, stroke, path }] = ring.as_slice() else {
        panic!("one stroked path, got {ring:?}");
    };
    assert_eq!(*fill, None);
    assert_eq!(stroke.as_ref().unwrap().width, 2.0);
    // The stroke lies inside the node's box, which is what is repainted.
    let bounds = context.node(save).unwrap().bounds;
    let outline = path.bounds();
    assert!(outline.x >= bounds.x && outline.y >= bounds.y);
    assert!(outline.x + outline.width <= bounds.x + bounds.width);
    assert!(outline.y + outline.height <= bounds.y + bounds.height);
}

#[test]
fn a_click_shows_no_ring_on_a_button_and_the_keyboard_does() {
    let mut context = Context::new();
    frame(&mut context, page_and_button);
    frame(&mut context, page_and_button);
    let save = center(&context, &["page", "save"]);
    click(&mut context, save);
    frame(&mut context, page_and_button);
    assert_eq!(focused_key(&context), "save");
    assert!(rings(&context).is_empty(), "focused by the mouse");

    // The next key that could move focus brings the ring, on the same node.
    key(&mut context, Key::Tab);
    frame(&mut context, page_and_button);
    assert!(!rings(&context).is_empty(), "the keyboard took over");

    // And a press takes it away again.
    let save = center(&context, &["page", "save"]);
    click(&mut context, save);
    frame(&mut context, page_and_button);
    assert!(rings(&context).is_empty());
}

#[derive(Default)]
struct Field {
    text: String,
}

#[test]
fn a_text_input_keeps_its_ring_after_a_click() {
    let mut driven = Driven::new(ROOT, Field::default(), |state, ui| {
        ui.keyed("name", |ui| {
            ui.text_input(
                "Name",
                &state.text,
                on(|s: &mut Field, text: String| s.text = text),
            );
        });
    });
    let name = center(&driven.context, &["name"]);
    click(&mut driven.context, name);
    driven.frame();
    assert_eq!(focused_key(&driven.context), "name");
    assert!(
        !rings(&driven.context).is_empty(),
        "typing shows where it will go, however focus got there"
    );
}

#[test]
fn a_node_can_set_its_ring_or_have_none() {
    let view = |ring: Option<FocusRing>| {
        move |ui: &mut Ui<'_>| {
            let style = Style {
                focus_ring: ring,
                radius: 8.0,
                ..Style::default()
            };
            ui.keyed("save", |ui| ui.button(Button::new("Save").style(style)));
        }
    };
    let pink = Color::rgb(255, 0, 128);
    let mut context = Context::new();
    frame(
        &mut context,
        view(Some(FocusRing::new(3.0).color(pink).inset(1.0))),
    );
    let save = context.find(&["save"]).unwrap();
    context.action(save, Action::Focus);
    frame(
        &mut context,
        view(Some(FocusRing::new(3.0).color(pink).inset(1.0))),
    );
    let own = ring_primitives(&context, pink);
    let [Primitive::Path { stroke, path, .. }] = own.as_slice() else {
        panic!("one ring in the node's own colour, got {own:?}");
    };
    assert_eq!(stroke.as_ref().unwrap().width, 3.0);
    let bounds = context.node(save).unwrap().bounds;
    assert!(path.bounds().x >= bounds.x + 1.0, "inset from the edge");
    assert!(rings(&context).is_empty(), "the theme's colour is not used");

    frame(&mut context, view(Some(FocusRing::NONE)));
    assert!(ring_primitives(&context, pink).is_empty());
    assert!(rings(&context).is_empty());
    assert_eq!(focused_key(&context), "save", "it still has focus");
}

#[test]
fn a_focused_node_keeps_its_gradient() {
    let view = |ui: &mut Ui<'_>| {
        let style = Style::default()
            .background(Color::rgb(30, 30, 30))
            .gradient(glassmere_core::Gradient::linear(
                (0.0, 0.0),
                (0.0, 40.0),
                Color::rgb(255, 0, 0),
                Color::rgb(0, 0, 255),
            ));
        ui.keyed("save", |ui| ui.button(Button::new("Save").style(style)));
    };
    let mut context = Context::new();
    frame(&mut context, view);
    let save = context.find(&["save"]).unwrap();
    context.action(save, Action::Focus);
    frame(&mut context, view);
    let primitives = &context.scene().primitives;
    assert!(
        primitives
            .iter()
            .any(|primitive| matches!(primitive, Primitive::Gradient { .. })),
        "the ring is drawn over the gradient, not instead of it"
    );
    assert!(!rings(&context).is_empty());
}

/// A scroll container with a spacer and a button, and a plain pane beside it.
fn layout(tall: bool) -> impl Fn(&mut Ui<'_>) {
    move |ui| {
        ui.row(Style::default().gap(0.0), |ui| {
            ui.keyed("left", |ui| {
                let style = Style {
                    width: Length::Px(300.0),
                    height: Length::Px(300.0),
                    ..Style::default()
                };
                ui.scroll(style, |ui| {
                    ui.keyed("spacer", |ui| {
                        ui.container(Style::default().height(Length::Px(40.0)), |_| {});
                    });
                    ui.keyed("go", |ui| ui.button("Go"));
                    if tall {
                        ui.keyed("tall", |ui| {
                            ui.container(Style::default().height(Length::Px(900.0)), |_| {});
                        });
                    }
                });
            });
            ui.keyed("right", |ui| {
                let style = Style {
                    width: Length::Px(200.0),
                    height: Length::Px(300.0),
                    ..Style::default()
                };
                ui.container(style, |ui| ui.label("pane"));
            });
        });
    }
}

#[test]
fn layout_that_scrolls_nothing_takes_no_focus_from_a_click_or_from_tab() {
    let mut context = Context::new();
    let view = layout(false);
    frame(&mut context, &view);
    frame(&mut context, &view);
    // The empty part of the scroll container, its spacer and the pane.
    for at in [
        Point { x: 100.0, y: 250.0 },
        Point { x: 100.0, y: 10.0 },
        Point { x: 400.0, y: 100.0 },
    ] {
        click(&mut context, at);
        frame(&mut context, &view);
        assert_eq!(focused_key(&context), "none", "a click at {at:?}");
    }
    // Tab goes to the one thing there that is for the keyboard.
    key(&mut context, Key::Tab);
    frame(&mut context, &view);
    assert_eq!(focused_key(&context), "go");
    key(&mut context, Key::Tab);
    frame(&mut context, &view);
    assert_ne!(focused_key(&context), "left", "Tab does not stop on layout");
}

#[test]
fn a_container_that_scrolls_still_takes_focus_for_the_keyboard() {
    let mut context = Context::new();
    let view = layout(true);
    frame(&mut context, &view);
    frame(&mut context, &view);
    click(&mut context, Point { x: 100.0, y: 250.0 });
    frame(&mut context, &view);
    assert_eq!(focused_key(&context), "left", "arrow keys now scroll it");
    assert!(rings(&context).is_empty(), "and a click shows no ring");
}

#[derive(Default)]
struct Clicks {
    count: u32,
}

#[test]
fn a_node_that_opts_out_of_focus_still_reacts_to_the_pointer() {
    let mut driven = Driven::new(ROOT, Clicks::default(), |_, ui| {
        ui.keyed("before", |ui| ui.button("Before"));
        ui.keyed("quiet", |ui| {
            ui.button(
                Button::new("Quiet")
                    .style(Style::button().focusable(false))
                    .on_click(act(|s: &mut Clicks| s.count += 1)),
            )
        });
        ui.keyed("after", |ui| ui.button("After"));
    });
    let quiet = center(&driven.context, &["quiet"]);
    click(&mut driven.context, quiet);
    driven.frame();
    assert_eq!(driven.state().count, 1, "it was clicked");
    assert_eq!(focused_key(&driven.context), "none", "and took no focus");

    let before = driven.context.find(&["before"]).unwrap();
    driven.context.action(before, Action::Focus);
    driven.frame();
    key(&mut driven.context, Key::Tab);
    driven.frame();
    assert_eq!(focused_key(&driven.context), "after", "Tab skips it");
}

/// What covers a whole custom widget, to find it in the scene.
const PAINTED: Color = Color::rgb(1, 2, 3);

fn covered_widget_and_list(ui: &mut Ui<'_>) {
    ui.keyed("custom", |ui| {
        ui.widget(
            Style::default(),
            WidgetBuilder::new(|_: &WidgetInput| CustomWidget {
                size: Size::new(200.0, 40.0),
                semantics: Semantics {
                    role: Role::Button,
                    label: "covered".into(),
                    focusable: true,
                    ..Semantics::default()
                },
                primitives: vec![Primitive::Quad {
                    rect: Rect {
                        x: 0.0,
                        y: 0.0,
                        width: 200.0,
                        height: 40.0,
                    },
                    color: PAINTED,
                    radius: 8.0,
                }],
                ..CustomWidget::default()
            }),
        );
    });
    ui.keyed("list", |ui| {
        ui.virtual_list(
            &Five,
            &ListState::default(),
            VirtualListOptions {
                height: 150.0,
                row_height: 30.0,
                ..VirtualListOptions::default()
            },
            |_| (),
        );
    });
}

struct Five;
impl ListModel for Five {
    fn len(&self) -> usize {
        5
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

/// Where in the scene the last quad of one of `colors` is.
fn last_quad(context: &Context, colors: &[Color]) -> usize {
    context
        .scene()
        .primitives
        .iter()
        .rposition(|primitive| {
            matches!(primitive, Primitive::Quad { color, .. } if colors.contains(color))
        })
        .expect("a quad of the colour")
}

#[test]
fn a_focus_ring_is_drawn_over_what_a_custom_widget_paints_and_over_rows() {
    let mut context = Context::new();
    frame(&mut context, covered_widget_and_list);
    let theme = context.theme().clone();
    let first_ring = |context: &Context| {
        context
            .scene()
            .primitives
            .iter()
            .position(|primitive| rings(context).contains(primitive))
            .expect("a ring")
    };

    context.action(context.find(&["custom"]).unwrap(), Action::Focus);
    frame(&mut context, covered_widget_and_list);
    assert!(first_ring(&context) > last_quad(&context, &[PAINTED]));
    // The widget may paint the focus colour: a line of the window's colour
    // inside the ring sets the two apart.
    assert!(last_quad(&context, &[theme.window]) > last_quad(&context, &[PAINTED]));

    context.action(context.find(&["list"]).unwrap(), Action::Focus);
    frame(&mut context, covered_widget_and_list);
    assert_eq!(focused_key(&context), "list");
    assert!(first_ring(&context) > last_quad(&context, &[theme.row, theme.row_alternate]));
}

/// Tab goes on from a radio button that has the focus without being the chosen
/// one, as after a press the application did not take.
#[test]
fn tab_goes_on_from_a_radio_button_that_is_not_the_chosen_one() {
    let mut app = Driven::new(Size::new(300.0, 300.0), (), |(), ui| {
        ui.keyed("first", |ui| {
            ui.button("First");
        });
        ui.keyed("group", |ui| {
            ui.column(Style::default(), |ui| {
                ui.keyed("a", |ui| {
                    ui.radio("A", 0, 0, |_| act(|(): &mut ()| {}));
                });
                ui.keyed("b", |ui| {
                    ui.radio("B", 0, 1, |_| act(|(): &mut ()| {}));
                });
            });
        });
        ui.keyed("last", |ui| {
            ui.button("Last");
        });
    });
    for (shift, to) in [(false, "last"), (true, "first")] {
        let point = center(&app.context, &["group", "b"]);
        click(&mut app.context, point);
        app.frame();
        assert_eq!(app.context.focused(), app.context.find(&["group", "b"]));
        app.context.event(Event::KeyDown {
            key: Key::Tab,
            modifiers: Modifiers {
                shift,
                ..Modifiers::default()
            },
            repeat: false,
        });
        app.frame();
        assert_eq!(app.context.focused(), app.context.find(&[to]), "{shift}");
    }
}

/// What `form` shows and records.
#[derive(Default)]
struct Filled {
    name: String,
    quantity: f64,
    sent: u32,
    day: Option<Date>,
    subscribed: bool,
}

fn fields_scope() -> FocusScope {
    FocusScope {
        fields: true,
        ..FocusScope::default()
    }
}

/// One field per row, with what is not a field between them.
fn form(state: &Filled, ui: &mut Ui<'_, Handler<Filled>>) {
    ui.keyed("form", |ui| {
        ui.focus_scope(fields_scope(), Style::default(), |ui| {
            ui.keyed("name", |ui| {
                ui.text_input("Name", &state.name, on(|s: &mut Filled, v| s.name = v));
            });
            ui.keyed("secret", |ui| {
                ui.text_input(
                    TextInput::new("Password").password_with_reveal(),
                    "",
                    on(|_: &mut Filled, _: String| ()),
                );
            });
            ui.keyed("quantity", |ui| {
                ui.number_input(
                    "Quantity",
                    state.quantity,
                    NumberOptions::default(),
                    on(|s: &mut Filled, v| s.quantity = v),
                );
            });
            ui.keyed("between", |ui| ui.button("Not a field"));
            ui.keyed("off", |ui| {
                ui.enabled(false, |ui| {
                    ui.text_input("Off", "", on(|_: &mut Filled, _: String| ()));
                });
            });
            ui.keyed("gone", |ui| {
                ui.text_input(
                    TextInput::new("Hidden").style(Style::default().hidden(true)),
                    "",
                    on(|_: &mut Filled, _: String| ()),
                );
            });
            ui.keyed("search", |ui| {
                ui.text_input(
                    TextInput::new("Search").on_submit(act(|s: &mut Filled| s.sent += 1)),
                    "",
                    on(|_: &mut Filled, _: String| ()),
                );
            });
            ui.keyed("colour", |ui| {
                ui.combo_box(
                    "Colour",
                    0,
                    &["Red", "Blue"],
                    on(|_: &mut Filled, _: usize| ()),
                );
            });
            ui.keyed("news", |ui| {
                ui.checkbox(
                    "News",
                    state.subscribed,
                    on(|s: &mut Filled, v| s.subscribed = v),
                );
            });
            ui.keyed("dark", |ui| {
                ui.switch("Dark", false, on(|_: &mut Filled, _: bool| ()));
            });
            ui.keyed("born", |ui| {
                ui.date_input("Born", state.day, on(|s: &mut Filled, v| s.day = v));
            });
            ui.keyed("due", |ui| {
                ui.date_picker("Due", None, on(|_: &mut Filled, _: Date| ()));
            });
            ui.keyed("last", |ui| {
                ui.text_input("Last", "", on(|_: &mut Filled, _: String| ()));
            });
        });
    });
}

fn filled() -> Driven<Filled> {
    Driven::new(Size::new(600.0, 800.0), Filled::default(), form)
}

fn focus_field(driven: &mut Driven<Filled>, path: &[&str]) {
    let id = driven.context.find(path).unwrap();
    driven.context.action(id, Action::Focus);
    driven.frame();
}

/// The key of the field that has the focus: a number or date field's text is
/// one level in, under `$field`.
fn focused_field(context: &Context) -> String {
    let Some(mut id) = context.focused() else {
        return "none".into();
    };
    if context.details(id).is_some_and(|d| d.key == "$field") {
        id = context.node(id).unwrap().parent.unwrap();
    }
    context.details(id).unwrap().key
}

fn press(driven: &mut Driven<Filled>, pressed: Key) -> String {
    key(&mut driven.context, pressed);
    driven.frame();
    focused_field(&driven.context)
}

fn shift_press(driven: &mut Driven<Filled>, pressed: Key) -> String {
    driven.context.event(Event::KeyDown {
        key: pressed,
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
        repeat: false,
    });
    driven.frame();
    focused_field(&driven.context)
}

#[test]
fn enter_moves_to_the_next_field_in_tab_order_and_shift_enter_back() {
    let mut driven = filled();
    focus_field(&mut driven, &["form", "name"]);
    assert_eq!(press(&mut driven, Key::Enter), "secret");
    // Past the reveal button.
    assert_eq!(press(&mut driven, Key::Enter), "quantity");
    // Past the steppers, a button, a disabled and a hidden field.
    assert_eq!(press(&mut driven, Key::Enter), "search");
    focus_field(&mut driven, &["form", "quantity", "$field"]);
    assert_eq!(shift_press(&mut driven, Key::Enter), "secret");
    assert_eq!(shift_press(&mut driven, Key::Enter), "name");
    assert_eq!(shift_press(&mut driven, Key::Enter), "name");
}

#[test]
fn enter_stays_on_a_field_that_submits_and_on_the_last_field() {
    let mut driven = filled();
    focus_field(&mut driven, &["form", "search"]);
    assert_eq!(press(&mut driven, Key::Enter), "search");
    assert_eq!(driven.state().sent, 1);
    focus_field(&mut driven, &["form", "last"]);
    assert_eq!(press(&mut driven, Key::Enter), "last");
}

#[test]
fn enter_commits_a_number_and_a_date_before_moving() {
    let mut driven = filled();
    focus_field(&mut driven, &["form", "quantity", "$field"]);
    driven.context.event(Event::Text(TextEdit::SelectAll));
    driven
        .context
        .event(Event::Text(TextEdit::Insert("7".into())));
    assert_eq!(press(&mut driven, Key::Enter), "search");
    assert_eq!(driven.state().quantity, 7.0);
    focus_field(&mut driven, &["form", "born", "$field"]);
    driven
        .context
        .event(Event::Text(TextEdit::Insert("2026-09-21".into())));
    driven.frame();
    // The calendar button beside it is no field.
    assert_eq!(press(&mut driven, Key::Enter), "due");
    assert_eq!(driven.state().day, Date::new(2026, 9, 21));
}

#[test]
fn up_and_down_move_to_the_field_above_and_below_and_leave_left_and_right_to_the_caret() {
    let mut driven = filled();
    focus_field(&mut driven, &["form", "name"]);
    assert_eq!(press(&mut driven, Key::ArrowDown), "secret");
    assert_eq!(press(&mut driven, Key::ArrowUp), "name");
    assert_eq!(press(&mut driven, Key::ArrowUp), "name");
    assert_eq!(press(&mut driven, Key::ArrowRight), "name");
    assert_eq!(press(&mut driven, Key::ArrowLeft), "name");
    // Not with a modifier.
    assert_eq!(shift_press(&mut driven, Key::ArrowDown), "name");
    focus_field(&mut driven, &["form", "search"]);
    assert_eq!(press(&mut driven, Key::ArrowDown), "colour");
}

#[test]
fn fields_keep_the_keys_of_their_own() {
    let mut driven = filled();
    // A number field steps.
    focus_field(&mut driven, &["form", "quantity", "$field"]);
    assert_eq!(press(&mut driven, Key::ArrowUp), "quantity");
    assert_eq!(driven.state().quantity, 1.0);
    // A combo box opens, and its list takes the arrows and Enter.
    focus_field(&mut driven, &["form", "colour"]);
    assert_eq!(press(&mut driven, Key::Enter), "colour");
    assert_eq!(press(&mut driven, Key::ArrowDown), "colour");
    assert_eq!(press(&mut driven, Key::Enter), "colour");
    // A check box toggles, a date picker opens.
    focus_field(&mut driven, &["form", "news"]);
    assert_eq!(press(&mut driven, Key::Enter), "news");
    assert!(driven.state().subscribed);
    focus_field(&mut driven, &["form", "due"]);
    assert_eq!(press(&mut driven, Key::Enter), "due");
    assert!(driven.context.find(&["form", "due", "$popup"]).is_some());
}

#[test]
fn a_held_enter_moves_once() {
    let mut driven = filled();
    focus_field(&mut driven, &["form", "name"]);
    for repeat in [false, true, true, true] {
        driven.context.event(Event::KeyDown {
            key: Key::Enter,
            modifiers: Modifiers::default(),
            repeat,
        });
        driven.frame();
    }
    assert_eq!(focused_field(&driven.context), "secret");
    focus_field(&mut driven, &["form", "search"]);
    driven.context.event(Event::KeyDown {
        key: Key::Enter,
        modifiers: Modifiers::default(),
        repeat: true,
    });
    driven.frame();
    assert_eq!(driven.state().sent, 0);
}

#[test]
fn nothing_moves_while_an_input_method_composes() {
    let mut driven = filled();
    focus_field(&mut driven, &["form", "name"]);
    driven.context.event(Event::Text(TextEdit::Preedit {
        text: "\u{306b}".into(),
        selection: None,
    }));
    driven.frame();
    assert_eq!(press(&mut driven, Key::Enter), "name");
    assert_eq!(press(&mut driven, Key::ArrowDown), "name");
}

#[test]
fn a_suggestion_picked_with_enter_does_not_move_and_the_list_keeps_the_arrows() {
    let view = |_: &(), ui: &mut Ui<'_, Handler<()>>| {
        ui.keyed("form", |ui| {
            ui.focus_scope(fields_scope(), Style::default(), |ui| {
                ui.keyed("city", |ui| {
                    ui.autocomplete("City", "", &["Bratislava", "Brno"], on(|_: &mut (), _| ()));
                });
                ui.keyed("next", |ui| {
                    ui.text_input("Next", "", on(|_: &mut (), _: String| ()));
                });
            });
        });
    };
    let mut driven = Driven::new(ROOT, (), view);
    let city = driven.context.find(&["form", "city"]).unwrap();
    driven.context.action(city, Action::Focus);
    driven.frame();
    driven
        .context
        .event(Event::Text(TextEdit::Insert("Br".into())));
    driven.frame();
    for (pressed, label) in [
        (Key::ArrowDown, "city"),
        (Key::ArrowUp, "city"),
        (Key::Enter, "city"),
        // Nothing is highlighted any more: Enter is the form's.
        (Key::Enter, "next"),
    ] {
        key(&mut driven.context, pressed);
        driven.frame();
        assert_eq!(focused_field(&driven.context), label, "{pressed:?}");
    }
}

#[test]
fn a_multi_line_editor_and_a_trapping_scope_keep_the_keys_inside() {
    let view = |_: &(), ui: &mut Ui<'_, Handler<()>>| {
        ui.keyed("form", |ui| {
            ui.focus_scope(fields_scope(), Style::default(), |ui| {
                ui.keyed("trap", |ui| {
                    let trap = FocusScope {
                        trap: true,
                        ..FocusScope::default()
                    };
                    ui.focus_scope(trap, Style::default(), |ui| {
                        ui.keyed("inside", |ui| {
                            ui.text_input("Inside", "", on(|_: &mut (), _: String| ()));
                        });
                        // A scope with `fields` decides for what is in it.
                        ui.keyed("inner", |ui| {
                            ui.focus_scope(fields_scope(), Style::default(), |ui| {
                                ui.keyed("a", |ui| {
                                    ui.text_input("A", "", on(|_: &mut (), _: String| ()));
                                });
                            });
                        });
                    });
                });
                ui.keyed("outside", |ui| {
                    ui.text_input("Outside", "", on(|_: &mut (), _: String| ()));
                });
            });
        });
    };
    let mut driven = Driven::new(ROOT, (), view);
    let inside = driven.context.find(&["form", "trap", "inside"]).unwrap();
    driven.context.action(inside, Action::Focus);
    driven.frame();
    for (pressed, label) in [
        (Key::Enter, "a"),
        // The inner scope has one field: neither it nor the trap is left.
        (Key::Enter, "a"),
        (Key::ArrowDown, "a"),
    ] {
        key(&mut driven.context, pressed);
        driven.frame();
        assert_eq!(focused_field(&driven.context), label, "{pressed:?}");
    }
    driven.context.action(inside, Action::Focus);
    driven.frame();
    for (pressed, label) in [(Key::Enter, "a"), (Key::Enter, "a")] {
        key(&mut driven.context, pressed);
        driven.frame();
        assert_eq!(focused_field(&driven.context), label);
    }
}

#[test]
fn a_field_moved_to_by_key_is_scrolled_into_view() {
    let view = |_: &(), ui: &mut Ui<'_, Handler<()>>| {
        ui.keyed("view", |ui| {
            let size = Style::default()
                .width(Length::Px(300.0))
                .height(Length::Px(60.0));
            ui.scroll(size, |ui| {
                ui.keyed("form", |ui| {
                    ui.focus_scope(fields_scope(), Style::default(), |ui| {
                        for index in 0..10 {
                            ui.keyed(index.to_string(), |ui| {
                                ui.text_input(
                                    format!("Field {index}"),
                                    "",
                                    on(|_: &mut (), _: String| ()),
                                );
                            });
                        }
                    });
                });
            });
        });
    };
    let mut driven = Driven::new(ROOT, (), view);
    let first = driven.context.find(&["view", "form", "0"]).unwrap();
    driven.context.action(first, Action::Focus);
    for _ in 0..5 {
        key(&mut driven.context, Key::Enter);
        driven.frame();
    }
    let id = driven.context.focused().unwrap();
    let node = driven.context.node(id).unwrap();
    assert_eq!(focused_field(&driven.context), "5");
    assert!(node.clip.height >= node.bounds.height);
}

/// A form of rows, each a list of fields: their key, width and height. One
/// whose key starts with "combo" is a drop-down list.
type Rows = &'static [&'static [(&'static str, f32, f32)]];

/// The fields that `keys` lead to from the field `from`, one after the other.
fn walk(rows: Rows, from: (&str, &str), keys: &[Key]) -> Vec<String> {
    let mut driven = Driven::new(Size::new(700.0, 500.0), (), move |(), ui| {
        ui.keyed("form", |ui| {
            ui.focus_scope(fields_scope(), Style::default().gap(8.0), |ui| {
                for (index, row) in rows.iter().enumerate() {
                    ui.keyed(index.to_string(), |ui| {
                        ui.row(Style::default().gap(8.0), |ui| {
                            for &(name, width, height) in *row {
                                let style = Style::default()
                                    .width(Length::Px(width))
                                    .height(Length::Px(height));
                                ui.keyed(name, |ui| {
                                    if name.starts_with("combo") {
                                        let combo = ComboBox::new(name).style(style);
                                        let items = ["One", "Two"];
                                        ui.combo_box(combo, 0, &items, on(|(), _: usize| ()));
                                    } else {
                                        let field = TextInput::new(name).style(style);
                                        ui.text_input(field, "", on(|(), _: String| ()));
                                    }
                                });
                            }
                        });
                    });
                }
            });
        });
    });
    let id = driven.context.find(&["form", from.0, from.1]).unwrap();
    driven.context.action(id, Action::Focus);
    driven.frame();
    keys.iter()
        .map(|pressed| {
            key(&mut driven.context, *pressed);
            driven.frame();
            focused_field(&driven.context)
        })
        .collect()
}

#[test]
fn up_and_down_do_not_pass_over_a_field_of_another_width() {
    let (up, down) = (Key::ArrowUp, Key::ArrowDown);
    let rows: Rows = &[
        &[("narrow", 80.0, 36.0)],
        &[("wide", 600.0, 36.0)],
        &[("last", 80.0, 36.0)],
    ];
    assert_eq!(walk(rows, ("0", "narrow"), &[down, down]), ["wide", "last"]);
    assert_eq!(walk(rows, ("2", "last"), &[up, up]), ["wide", "narrow"]);
    let rows: Rows = &[
        &[("top", 80.0, 36.0)],
        &[("combo", 600.0, 36.0)],
        &[("bottom", 80.0, 36.0)],
    ];
    assert_eq!(walk(rows, ("2", "bottom"), &[up]), ["combo"]);
}

#[test]
fn of_several_fields_below_one_down_goes_to_the_one_nearest_its_middle() {
    let rows: Rows = &[
        &[("left", 110.0, 36.0), ("right", 100.0, 36.0)],
        // Its left field reaches under "right" too.
        &[("a", 120.0, 36.0), ("b", 100.0, 36.0)],
        &[("wide", 230.0, 36.0)],
    ];
    assert_eq!(walk(rows, ("0", "right"), &[Key::ArrowDown]), ["b"]);
    assert_eq!(walk(rows, ("0", "left"), &[Key::ArrowDown]), ["a"]);
}

#[test]
fn a_field_beside_another_is_not_below_it() {
    let rows: Rows = &[
        &[("low", 100.0, 36.0), ("high", 100.0, 48.0)],
        &[("next", 100.0, 36.0)],
    ];
    let (up, down) = (Key::ArrowUp, Key::ArrowDown);
    assert_eq!(walk(rows, ("0", "low"), &[down]), ["next"]);
    assert_eq!(walk(rows, ("0", "high"), &[up]), ["high"]);
    let rows: Rows = &[&[("low", 100.0, 36.0), ("high", 100.0, 48.0)]];
    assert_eq!(walk(rows, ("0", "low"), &[down]), ["low"]);
}
