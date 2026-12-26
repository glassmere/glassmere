mod support;

use glassmere_core::{
    Action, Button, Command, CommandPalette, Context, Date, DialogOptions, Event, FocusScope, Key,
    Length, Menu, MenuEntry, MenuItem, Modifiers, MonospaceMeasurer, PopoverOptions, Role,
    Shortcut, ShortcutKey, Style, TextEdit, TextInput, Ui,
};
#[cfg(feature = "std")]
use glassmere_core::{CodeEditorOptions, TextDocument, TextOp};
use glassmere_scene::{Color, Point, Primitive, Size};
use glassmere_widgets::UiWidgets;
use support::{Driven, act, key, labelled, on};

const ROOT: Size = Size::new(600.0, 500.0);

/// The message type of a `Driven` view over state `S`.
type Handler<S> = glassmere_core::app::Action<S>;

fn frame(context: &mut Context, view: impl FnOnce(&mut Ui<'_>)) {
    context.run(ROOT, &mut MonospaceMeasurer, view);
}

#[test]
fn a_command_is_built_with_setters_for_what_it_starts_with() {
    let save = Command::with_id("save", "Save", None)
        .shortcut(Shortcut::primary('s'))
        .enabled(false)
        .while_editing();
    assert_eq!(
        save,
        Command {
            shortcut: Some(Shortcut::primary('s')),
            enabled: false,
            while_editing: true,
            ..Command::with_id("save", "Save", None)
        }
    );
    assert!(Command::with_id("save", "Save", None).enabled(true).enabled);
}

/// Focuses a field and presses Enter in it.
fn submit(context: &mut Context, field: glassmere_core::NodeId) {
    assert!(context.action(field, Action::Focus));
    context.event(Event::KeyDown {
        key: Key::Enter,
        modifiers: Modifiers::default(),
        repeat: false,
    });
}

/// The node a screen reader would call `label`.
fn named(context: &Context, label: &str) -> glassmere_core::NodeId {
    context
        .snapshots()
        .into_iter()
        .find(|node| node.semantics.label == label)
        .expect("a node with that name")
        .id
}

fn labels(context: &Context) -> Vec<String> {
    context
        .snapshots()
        .into_iter()
        .map(|node| node.semantics.label)
        .filter(|label| !label.is_empty())
        .collect()
}

#[test]
fn a_shortcut_is_written_the_way_a_menu_shows_it() {
    assert_eq!(
        Shortcut {
            key: ShortcutKey::Character('s'),
            control: true,
            alt: false,
            shift: true,
            super_key: false,
        }
        .describe(),
        "Ctrl+Shift+S"
    );
    assert_eq!(
        Shortcut {
            key: ShortcutKey::Named(Key::Delete),
            control: false,
            alt: true,
            shift: false,
            super_key: false,
        }
        .describe(),
        "Alt+Delete"
    );
    let item = MenuItem::command(&Command::new("Save", Some(Shortcut::primary('s'))));
    assert_eq!((item.label.as_str(), item.enabled), ("Save", true));
    assert!(item.hint.ends_with('S') && !item.hint.is_empty());
    assert!(MenuItem::new("Plain").hint.is_empty());
}

#[test]
fn a_shortcut_displays_as_a_menu_writes_it_and_a_function_key_by_its_number() {
    let f5 = Shortcut {
        key: ShortcutKey::Named(Key::F(5)),
        control: false,
        alt: true,
        shift: false,
        super_key: false,
    };
    assert_eq!(f5.to_string(), "Alt+F5");
    assert_eq!(f5.describe(), "Alt+F5");
    assert_eq!(
        Shortcut::primary('s').to_string(),
        Shortcut::primary('s').describe()
    );
}

#[derive(Default)]
struct Scopes {
    fired: Vec<&'static str>,
}

/// The same keys in the window and in a panel, and a third that belongs to
/// the panel alone.
fn scopes_page(_: &Scopes, ui: &mut Ui<'_, Handler<Scopes>>) {
    let window = Command::with_id("window.save", "Save", Some(Shortcut::primary('s')));
    let panel = Command::with_id("panel.save", "Save here", Some(Shortcut::primary('s')));
    let only = Command::with_id("panel.only", "Panel only", Some(Shortcut::primary('k'))).scoped();
    ui.keyed("window", |ui| {
        ui.command_button(&window, act(|s: &mut Scopes| s.fired.push("window")));
    });
    ui.keyed("panel", |ui| {
        ui.focus_scope(FocusScope::default(), Style::default(), |ui| {
            ui.keyed("inside", |ui| ui.button("Inside"));
            ui.keyed("panel", |ui| {
                ui.command_button(&panel, act(|s: &mut Scopes| s.fired.push("panel")));
            });
            ui.keyed("only", |ui| {
                ui.command_button(&only, act(|s: &mut Scopes| s.fired.push("only")));
            });
        });
    });
}

#[test]
fn a_scoped_command_fires_only_where_it_belongs_and_the_inner_one_wins() {
    let mut driven = Driven::new(ROOT, Scopes::default(), scopes_page);

    // Focus outside the panel: the window's command takes it, and the panel's
    // own one is not reachable at all.
    assert!(
        driven
            .context
            .event(Event::Shortcut(Shortcut::primary('s')))
    );
    driven.frame();
    assert_eq!(driven.state().fired, ["window"]);
    assert!(
        !driven
            .context
            .event(Event::Shortcut(Shortcut::primary('k')))
    );
    driven.frame();
    assert_eq!(driven.state().fired, ["window"]);

    // Focus inside it: the panel's command wins the shared keys.
    let inside = driven.context.find(&["panel", "inside"]).unwrap();
    assert!(driven.context.action(inside, Action::Focus));
    assert!(
        driven
            .context
            .event(Event::Shortcut(Shortcut::primary('s')))
    );
    driven.frame();
    assert_eq!(driven.state().fired, ["window", "panel"]);
    assert!(
        driven
            .context
            .event(Event::Shortcut(Shortcut::primary('k')))
    );
    driven.frame();
    assert_eq!(driven.state().fired, ["window", "panel", "only"]);
}

#[derive(Default)]
struct Rebind {
    fired: usize,
}

fn rebind_page(_: &Rebind, ui: &mut Ui<'_, Handler<Rebind>>) {
    let save = Command::with_id("save", "Save", Some(Shortcut::primary('s')));
    ui.keyed("save", |ui| {
        ui.command_button(&save, act(|s: &mut Rebind| s.fired += 1));
    });
}

#[test]
fn the_user_can_rebind_and_unbind_a_command() {
    let mut driven = Driven::new(ROOT, Rebind::default(), rebind_page);
    assert_eq!(
        driven.context.binding("save"),
        None,
        "the default keys come from the command itself"
    );

    driven
        .context
        .set_binding("save", Some(Shortcut::primary('e')));
    driven.frame();
    assert_eq!(
        driven.context.binding("save"),
        Some(&Some(Shortcut::primary('e')))
    );
    assert!(
        !driven
            .context
            .event(Event::Shortcut(Shortcut::primary('s')))
    );
    assert!(
        driven
            .context
            .event(Event::Shortcut(Shortcut::primary('e')))
    );
    driven.frame();
    assert_eq!(driven.state().fired, 1);

    // Unbound: no keys reach it.
    driven.context.set_binding("save", None);
    driven.frame();
    assert_eq!(driven.context.binding("save"), Some(&None));
    assert!(
        !driven
            .context
            .event(Event::Shortcut(Shortcut::primary('e')))
    );
    driven.context.clear_bindings();
    driven.frame();
    assert!(
        driven
            .context
            .event(Event::Shortcut(Shortcut::primary('s')))
    );
    driven.frame();
    assert_eq!(driven.state().fired, 2);
}

#[test]
fn function_key_2_is_one_key_whichever_way_it_is_written() {
    assert_eq!(Key::F2, Key::F(2));
    // The constant is a pattern, also in an or-pattern with a guard.
    let named = |key: Key, repeat: bool| matches!(key, Key::F2 | Key::Space if !repeat);
    assert!(matches!(Key::F(2), Key::F2));
    assert!(named(Key::F(2), false) && named(Key::Space, false));
    assert!(!named(Key::F(2), true) && !named(Key::F(3), false));

    let f2 = Shortcut {
        key: ShortcutKey::Named(Key::F(2)),
        control: false,
        alt: false,
        shift: false,
        super_key: false,
    };
    assert_eq!(f2.to_string(), "F2");
    assert_eq!(f2.describe(), "F2");
    let mut driven = Driven::new(ROOT, Rebind::default(), rebind_page);
    driven.context.set_binding("save", Some(f2.clone()));
    driven.frame();
    assert!(driven.context.event(Event::Shortcut(f2)));
    driven.frame();
    assert_eq!(driven.state().fired, 1);
}

#[derive(Default)]
struct Palette {
    open: bool,
    query: String,
    picks: Vec<usize>,
}

/// The palette's commands are `save`, `open` and a disabled `close`; a pick
/// is the index of the command. Closing the palette and clearing the query
/// are the application's to do, so a pick here only records it.
fn palette_page(state: &Palette, ui: &mut Ui<'_, Handler<Palette>>) {
    let mut disabled = Command::with_id("close", "Close window", None);
    disabled.enabled = false;
    let commands = [
        Command::with_id("save", "Save file", Some(Shortcut::primary('s'))),
        Command::with_id("open", "Open file", Some(Shortcut::primary('o'))),
        disabled,
    ];
    ui.keyed("palette", |ui| {
        ui.command_palette(
            state.open,
            &state.query,
            &commands,
            CommandPalette::new(on(|s: &mut Palette, query: String| s.query = query))
                .on_open(on(|s: &mut Palette, open: bool| s.open = open))
                .on_pick(on(|s: &mut Palette, index: usize| s.picks.push(index))),
        );
    });
}

#[test]
fn the_palette_filters_commands_and_gives_back_the_one_that_was_chosen() {
    let mut driven = Driven::new(
        ROOT,
        Palette {
            open: true,
            ..Palette::default()
        },
        palette_page,
    );
    let shown = labels(&driven.context);
    // Every command, each with the keys that would run it.
    let save = driven
        .context
        .node(named(&driven.context, "Save file"))
        .unwrap();
    let keys = Some(Shortcut::primary('s').describe());
    assert_eq!(save.shortcut, keys);
    assert!(shown.iter().any(|label| label == "Close window"));
    // The typing field has the focus the moment it opens.
    let field = named(&driven.context, "Search commands");
    driven.frame();
    assert_eq!(driven.context.focused(), Some(field));

    // What is typed filters the list.
    driven.state_mut().query.push_str("ope");
    driven.frame();
    let shown = labels(&driven.context);
    assert!(shown.iter().any(|label| label.starts_with("Open file")));
    assert!(!shown.iter().any(|label| label.starts_with("Save file")));

    // Enter takes the first one that can run, and the choice is reported
    // once. The palette stays as it was until the application closes it.
    submit(&mut driven.context, field);
    driven.frame();
    assert_eq!(driven.state().picks, [1]);
    assert!(driven.state().open);
    assert_eq!(driven.state().query, "ope");
    driven.frame();
    assert_eq!(driven.state().picks, [1], "reported once");
    let palette_shown = |driven: &Driven<Palette>| {
        labels(&driven.context)
            .iter()
            .any(|label| label == "Commands")
    };
    assert!(palette_shown(&driven));
    driven.state_mut().open = false;
    driven.state_mut().query.clear();
    driven.frame();
    assert!(!palette_shown(&driven));

    // A command that cannot run cannot be chosen.
    driven.state_mut().open = true;
    driven.state_mut().query.push_str("close");
    driven.frame();
    let field = named(&driven.context, "Search commands");
    submit(&mut driven.context, field);
    driven.frame();
    assert_eq!(driven.state().picks, [1]);
}

/// A palette over `count` commands, "Command 0" and on, of which those in
/// `disabled` cannot run. It sends a pick as in `palette_page`.
fn many_commands(
    count: usize,
    disabled: &'static [usize],
) -> impl Fn(&Palette, &mut Ui<'_, Handler<Palette>>) {
    move |state, ui| {
        let commands: Vec<Command> = (0..count)
            .map(|index| {
                Command::with_id(format!("c{index}"), format!("Command {index}"), None)
                    .enabled(!disabled.contains(&index))
            })
            .collect();
        ui.keyed("palette", |ui| {
            ui.command_palette(
                state.open,
                &state.query,
                &commands,
                CommandPalette::new(on(|s: &mut Palette, query: String| s.query = query))
                    .on_open(on(|s: &mut Palette, open: bool| s.open = open))
                    .on_pick(on(|s: &mut Palette, index: usize| s.picks.push(index))),
            );
        });
    }
}

fn open_palette(count: usize, disabled: &'static [usize]) -> Driven<Palette> {
    let state = Palette {
        open: true,
        ..Palette::default()
    };
    let mut driven = Driven::new(ROOT, state, many_commands(count, disabled));
    driven.frame();
    driven.frame();
    driven
}

#[test]
fn the_query_field_is_as_wide_as_the_rows_in_a_wide_and_a_narrow_window() {
    for width in [600.0, 400.0] {
        let size = Size::new(width, 500.0);
        let state = Palette {
            open: true,
            ..Palette::default()
        };
        let mut driven = Driven::new(size, state, many_commands(3, &[]));
        driven.frame();
        let field = driven
            .context
            .node(named(&driven.context, "Search commands"));
        let field = field.unwrap().bounds;
        let row = driven.context.node(named(&driven.context, "Command 0"));
        let row = row.unwrap().bounds;
        assert!(row.width > 280.0, "{width}: {row:?}");
        assert_eq!((field.x, field.width), (row.x, row.width), "{width}");
        assert!(field.x >= 0.0 && field.x + field.width <= width, "{width}");
    }
}

#[test]
fn up_and_down_move_the_highlight_and_enter_picks_it_while_the_field_keeps_the_keyboard() {
    let mut driven = open_palette(5, &[2]);
    let field = named(&driven.context, "Search commands");
    assert_eq!(driven.context.focused(), Some(field));
    let press = |driven: &mut Driven<Palette>, pressed: Key| {
        key(&mut driven.context, pressed);
        driven.frame();
        assert_eq!(driven.context.focused(), Some(field), "{pressed:?}");
    };
    // The first command that can run has it to begin with.
    press(&mut driven, Key::Enter);
    assert_eq!(driven.state().picks, [0]);
    // Down goes by the one that cannot run, and round at the end.
    for (arrow, picked) in [
        (Key::ArrowDown, 1),
        (Key::ArrowDown, 3),
        (Key::ArrowDown, 4),
        (Key::ArrowDown, 0),
        (Key::ArrowUp, 4),
        (Key::ArrowUp, 3),
        (Key::ArrowUp, 1),
    ] {
        press(&mut driven, arrow);
        press(&mut driven, Key::Enter);
        assert_eq!(driven.state().picks.last(), Some(&picked), "{arrow:?}");
    }
    assert!(driven.state().open, "a pick is the application's to act on");
    // The screen reader is told which one has it.
    let active = |driven: &Driven<Palette>| {
        let field = named(&driven.context, "Search commands");
        let nodes = driven.context.snapshots();
        nodes
            .into_iter()
            .find(|node| node.id == field)
            .unwrap()
            .active_descendant
    };
    assert_eq!(active(&driven), Some(named(&driven.context, "Command 1")));
    press(&mut driven, Key::ArrowDown);
    assert_eq!(active(&driven), Some(named(&driven.context, "Command 3")));
}

#[test]
fn typing_puts_the_highlight_on_the_first_match_that_can_run() {
    let mut driven = open_palette(30, &[1]);
    for _ in 0..3 {
        key(&mut driven.context, Key::ArrowDown);
        driven.frame();
    }
    driven
        .context
        .event(Event::Text(glassmere_core::TextEdit::Insert("1".into())));
    driven.frame();
    assert_eq!(driven.state().query, "1");
    // "Command 1" cannot run; the matches are 1, 10 to 19 and 21.
    key(&mut driven.context, Key::Enter);
    driven.frame();
    assert_eq!(driven.state().picks, [10]);
    // Two keys before the next frame move it twice, from the first match.
    key(&mut driven.context, Key::ArrowDown);
    key(&mut driven.context, Key::ArrowDown);
    driven.frame();
    key(&mut driven.context, Key::Enter);
    driven.frame();
    assert_eq!(driven.state().picks, [10, 12]);
    // A query that still holds the highlighted command starts again at the top.
    driven.state_mut().query = "2".into();
    driven.frame();
    key(&mut driven.context, Key::Enter);
    driven.frame();
    assert_eq!(driven.state().picks, [10, 12, 2]);
}

#[test]
fn enter_in_the_same_batch_as_typed_text_picks_from_the_new_matches() {
    let mut driven = open_palette(30, &[]);
    driven
        .context
        .event(Event::Text(glassmere_core::TextEdit::Insert("7".into())));
    key(&mut driven.context, Key::Enter);
    driven.frame();
    driven.frame();
    assert_eq!(driven.state().query, "7");
    // Not 0, the first match of the query before.
    assert_eq!(driven.state().picks, [7]);
    // It is sent once.
    driven.frame();
    assert_eq!(driven.state().picks, [7]);
}

#[test]
fn typing_scrolls_a_list_the_wheel_moved_back_to_the_highlight() {
    let mut driven = open_palette(200, &[]);
    let list = driven
        .context
        .find(&["$dialog:palette", "$panel", "matches"])
        .unwrap();
    let bounds = driven.context.node(list).unwrap().bounds;
    let shown = |driven: &Driven<Palette>| {
        labels(&driven.context)
            .iter()
            .any(|label| label == "Command 0")
    };
    let middle = Point {
        x: bounds.x + bounds.width / 2.0,
        y: bounds.y + bounds.height / 2.0,
    };
    driven.context.event(Event::pointer_moved(middle));
    assert!(driven.context.event(Event::scroll(0.0, 2000.0)));
    driven.frame();
    driven.frame();
    assert!(!shown(&driven), "the wheel scrolled the first row away");
    // "Command 0" is still the first match, and Enter would pick it.
    driven
        .context
        .event(Event::Text(glassmere_core::TextEdit::Insert("0".into())));
    driven.frame();
    driven.frame();
    assert!(shown(&driven), "the highlighted row is in view again");
}

#[test]
fn home_and_end_edit_the_query_and_do_not_move_the_highlight() {
    let mut driven = open_palette(5, &[]);
    driven
        .context
        .event(Event::Text(glassmere_core::TextEdit::Insert("m".into())));
    driven.frame();
    key(&mut driven.context, Key::ArrowDown);
    driven.frame();
    let field = named(&driven.context, "Search commands");
    for (pressed, caret) in [(Key::Home, 0), (Key::End, 1)] {
        key(&mut driven.context, pressed);
        driven.frame();
        let selection = driven.context.node(field).unwrap().text_selection;
        assert_eq!(selection.unwrap().cursor, caret, "{pressed:?}");
    }
    key(&mut driven.context, Key::Enter);
    driven.frame();
    assert_eq!(driven.state().picks, [1]);
}

#[test]
fn a_click_on_a_row_picks_it_and_escape_closes_the_palette() {
    let mut driven = open_palette(5, &[]);
    key(&mut driven.context, Key::ArrowDown);
    driven.frame();
    let row = driven.context.node(named(&driven.context, "Command 3"));
    let at = row.unwrap().bounds;
    support::click(
        &mut driven.context,
        glassmere_scene::Point {
            x: at.x + at.width / 2.0,
            y: at.y + at.height / 2.0,
        },
    );
    driven.frame();
    assert_eq!(driven.state().picks, [3]);
    key(&mut driven.context, Key::Escape);
    driven.frame();
    assert!(!driven.state().open);
}

#[test]
fn a_palette_of_thousands_declares_the_rows_in_view_and_scrolls_to_the_highlight() {
    let mut driven = open_palette(5000, &[]);
    let nodes = driven.context.snapshots().len();
    assert!(nodes < 150, "{nodes} nodes for 5000 commands");
    let list = driven
        .context
        .find(&["$dialog:palette", "$panel", "matches"])
        .unwrap();
    let list_bounds = driven.context.node(list).unwrap().bounds;
    // Round the top to the last command: the highlight is brought into view.
    for (arrow, last) in [(Key::ArrowUp, 4999), (Key::ArrowDown, 0)] {
        key(&mut driven.context, arrow);
        driven.frame();
        driven.frame();
        let row = named(&driven.context, &format!("Command {last}"));
        let at = driven.context.node(row).unwrap().bounds;
        assert!(
            at.y >= list_bounds.y && at.y + at.height <= list_bounds.y + list_bounds.height + 0.5,
            "Command {last} at {at:?} is outside the list {list_bounds:?}"
        );
        key(&mut driven.context, Key::Enter);
        driven.frame();
        assert_eq!(driven.state().picks.last(), Some(&last));
        assert!(driven.context.snapshots().len() < 150);
    }
    // Down all the way scrolls the list, one row at a time.
    for step in 1..=20 {
        key(&mut driven.context, Key::ArrowDown);
        driven.frame();
        driven.frame();
        let row = named(&driven.context, &format!("Command {step}"));
        let at = driven.context.node(row).unwrap().bounds;
        assert!(
            at.y >= list_bounds.y && at.y + at.height <= list_bounds.y + list_bounds.height + 0.5,
            "Command {step} at {at:?} is outside the list {list_bounds:?}"
        );
    }
}

#[test]
fn a_palette_that_opens_again_starts_at_its_first_command_and_one_with_no_match_picks_nothing() {
    // Declared only while it is open, so that nothing tells it it was closed.
    let view = many_commands(5, &[]);
    let state = Palette::default();
    let mut driven = Driven::new(ROOT, state, move |state, ui| {
        if state.open {
            view(state, ui);
        }
    });
    for _ in 0..2 {
        driven.state_mut().open = true;
        driven.frame();
        driven.frame();
        key(&mut driven.context, Key::ArrowDown);
        driven.frame();
        driven.state_mut().open = false;
        driven.frame();
    }
    driven.state_mut().open = true;
    driven.frame();
    driven.frame();
    key(&mut driven.context, Key::Enter);
    driven.frame();
    assert_eq!(driven.state().picks, [0]);
    driven.state_mut().query = "no such command".into();
    driven.frame();
    for pressed in [Key::ArrowDown, Key::ArrowUp, Key::Enter] {
        key(&mut driven.context, pressed);
        driven.frame();
    }
    assert_eq!(driven.state().picks, [0]);
}

#[test]
fn a_short_window_shows_the_rows_that_fit_so_the_highlight_stays_in_it() {
    let size = Size::new(600.0, 400.0);
    let state = Palette {
        open: true,
        ..Palette::default()
    };
    let mut driven = Driven::new(size, state, many_commands(40, &[]));
    driven.frame();
    driven.frame();
    for step in 1..=25 {
        key(&mut driven.context, Key::ArrowDown);
        driven.frame();
        driven.frame();
        let row = named(&driven.context, &format!("Command {step}"));
        let at = driven.context.node(row).unwrap().bounds;
        assert!(
            at.y >= 0.0 && at.y + at.height <= size.height,
            "{step}: {at:?}"
        );
    }
}

#[test]
fn a_menu_item_writes_its_shortcut_along_the_far_edge() {
    let mut context = Context::new();
    let items = [
        MenuItem::command(&Command::new("Save", Some(Shortcut::primary('s')))),
        MenuItem::new("Plain"),
    ];
    let declare = |context: &mut Context| {
        frame(context, |ui| {
            ui.keyed("area", |ui| {
                ui.context_menu(
                    &items,
                    Style::default()
                        .width(Length::Px(300.0))
                        .height(Length::Px(120.0)),
                    |_: usize| (),
                    |ui| {
                        ui.keyed("text", |ui| ui.label("Right-click me"));
                    },
                );
            });
        });
    };
    declare(&mut context);
    context.event(Event::ContextMenu(glassmere_scene::Point {
        x: 40.0,
        y: 40.0,
    }));
    declare(&mut context);
    let item = context.find(&["area", "$popup", "0"]).unwrap();
    let bounds = context.node(item).unwrap().bounds;
    // The hint is its own text, drawn inside the item and along its end edge.
    let hint = context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            glassmere_scene::Primitive::StyledText { rect, text, .. } if text.ends_with('S') => {
                Some(*rect)
            }
            _ => None,
        })
        .expect("the shortcut is painted");
    assert!(hint.x > bounds.x + bounds.width / 2.0, "{hint:?}");
    assert!(hint.x + hint.width <= bounds.x + bounds.width + 0.5);
    assert!(hint.y >= bounds.y && hint.y + hint.height <= bounds.y + bounds.height + 0.5);
    // The screen reader hears it beside the item's name.
    let save = context.node(named(&context, "Save")).unwrap();
    let keys = Some(Shortcut::primary('s').describe());
    assert_eq!((&save.shortcut, &save.description), (&keys, &keys));
}

#[derive(Default)]
struct Dialogs {
    open: bool,
    fired: Vec<&'static str>,
}

fn dialog_window(state: &Dialogs, ui: &mut Ui<'_, Handler<Dialogs>>) {
    let window = Command::with_id("window", "Save", Some(Shortcut::primary('s')));
    let inner = Command::with_id("dialog", "Save here", Some(Shortcut::primary('s')));
    ui.keyed("window", |ui| {
        ui.command_button(&window, act(|s: &mut Dialogs| s.fired.push("window")));
    });
    ui.dialog(
        "editor",
        state.open,
        DialogOptions::new("Editor"),
        on(|s: &mut Dialogs, open: bool| s.open = open),
        |ui| {
            ui.keyed("inner", |ui| {
                ui.command_button(&inner, act(|s: &mut Dialogs| s.fired.push("dialog")));
            });
        },
    );
}

#[test]
fn a_dialog_and_the_window_may_bind_the_same_keys() {
    let mut driven = Driven::new(
        ROOT,
        Dialogs {
            open: true,
            ..Dialogs::default()
        },
        dialog_window,
    );
    // Two commands share the keys without a duplicate, because a dialog is a
    // scope of its own, and the modal dialog holds the focus.
    driven.frame();
    driven.frame();
    assert!(
        driven
            .context
            .event(Event::Shortcut(Shortcut::primary('s')))
    );
    driven.frame();
    assert_eq!(driven.state().fired, ["dialog"]);
}

/// What a command declared at each place reports: the window, a dialog that
/// is modal or not, a popover and a menu opened from it, a dialog stacked
/// over it (modal unless `plain`), and non-modal dialogs declared before and
/// after it.
#[derive(Default)]
struct Behind {
    dialog: bool,
    modal: bool,
    popover: bool,
    second: bool,
    plain: bool,
    before: bool,
    after: bool,
    /// Whether the command a menu in the dialog picks is declared in the dialog.
    menu_inside: bool,
    fired: Vec<&'static str>,
}

fn behind_command(id: &'static str, key: char) -> Command {
    Command::with_id(id, id, Some(Shortcut::primary(key)))
}

fn behind_page(state: &Behind, ui: &mut Ui<'_, Handler<Behind>>) {
    let report = |id: &'static str| act(move |s: &mut Behind| s.fired.push(id));
    ui.keyed("window", |ui| {
        ui.command_button(&behind_command("window", 'n'), report("window"));
    });
    ui.dialog(
        "before",
        state.before,
        DialogOptions::new("Before").modal(false),
        on(|s: &mut Behind, open: bool| s.before = open),
        |ui| {
            ui.keyed("before", |ui| {
                ui.command_button(&behind_command("before", 'b'), report("before"));
            });
        },
    );
    ui.dialog(
        "first",
        state.dialog,
        DialogOptions::new("First").modal(state.modal),
        on(|s: &mut Behind, open: bool| s.dialog = open),
        |ui| {
            ui.keyed("first", |ui| {
                ui.command_button(&behind_command("first", 'd'), report("first"));
            });
            ui.keyed("more", |ui| {
                ui.button("More");
                ui.popover(
                    state.popover,
                    PopoverOptions::default(),
                    on(|s: &mut Behind, open: bool| s.popover = open),
                    |ui| {
                        ui.keyed("popover", |ui| {
                            ui.command_button(&behind_command("popover", 'p'), report("popover"));
                        });
                    },
                );
            });
            ui.keyed("menu", |ui| {
                let menu = Menu::new([MenuEntry::Command(behind_command("picked", 'k'))]);
                ui.command_menu("Menu", &menu);
            });
            if state.menu_inside {
                ui.keyed("picked", |ui| {
                    ui.command_button(&behind_command("picked", 'k'), report("picked"));
                });
            }
            ui.dialog(
                "second",
                state.second,
                DialogOptions::new("Second").modal(!state.plain),
                on(|s: &mut Behind, open: bool| s.second = open),
                |ui| {
                    ui.keyed("second", |ui| {
                        ui.command_button(&behind_command("second", 'e'), report("second"));
                    });
                },
            );
        },
    );
    ui.dialog(
        "after",
        state.after,
        DialogOptions::new("After").modal(false),
        on(|s: &mut Behind, open: bool| s.after = open),
        |ui| {
            ui.keyed("after", |ui| {
                ui.command_button(&behind_command("after", 'a'), report("after"));
            });
        },
    );
    if !state.menu_inside {
        ui.keyed("picked", |ui| {
            ui.command_button(&behind_command("picked", 'k'), report("picked"));
        });
    }
}

/// Offers `Ctrl+key` and the command `id`, and says which of them were taken.
fn offered(driven: &mut Driven<Behind>, id: &str, key: char) -> (bool, bool) {
    let by_shortcut = driven
        .context
        .event(Event::Shortcut(Shortcut::primary(key)));
    driven.frame();
    let by_id = driven.context.event(Event::Command(id.to_owned()));
    driven.frame();
    (by_shortcut, by_id)
}

fn behind(state: Behind) -> Driven<Behind> {
    let mut driven = Driven::new(ROOT, state, behind_page);
    driven.frame();
    driven
}

#[test]
fn a_modal_dialog_keeps_the_commands_outside_it_from_firing_until_it_closes() {
    let mut driven = behind(Behind {
        dialog: true,
        modal: true,
        ..Behind::default()
    });
    assert_eq!(offered(&mut driven, "window", 'n'), (false, false));
    assert!(
        driven.state().fired.is_empty(),
        "{:?}",
        driven.state().fired
    );
    // What the dialog declares works, by its keys and by its id.
    assert_eq!(offered(&mut driven, "first", 'd'), (true, true));
    assert_eq!(driven.state().fired, ["first", "first"]);

    driven.state_mut().dialog = false;
    driven.frame();
    assert_eq!(offered(&mut driven, "window", 'n'), (true, true));
    assert_eq!(driven.state().fired, ["first", "first", "window", "window"]);
}

#[test]
fn a_dialog_that_is_not_modal_leaves_the_window_commands_alone() {
    let mut driven = behind(Behind {
        dialog: true,
        modal: false,
        ..Behind::default()
    });
    assert_eq!(offered(&mut driven, "window", 'n'), (true, true));
    assert_eq!(driven.state().fired, ["window", "window"]);
}

#[test]
fn only_the_top_modal_dialog_takes_commands() {
    let mut driven = behind(Behind {
        dialog: true,
        modal: true,
        second: true,
        ..Behind::default()
    });
    assert_eq!(offered(&mut driven, "window", 'n'), (false, false));
    assert_eq!(offered(&mut driven, "first", 'd'), (false, false));
    assert!(
        driven.state().fired.is_empty(),
        "{:?}",
        driven.state().fired
    );
    assert_eq!(offered(&mut driven, "second", 'e'), (true, true));
    assert_eq!(driven.state().fired, ["second", "second"]);

    // With the top one closed, the one under it is the modal again.
    driven.state_mut().second = false;
    driven.frame();
    assert_eq!(offered(&mut driven, "window", 'n'), (false, false));
    assert_eq!(offered(&mut driven, "first", 'd'), (true, true));
    assert_eq!(driven.state().fired, ["second", "second", "first", "first"]);
}

#[derive(Default)]
struct Plain {
    open: bool,
    disabled: bool,
    fired: Vec<&'static str>,
}

/// Window commands on Ctrl+N and Escape, and a modal, dismissible dialog that
/// is declared under `ui.enabled(false, ..)` when `disabled`.
/// Escape with no modifier held, as the winit host sends it.
fn bare_escape() -> Shortcut {
    Shortcut {
        key: ShortcutKey::Named(Key::Escape),
        control: false,
        alt: false,
        shift: false,
        super_key: false,
    }
}

fn plain_page(state: &Plain, ui: &mut Ui<'_, Handler<Plain>>) {
    let report = |id: &'static str| act(move |s: &mut Plain| s.fired.push(id));
    ui.keyed("new", |ui| {
        ui.command_button(&behind_command("new", 'n'), report("new"));
    });
    ui.keyed("escape", |ui| {
        ui.command_button(
            &Command::with_id("esc", "Esc", Some(bare_escape())),
            report("esc"),
        );
    });
    ui.enabled(!state.disabled, |ui| {
        ui.dialog(
            "dialog",
            state.open,
            DialogOptions::new("Dialog"),
            on(|s: &mut Plain, open: bool| s.open = open),
            |ui| ui.label("Body"),
        );
    });
}

fn plain(disabled: bool) -> Driven<Plain> {
    let state = Plain {
        open: true,
        disabled,
        ..Plain::default()
    };
    let mut driven = Driven::new(ROOT, state, plain_page);
    driven.frame();
    driven.frame();
    driven
}

#[test]
fn a_modal_dialog_under_a_disabled_ancestor_still_holds_the_window_commands_back() {
    let mut driven = plain(true);
    // The pointer is blocked by the dialog, so the commands are too.
    assert!(
        !driven
            .context
            .event(Event::Shortcut(Shortcut::primary('n')))
    );
    assert!(!driven.context.event(Event::Command("new".to_owned())));
    driven.frame();
    assert!(
        driven.state().fired.is_empty(),
        "{:?}",
        driven.state().fired
    );
}

#[test]
fn escape_closes_a_dismissible_modal_dialog_and_does_not_fire_a_window_command() {
    let mut driven = plain(false);
    // The chord is not taken by the window command beneath the dialog ...
    driven.context.event(Event::Shortcut(bare_escape()));
    driven.frame();
    assert!(
        driven.state().fired.is_empty(),
        "{:?}",
        driven.state().fired
    );
    // ... so the key press that follows reaches the dialog.
    key(&mut driven.context, Key::Escape);
    driven.frame();
    assert!(!driven.state().open);
    assert!(driven.state().fired.is_empty());
}

#[test]
fn a_popover_opened_from_a_modal_dialog_takes_its_commands() {
    let mut driven = behind(Behind {
        dialog: true,
        modal: true,
        popover: true,
        ..Behind::default()
    });
    assert_eq!(offered(&mut driven, "popover", 'p'), (true, true));
    assert_eq!(offered(&mut driven, "window", 'n'), (false, false));
    assert_eq!(driven.state().fired, ["popover", "popover"]);
}

#[test]
fn a_menu_in_a_modal_dialog_picks_the_command_declared_in_the_dialog() {
    let mut driven = behind(Behind {
        dialog: true,
        modal: true,
        menu_inside: true,
        ..Behind::default()
    });
    let menu = driven
        .context
        .find(&["$dialog:first", "$panel", "menu"])
        .unwrap();
    assert!(driven.context.action(menu, Action::Expand));
    driven.frame();
    // The keys of a menu are the menu's, whatever is under the dialog.
    key(&mut driven.context, Key::Enter);
    driven.frame();
    driven.frame();
    assert_eq!(driven.state().fired, ["picked"]);
}

#[test]
fn a_menu_in_a_modal_dialog_cannot_pick_a_command_declared_outside_it() {
    let mut driven = behind(Behind {
        dialog: true,
        modal: true,
        ..Behind::default()
    });
    let menu = driven
        .context
        .find(&["$dialog:first", "$panel", "menu"])
        .unwrap();
    assert!(driven.context.action(menu, Action::Expand));
    driven.frame();
    key(&mut driven.context, Key::Enter);
    driven.frame();
    driven.frame();
    assert!(
        driven.state().fired.is_empty(),
        "{:?}",
        driven.state().fired
    );
}

#[test]
fn a_dialog_stacked_above_the_modal_takes_commands_and_one_below_it_does_not() {
    let mut driven = behind(Behind {
        dialog: true,
        modal: true,
        second: true,
        plain: true,
        before: true,
        after: true,
        ..Behind::default()
    });
    // The pointer reaches a layer above the modal, so its commands run: a
    // dialog declared inside the modal, and one declared after it.
    assert_eq!(offered(&mut driven, "second", 'e'), (true, true));
    assert_eq!(offered(&mut driven, "after", 'a'), (true, true));
    assert_eq!(offered(&mut driven, "first", 'd'), (true, true));
    // What lies beneath it does not, a dialog declared before it included.
    assert_eq!(offered(&mut driven, "before", 'b'), (false, false));
    assert_eq!(offered(&mut driven, "window", 'n'), (false, false));
    assert_eq!(
        driven.state().fired,
        ["second", "second", "after", "after", "first", "first"]
    );
}

#[test]
fn a_dialog_stacked_over_a_dialog_that_is_not_modal_blocks_nothing() {
    let mut driven = behind(Behind {
        dialog: true,
        modal: false,
        second: true,
        plain: true,
        ..Behind::default()
    });
    assert_eq!(offered(&mut driven, "window", 'n'), (true, true));
    assert_eq!(offered(&mut driven, "second", 'e'), (true, true));
}

/// The window and a dialog with a text field, each with commands of a kind the
/// rule must not confuse: one that works while editing, a scoped one, one that
/// is disabled, and one id that both declare.
#[derive(Default)]
struct Edge {
    dialog: bool,
    text: String,
    fired: Vec<&'static str>,
}

fn edge_page(state: &Edge, ui: &mut Ui<'_, Handler<Edge>>) {
    let report = |id: &'static str| act(move |s: &mut Edge| s.fired.push(id));
    let command =
        |id: &'static str, key: char| Command::with_id(id, id, Some(Shortcut::primary(key)));
    ui.keyed("undo", |ui| {
        ui.command_button(&command("w.undo", 'z').while_editing(), report("w.undo"));
    });
    ui.keyed("scoped", |ui| {
        ui.command_button(&command("w.scoped", 'q').scoped(), report("w.scoped"));
    });
    ui.keyed("same", |ui| {
        ui.command_button(&command("same", 'm'), report("window-same"));
    });
    ui.keyed("open", |ui| {
        ui.command_button(&Command::with_id("w.open", "Open", None), report("w.open"));
    });
    ui.keyed("menu", |ui| {
        let menu = Menu::new([MenuEntry::Command(Command::with_id("w.open", "Open", None))]);
        ui.command_menu("Menu", &menu);
    });
    ui.dialog(
        "edit",
        state.dialog,
        DialogOptions::new("Edit"),
        on(|s: &mut Edge, open: bool| s.dialog = open),
        |ui| {
            ui.keyed("field", |ui| {
                ui.text_input("Name", &state.text, |text| {
                    act(move |s: &mut Edge| s.text.clone_from(&text))
                });
            });
            ui.keyed("yank", |ui| {
                ui.command_button(&command("d.yank", 'y').while_editing(), report("d.yank"));
            });
            ui.keyed("scoped", |ui| {
                ui.command_button(
                    &command("d.scoped", 'q').scoped().while_editing(),
                    report("d.scoped"),
                );
            });
            ui.keyed("off", |ui| {
                ui.command_button(&command("d.off", 'x').enabled(false), report("d.off"));
            });
            ui.keyed("same", |ui| {
                ui.command_button(&command("same", 'm'), report("dialog-same"));
            });
        },
    );
}

fn edge(dialog: bool) -> Driven<Edge> {
    let mut driven = Driven::new(ROOT, Edge::default(), edge_page);
    driven.frame();
    driven.state_mut().dialog = dialog;
    driven.frame();
    driven.frame();
    driven
}

#[test]
fn a_field_in_a_modal_dialog_keeps_its_keys_from_a_window_command_that_works_while_editing() {
    let mut driven = edge(true);
    assert!(driven.context.accepts_text());
    driven
        .context
        .event(Event::Shortcut(Shortcut::primary('z')));
    driven.frame();
    assert!(
        driven.state().fired.is_empty(),
        "{:?}",
        driven.state().fired
    );
    // The dialog's own command that works while editing still does.
    assert!(
        driven
            .context
            .event(Event::Shortcut(Shortcut::primary('y')))
    );
    driven.frame();
    assert_eq!(driven.state().fired, ["d.yank"]);
}

#[test]
fn a_menu_opened_behind_a_modal_dialog_picks_nothing() {
    let mut driven = edge(false);
    let menu = driven.context.find(&["menu"]).unwrap();
    assert!(driven.context.action(menu, Action::Expand));
    driven.frame();
    driven.state_mut().dialog = true;
    driven.frame();
    driven.frame();
    key(&mut driven.context, Key::ArrowDown);
    key(&mut driven.context, Key::Enter);
    driven.frame();
    driven.frame();
    assert!(
        driven.state().fired.is_empty(),
        "{:?}",
        driven.state().fired
    );
}

#[test]
fn scoped_disabled_and_repeated_commands_follow_the_same_rule() {
    let mut driven = edge(true);
    // Both bind Ctrl+Q; the focus is in the dialog, and only its command is a candidate.
    assert!(
        driven
            .context
            .event(Event::Shortcut(Shortcut::primary('q')))
    );
    driven.frame();
    // A disabled command of the dialog stays disabled.
    assert!(
        !driven
            .context
            .event(Event::Shortcut(Shortcut::primary('x')))
    );
    assert!(!driven.context.event(Event::Command("d.off".to_owned())));
    // One id declared in both places reaches the dialog's, and the window's again after.
    assert!(driven.context.event(Event::Command("same".to_owned())));
    driven.frame();
    assert_eq!(driven.state().fired, ["d.scoped", "dialog-same"]);

    driven.state_mut().dialog = false;
    driven.frame();
    assert!(driven.context.event(Event::Command("same".to_owned())));
    driven.frame();
    assert_eq!(driven.state().fired.last(), Some(&"window-same"));
}

fn toggled_palette_page(state: &Palette, ui: &mut Ui<'_, Handler<Palette>>) {
    // It works while editing, as a toggle must with the palette's field focused.
    let toggle =
        Command::with_id("palette", "Palette", Some(Shortcut::primary('k'))).while_editing();
    ui.keyed("toggle", |ui| {
        ui.command_button(&toggle, act(|s: &mut Palette| s.open = !s.open));
    });
    palette_page(state, ui);
}

#[test]
fn an_open_palette_keeps_the_window_shortcuts_out_and_escape_closes_it() {
    let mut driven = Driven::new(ROOT, Palette::default(), toggled_palette_page);
    driven.frame();
    assert!(
        driven
            .context
            .event(Event::Shortcut(Shortcut::primary('k')))
    );
    driven.frame();
    driven.frame();
    assert!(driven.state().open);
    // The shortcut that opened it does not close it: it is the window's.
    assert!(
        !driven
            .context
            .event(Event::Shortcut(Shortcut::primary('k')))
    );
    driven.frame();
    assert!(driven.state().open);
    key(&mut driven.context, Key::Escape);
    driven.frame();
    assert!(!driven.state().open);
}

#[test]
fn a_palette_rows_shortcut_is_in_the_text_colour_on_its_fill_at_rest_and_under_the_pointer() {
    use glassmere_scene::{Color, Primitive};
    let state = Palette {
        open: true,
        ..Palette::default()
    };
    let mut driven = Driven::new(ROOT, state, palette_page);
    driven.frame();
    // The ink of a shortcut and the nearest fill drawn under it.
    let ink_on_fill = |driven: &Driven<Palette>, hint: &str| -> (Color, Color) {
        let primitives = &driven.context.scene().primitives;
        let (at, ink, rect) = primitives
            .iter()
            .enumerate()
            .find_map(|(at, primitive)| match primitive {
                Primitive::StyledText {
                    text, color, rect, ..
                } if text == hint => Some((at, *color, *rect)),
                _ => None,
            })
            .expect("the shortcut is drawn");
        let fill = primitives[..at]
            .iter()
            .rev()
            .find_map(|primitive| match primitive {
                Primitive::Quad {
                    rect: behind,
                    color,
                    ..
                } if behind.x <= rect.x
                    && behind.y <= rect.y
                    && behind.x + behind.width >= rect.x + rect.width
                    && behind.y + behind.height >= rect.y + rect.height =>
                {
                    Some(*color)
                }
                _ => None,
            })
            .expect("a fill behind the shortcut");
        (ink, fill)
    };
    let (text, muted) = (
        driven.context.theme().text,
        driven.context.theme().text_muted,
    );
    let (save, open) = (
        Shortcut::primary('s').describe(),
        Shortcut::primary('o').describe(),
    );
    // Every row is filled, so the muted ink, too faint on a fill, is not used.
    let (ink, rest) = ink_on_fill(&driven, &open);
    assert_eq!((ink, rest.3 > 0), (text, true));
    assert_ne!(ink, muted);
    assert_eq!(ink_on_fill(&driven, &save).0, text);

    // The second row, which is not the highlighted one, under the pointer.
    let bounds = driven
        .context
        .node(named(&driven.context, "Open file"))
        .unwrap()
        .bounds;
    driven
        .context
        .event(Event::pointer_moved(glassmere_scene::Point {
            x: bounds.x + bounds.width / 2.0,
            y: bounds.y + bounds.height / 2.0,
        }));
    driven.frame();
    let (ink, hovered) = ink_on_fill(&driven, &open);
    assert_eq!(ink, text);
    assert_ne!(hovered, rest, "the pointer changes the fill");
}

#[test]
fn a_closed_palette_beside_an_open_one_leaves_its_highlight_alone() {
    fn view(state: &Palette, ui: &mut Ui<'_, Handler<Palette>>) {
        let commands = [
            Command::with_id("save", "Save file", None),
            Command::with_id("open", "Open file", None),
        ];
        for open in [state.open, false] {
            ui.command_palette(
                open,
                &state.query,
                &commands,
                CommandPalette::new(on(|s: &mut Palette, query: String| s.query = query))
                    .on_pick(on(|s: &mut Palette, index: usize| s.picks.push(index))),
            );
        }
    }
    let open = Palette {
        open: true,
        ..Palette::default()
    };
    let mut driven = Driven::new(ROOT, open, view);
    driven.frame();
    key(&mut driven.context, Key::ArrowDown);
    driven.frame();
    let field = named(&driven.context, "Search commands");
    submit(&mut driven.context, field);
    driven.frame();
    assert_eq!(driven.state().picks, [1]);
}

#[derive(Default)]
struct Keys {
    /// The commands that ran, by id.
    ran: Vec<&'static str>,
    /// What was picked from the menus and the list.
    picked: Vec<usize>,
    fruit: String,
    #[cfg(feature = "std")]
    notes: TextDocument,
}

fn bare(key: Key) -> Shortcut {
    Shortcut {
        key: ShortcutKey::Named(key),
        control: false,
        alt: false,
        shift: false,
        super_key: false,
    }
}

/// A command on each of `bindings`, also while a field takes text.
fn bound(ui: &mut Ui<'_, Handler<Keys>>, bindings: &[(&'static str, Shortcut)]) {
    for (id, shortcut) in bindings {
        let id = *id;
        let command = Command::with_id(id, id, Some(shortcut.clone())).while_editing();
        ui.keyed(id, |ui| {
            ui.command_button(&command, act(move |s: &mut Keys| s.ran.push(id)));
        });
    }
}

fn keys_page(state: &Keys, ui: &mut Ui<'_, Handler<Keys>>) {
    bound(
        ui,
        &[
            ("enter", bare(Key::Enter)),
            ("escape", bare(Key::Escape)),
            ("down", bare(Key::ArrowDown)),
            ("left", bare(Key::ArrowLeft)),
            ("f2", bare(Key::F2)),
            ("k", Shortcut::primary('k')),
        ],
    );
    popups(state, ui);
}

/// One of everything that opens a popup.
fn popups(state: &Keys, ui: &mut Ui<'_, Handler<Keys>>) {
    let pick = || on(|s: &mut Keys, index: usize| s.picked.push(index));
    let items = [MenuItem::new("One"), MenuItem::new("Two")];
    ui.keyed("menu", |ui| {
        ui.menu("Menu", &items, pick());
    });
    ui.keyed("combo", |ui| {
        ui.combo_box("Combo", 0, &["One", "Two"], pick());
    });
    ui.keyed("fruit", |ui| {
        ui.autocomplete(
            "Fruit",
            &state.fruit,
            &["apple", "apricot"],
            on(|s: &mut Keys, text: String| s.fruit = text),
        );
    });
    ui.keyed("date", |ui| {
        ui.date_picker("Date", None, on(|_: &mut Keys, _: Date| {}));
    });
    ui.context_menu(&items, Style::default(), pick(), |ui| {
        ui.label("Right-click me");
    });
}

/// A press as a host delivers it: a shortcut first, and the key only when
/// nothing took that. True when a command or widget took the shortcut.
fn press(driven: &mut Driven<Keys>, key_pressed: Key) -> bool {
    let taken = driven.context.event(Event::Shortcut(bare(key_pressed)));
    if !taken {
        key(&mut driven.context, key_pressed);
    }
    driven.frame();
    taken
}

fn keys_driven() -> Driven<Keys> {
    Driven::new(Size::new(600.0, 600.0), Keys::default(), keys_page)
}

fn focus(driven: &mut Driven<Keys>, path: &str) {
    let id = driven.context.find(&[path]).unwrap();
    driven.context.action(id, Action::Focus);
    driven.frame();
}

#[test]
fn an_open_menu_or_list_gets_a_plain_key_before_a_command() {
    for field in ["menu", "combo"] {
        let mut driven = keys_driven();
        focus(&mut driven, field);
        key(&mut driven.context, Key::Enter);
        driven.frame();
        assert!(!press(&mut driven, Key::ArrowDown), "{field}");
        assert!(!press(&mut driven, Key::Enter), "{field}");
        assert_eq!(driven.state().picked.len(), 1, "{field}");
        assert!(driven.state().ran.is_empty(), "{field}");
        // Closed again, the keys are the commands'.
        assert!(press(&mut driven, Key::ArrowDown), "{field}");
        assert!(press(&mut driven, Key::Escape), "{field}");
        assert_eq!(driven.state().ran, ["down", "escape"], "{field}");
    }
}

#[test]
fn a_key_opens_a_list_and_the_next_one_is_its_own_before_it_is_declared() {
    let mut driven = keys_driven();
    focus(&mut driven, "menu");
    key(&mut driven.context, Key::Enter);
    assert!(!driven.context.event(Event::Shortcut(bare(Key::Escape))));
    key(&mut driven.context, Key::Escape);
    // And the one after the list closed is a command's at once.
    assert!(driven.context.event(Event::Shortcut(bare(Key::Escape))));
    driven.frame();
    assert_eq!(driven.state().ran, ["escape"]);
}

#[test]
fn a_context_menu_with_nothing_focused_gets_a_plain_key_before_a_command() {
    let mut driven = keys_driven();
    let label = labelled(&driven.context, Role::Label, "Right-click me");
    let at = Point {
        x: label.x + 4.0,
        y: label.y + 4.0,
    };
    driven.context.event(Event::ContextMenu(at));
    driven.frame();
    assert_eq!(driven.context.focused(), None);
    assert!(!press(&mut driven, Key::ArrowDown));
    assert!(!press(&mut driven, Key::Enter));
    assert_eq!(driven.state().picked, [0]);
    assert!(driven.state().ran.is_empty());
}

#[test]
fn an_open_menu_or_list_holds_back_every_shortcut() {
    let plain = |character| Shortcut {
        key: ShortcutKey::Character(character),
        ..bare(Key::Enter)
    };
    let bindings = [
        ("left", bare(Key::ArrowLeft)),
        ("right", bare(Key::ArrowRight)),
        ("page up", bare(Key::PageUp)),
        ("page down", bare(Key::PageDown)),
        ("delete", bare(Key::Delete)),
        ("f2", bare(Key::F2)),
        ("f5", bare(Key::F(5))),
        ("plus", plain('+')),
        ("minus", plain('-')),
        ("a", plain('a')),
        ("question", plain('?')),
        ("new", Shortcut::primary('n')),
        (
            "shift down",
            Shortcut {
                shift: true,
                ..bare(Key::ArrowDown)
            },
        ),
    ];
    for popup in ["menu", "combo", "date", "context"] {
        let held = bindings.clone();
        let mut driven = Driven::new(
            Size::new(600.0, 1200.0),
            Keys::default(),
            move |state, ui| {
                bound(ui, &held);
                ui.keyed("page", |ui| {
                    ui.column(Style::default(), |ui| popups(state, ui));
                });
            },
        );
        if popup == "context" {
            let label = labelled(&driven.context, Role::Label, "Right-click me");
            driven.context.event(Event::ContextMenu(Point {
                x: label.x + 4.0,
                y: label.y + 4.0,
            }));
        } else {
            let id = driven.context.find(&["page", popup]).unwrap();
            driven.context.action(id, Action::Activate);
        }
        // Before the popup is declared, and after.
        for declared in [false, true] {
            for (id, shortcut) in &bindings {
                let taken = driven.context.event(Event::Shortcut(shortcut.clone()));
                assert!(!taken, "{popup}, declared {declared}: {id}");
            }
            driven.frame();
            assert!(driven.state().ran.is_empty(), "{popup}");
        }
        key(&mut driven.context, Key::Escape);
        driven.frame();
        for (id, shortcut) in &bindings {
            let taken = driven.context.event(Event::Shortcut(shortcut.clone()));
            assert!(taken, "{popup} is closed: {id}");
        }
    }
}

/// What a menu does not use is not for the text it is open over either.
#[cfg(feature = "std")]
#[test]
fn a_context_menu_keeps_keys_and_text_from_what_is_under_it() {
    let mut driven = Driven::new(ROOT, Keys::default(), list_page);
    let area = named(&driven.context, "Editor");
    driven.context.action(area, Action::Focus);
    driven
        .context
        .event(Event::Text(TextEdit::Insert("one".into())));
    driven.frame();
    press_context_menu(&mut driven);
    for edit in [
        TextEdit::Insert("x".into()),
        TextEdit::Backspace { word: false },
        TextEdit::SelectAll,
    ] {
        assert!(!driven.context.event(Event::Text(edit)));
    }
    key(&mut driven.context, Key::PageUp);
    key(&mut driven.context, Key::Escape);
    driven.frame();
    assert_eq!(driven.state().notes.text(), "one");
    assert_eq!(driven.context.selected_text(), None);
    // Closed, the text has the keyboard again.
    driven
        .context
        .event(Event::Text(TextEdit::Insert("x".into())));
    driven.frame();
    assert_eq!(driven.state().notes.text(), "onex");
}

#[test]
fn an_autocomplete_list_claims_enter_only_with_a_highlight() {
    let mut driven = keys_driven();
    focus(&mut driven, "fruit");
    driven
        .context
        .event(Event::Text(TextEdit::Insert("a".into())));
    driven.frame();
    assert!(driven.context.find(&["fruit", "$popup"]).is_some());
    assert!(press(&mut driven, Key::Enter), "no highlight yet");
    assert!(press(&mut driven, Key::ArrowLeft), "the field's caret");
    assert!(!press(&mut driven, Key::ArrowDown));
    assert!(!press(&mut driven, Key::Enter));
    assert_eq!(driven.state().fruit, "apple");
    assert_eq!(driven.state().ran, ["enter", "left"]);
    // The pick closed the list.
    assert!(press(&mut driven, Key::Escape));
}

#[test]
fn an_open_calendar_gets_its_keys_before_a_command() {
    let mut driven = keys_driven();
    let id = driven.context.find(&["date"]).unwrap();
    driven.context.action(id, Action::Activate);
    // Opened, and not declared yet.
    assert!(!driven.context.event(Event::Shortcut(bare(Key::ArrowDown))));
    driven.frame();
    assert!(!press(&mut driven, Key::ArrowDown));
    assert!(!press(&mut driven, Key::Enter));
    assert!(press(&mut driven, Key::Enter), "closed by the pick");
    assert_eq!(driven.state().ran, ["enter"]);
}

fn layers_page(_: &Keys, ui: &mut Ui<'_, Handler<Keys>>) {
    bound(ui, &[("escape", bare(Key::Escape))]);
    ui.dialog(
        "dialog",
        true,
        DialogOptions::new("Done"),
        on(|_: &mut Keys, _: bool| {}),
        |ui| {
            bound(ui, &[("inside", bare(Key::Enter))]);
        },
    );
}

#[test]
fn a_command_still_wins_over_a_dialog() {
    let mut driven = Driven::new(ROOT, Keys::default(), layers_page);
    driven.frame();
    assert!(driven.context.event(Event::Shortcut(bare(Key::Enter))));
}

#[cfg(feature = "std")]
fn list_page(state: &Keys, ui: &mut Ui<'_, Handler<Keys>>) {
    bound(ui, &[("down", bare(Key::ArrowDown))]);
    let items = [MenuItem::new("One"), MenuItem::new("Two")];
    let pick = on(|s: &mut Keys, index: usize| s.picked.push(index));
    ui.context_menu(&items, Style::default(), pick, |ui| {
        let edit = on(|s: &mut Keys, op: TextOp| s.notes.apply(op));
        ui.text_area(&state.notes, CodeEditorOptions::default(), edit);
    });
}

#[cfg(feature = "std")]
#[test]
fn a_context_menu_over_a_focused_text_area_has_the_keys() {
    let mut driven = Driven::new(ROOT, Keys::default(), list_page);
    let area = named(&driven.context, "Editor");
    driven.context.action(area, Action::Focus);
    driven.frame();
    press_context_menu(&mut driven);
    assert!(!press(&mut driven, Key::ArrowDown));
    assert!(!press(&mut driven, Key::Enter));
    assert_eq!(driven.state().picked.len(), 1);
}

#[cfg(feature = "std")]
fn press_context_menu(driven: &mut Driven<Keys>) {
    key(&mut driven.context, Key::ContextMenu);
    driven.frame();
}

#[test]
fn a_list_of_suggestions_leaves_typing_and_shortcuts_with_a_modifier() {
    let shifted = |key| Shortcut {
        shift: true,
        ..bare(key)
    };
    let mut driven = Driven::new(ROOT, Keys::default(), move |state, ui| {
        bound(
            ui,
            &[
                ("tab", shifted(Key::Tab)),
                ("down", shifted(Key::ArrowDown)),
                ("k", Shortcut::primary('k')),
            ],
        );
        popups(state, ui);
    });
    focus(&mut driven, "fruit");
    for typed in ["a", "p"] {
        driven
            .context
            .event(Event::Text(TextEdit::Insert(typed.into())));
        driven.frame();
        assert!(driven.context.find(&["fruit", "$popup"]).is_some());
    }
    assert_eq!(driven.state().fruit, "ap");
    for (shortcut, taken) in [
        (shifted(Key::ArrowDown), true),
        (Shortcut::primary('k'), true),
        (shifted(Key::Tab), false),
    ] {
        assert_eq!(driven.context.event(Event::Shortcut(shortcut)), taken);
    }
}

#[test]
fn a_menu_just_opened_keeps_the_arrow_that_may_open_a_submenu() {
    let mut driven = Driven::new(ROOT, Keys::default(), |_, ui| {
        bound(ui, &[("right", bare(Key::ArrowRight))]);
        let menu = Menu::new([MenuEntry::submenu(
            "More",
            [MenuEntry::Command(Command::with_id("a", "A", None))],
        )]);
        ui.keyed("menu", |ui| {
            ui.command_menu("Menu", &menu);
        });
    });
    focus(&mut driven, "menu");
    key(&mut driven.context, Key::Enter);
    assert!(!press(&mut driven, Key::ArrowRight));
    driven.frame();
    assert!(driven.state().ran.is_empty());
    assert!(
        driven
            .context
            .find(&["menu", "$popup", "0", "$popup"])
            .is_some()
    );
}

/// A command takes the arrow when it comes, but the calendar that the Enter
/// before it opens has it by the time it is delivered.
#[test]
fn a_shortcut_that_waited_behind_the_key_that_opened_a_popup_goes_to_the_popup() {
    let day = |day| Date::new(2026, 3, day).expect("a date that exists");
    let mut driven = Driven::new(ROOT, Keys::default(), move |_, ui| {
        bound(ui, &[("down", bare(Key::ArrowDown))]);
        ui.keyed("date", |ui| {
            let pick = on(|s: &mut Keys, date: Date| s.picked.push(date.day.into()));
            ui.date_picker("Date", Some(day(10)), pick);
        });
    });
    focus(&mut driven, "date");
    key(&mut driven.context, Key::Enter);
    driven.frame();
    // Closed, and not declared as closed yet: the next key waits.
    key(&mut driven.context, Key::Escape);
    key(&mut driven.context, Key::Enter);
    assert!(driven.context.event(Event::Shortcut(bare(Key::ArrowDown))));
    for _ in 0..3 {
        driven.frame();
    }
    key(&mut driven.context, Key::Enter);
    driven.frame();
    assert_eq!(driven.state().picked, [17]);
    assert!(driven.state().ran.is_empty());
}

#[derive(Default)]
struct Covered {
    dialog: bool,
    /// Whether the dialog holds a field and a button, or nothing to focus.
    fields: bool,
    ran: Vec<&'static str>,
    picked: Vec<usize>,
    name: String,
}

fn covered_page(state: &Covered, ui: &mut Ui<'_, Handler<Covered>>) {
    let pick = || on(|s: &mut Covered, index: usize| s.picked.push(index));
    let items = [MenuItem::new("One"), MenuItem::new("Two")];
    ui.keyed("menu", |ui| {
        ui.menu("Menu", &items, pick());
    });
    ui.context_menu(&items, Style::default(), pick(), |ui| {
        ui.label("Right-click me");
    });
    ui.dialog(
        "dialog",
        state.dialog,
        DialogOptions::new("Sure?"),
        on(|s: &mut Covered, open: bool| s.dialog = open),
        |ui| {
            for (id, pressed) in [("ok", Key::Enter), ("next", Key::ArrowDown)] {
                let command = Command::with_id(id, id, Some(bare(pressed))).while_editing();
                ui.keyed(id, |ui| {
                    let style = Style::button().focusable(state.fields);
                    let button = Button::new(id).command(&command).style(style);
                    ui.button(button.on_click(act(move |s: &mut Covered| s.ran.push(id))));
                });
            }
            if state.fields {
                let name = on(|s: &mut Covered, name: String| s.name = name);
                let submit = act(|s: &mut Covered| s.ran.push("submit"));
                ui.keyed("name", |ui| {
                    ui.text_input(TextInput::new("Name").on_submit(submit), &state.name, name);
                });
            }
        },
    );
}

/// The page with a menu open and a modal dialog that appeared over it.
fn covered(context_menu: bool, fields: bool) -> Driven<Covered> {
    let state = Covered {
        fields,
        ..Covered::default()
    };
    let mut driven = Driven::new(ROOT, state, covered_page);
    if context_menu {
        let label = labelled(&driven.context, Role::Label, "Right-click me");
        driven.context.event(Event::ContextMenu(Point {
            x: label.x + 4.0,
            y: label.y + 4.0,
        }));
    } else {
        let menu = driven.context.find(&["menu"]).unwrap();
        driven.context.action(menu, Action::Focus);
        key(&mut driven.context, Key::Enter);
    }
    driven.frame();
    assert!(support::shows(&driven.context, "Two"), "the menu is open");
    driven.send(|s| s.dialog = true);
    driven.frame();
    driven.frame();
    assert!(
        !support::shows(&driven.context, "Two"),
        "the dialog closed it"
    );
    driven
}

#[test]
fn a_menu_behind_a_modal_dialog_takes_no_key_from_it() {
    for (context_menu, fields) in [(false, false), (false, true), (true, false), (true, true)] {
        let case = format!("context menu {context_menu}, fields {fields}");
        for (pressed, id) in [(Key::Enter, "ok"), (Key::ArrowDown, "next")] {
            let mut driven = covered(context_menu, fields);
            let taken = driven.context.event(Event::Shortcut(bare(pressed)));
            driven.frame();
            assert!(taken, "{case}: {id}");
            assert_eq!(driven.state().ran, [id], "{case}");
            assert!(driven.state().picked.is_empty(), "{case}");
        }
        // Escape, which no command has, is the dialog's.
        let mut driven = covered(context_menu, fields);
        assert!(
            !driven.context.event(Event::Shortcut(bare(Key::Escape))),
            "{case}"
        );
        key(&mut driven.context, Key::Escape);
        driven.frame();
        assert!(!driven.state().dialog, "{case}");
    }
}

#[test]
fn a_key_press_behind_no_shortcut_goes_to_the_dialog_over_a_menu() {
    for context_menu in [false, true] {
        let mut driven = covered(context_menu, true);
        let field = named(&driven.context, "Name");
        driven.context.action(field, Action::Focus);
        driven.frame();
        key(&mut driven.context, Key::ArrowDown);
        key(&mut driven.context, Key::Enter);
        driven.frame();
        assert_eq!(
            driven.state().ran,
            ["submit"],
            "context menu {context_menu}"
        );
        assert!(
            driven.state().picked.is_empty(),
            "context menu {context_menu}"
        );
    }
}

#[test]
fn the_menu_bar_gets_left_and_right_before_a_command() {
    let mut driven = Driven::new(ROOT, Keys::default(), |_, ui| {
        bound(
            ui,
            &[
                ("left", bare(Key::ArrowLeft)),
                ("right", bare(Key::ArrowRight)),
            ],
        );
        let item = |id| MenuEntry::Command(Command::with_id(id, id, None));
        ui.menu_bar(&Menu::new([
            MenuEntry::submenu("File", [item("a")]),
            MenuEntry::submenu("Edit", [item("b")]),
        ]));
    });
    let bar = driven
        .context
        .node(named(&driven.context, "File"))
        .unwrap()
        .bounds;
    let at = Point {
        x: bar.x + bar.width / 2.0,
        y: bar.y + bar.height / 2.0,
    };
    driven.context.event(Event::pointer_moved(at));
    driven.context.event(Event::pointer_down());
    driven.context.event(Event::pointer_up());
    driven.frame();
    let item = |driven: &Driven<Keys>| {
        let shown = |label| support::shows(&driven.context, label);
        (shown("a"), shown("b"))
    };
    assert_eq!(item(&driven), (true, false));
    assert!(!press(&mut driven, Key::ArrowRight));
    assert_eq!(item(&driven), (false, true));
    assert!(!press(&mut driven, Key::ArrowLeft));
    assert_eq!(item(&driven), (true, false));
    assert!(driven.state().ran.is_empty());
}

/// A palette with its width, placeholder, footer and panel style set.
fn dressed(state: &Palette, ui: &mut Ui<'_, Handler<Palette>>) {
    let commands: Vec<Command> = (0..30)
        .map(|index| Command::with_id(format!("c{index}"), format!("Command {index}"), None))
        .collect();
    ui.command_palette(
        state.open,
        &state.query,
        &commands,
        CommandPalette::new(on(|s: &mut Palette, query: String| s.query = query))
            .width(Length::Px(320.0))
            .placeholder("Type a command")
            .footer("Enter runs it")
            .style(Style::default().background(Color::rgb(10, 20, 30))),
    );
}

#[test]
fn a_palette_takes_a_width_a_placeholder_a_footer_and_a_panel_style() {
    // Short enough that the window decides how many rows there are.
    for height in (330_u16..=520).step_by(5).map(f32::from) {
        let size = Size::new(600.0, height);
        let open = Palette {
            open: true,
            ..Palette::default()
        };
        let mut driven = Driven::new(size, open, dressed);
        driven.frame();
        let bounds = |driven: &Driven<Palette>, label: &str| {
            driven
                .context
                .node(named(&driven.context, label))
                .unwrap()
                .bounds
        };
        let field = driven
            .context
            .node(named(&driven.context, "Search commands"))
            .unwrap();
        assert_eq!(field.semantics.placeholder, "Type a command");
        // Less the panel's padding of 20 and border of 1 on each side.
        assert_eq!(field.bounds.width, 278.0);
        let footer = bounds(&driven, "Enter runs it");
        assert!(
            footer.y + footer.height <= height - 12.0,
            "{height}: {footer:?}"
        );
        assert!(driven.context.scene().primitives.iter().any(|primitive| {
            matches!(primitive, Primitive::Quad { color, .. } if *color == Color::rgb(10, 20, 30))
        }));
        if height == 400.0 {
            // Four rows of 40, where a palette without a footer shows five.
            let rows = footer.y - (field.bounds.y + field.bounds.height);
            assert!((160.0..200.0).contains(&rows), "{rows}");
        }
        // The list scrolls to the highlight and the footer stays put.
        for _ in 0..20 {
            key(&mut driven.context, Key::ArrowDown);
            driven.frame();
        }
        assert_eq!(bounds(&driven, "Enter runs it"), footer, "{height}");
        driven.state_mut().query = "nothing".into();
        driven.frame();
        named(&driven.context, "Enter runs it");
    }
}
