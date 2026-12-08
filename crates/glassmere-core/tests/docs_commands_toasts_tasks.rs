//! Behaviour that the documentation of commands, toasts, tasks, messages,
//! themes and drag payloads states, and that no other test pins.
use glassmere_core::{
    Command, Context, DragPayload, DropKind, Event, Key, MessageArg, MonospaceMeasurer, ResizeEdge,
    Shortcut, ShortcutKey, Tasks, Theme, Toast, ToastKind, Ui,
};
use glassmere_scene::Size;
use std::time::Duration;

const ROOT: Size = Size::new(400.0, 300.0);

fn declared(context: &mut Context, command: &Command) {
    context.run(ROOT, &mut MonospaceMeasurer, |ui: &mut Ui<'_>| {
        ui.command_button(command, ());
    });
}

#[test]
fn a_command_made_with_an_id_starts_enabled_unscoped_and_not_while_editing() {
    let command = Command::with_id("save", "Save", None);
    assert_eq!(command.id, "save");
    assert_eq!(command.label, "Save");
    assert_eq!(command.shortcut, None);
    assert!(command.enabled && !command.scoped && !command.while_editing);
    // `new` uses the label as the identity.
    let command = Command::new("Open", None);
    assert_eq!(
        (command.id.as_str(), command.label.as_str()),
        ("Open", "Open")
    );
}

#[test]
fn a_shortcut_activates_a_command_only_when_the_key_and_all_modifiers_are_equal() {
    let primary = Shortcut::primary('S');
    // `primary` lowercases the character.
    assert_eq!(primary.key, ShortcutKey::Character('s'));
    let mut command = Command::with_id("save", "Save", Some(primary.clone()));
    let mut context = Context::new();
    declared(&mut context, &command);

    let with = |change: &dyn Fn(&mut Shortcut)| {
        let mut shortcut = primary.clone();
        change(&mut shortcut);
        shortcut
    };
    for wrong in [
        with(&|s| s.shift = true),
        with(&|s| s.alt = true),
        with(&|s| s.control = !s.control),
        with(&|s| s.super_key = !s.super_key),
        with(&|s| s.key = ShortcutKey::Character('S')),
        with(&|s| s.key = ShortcutKey::Named(Key::Enter)),
    ] {
        assert!(
            !context.event(Event::Shortcut(wrong.clone())),
            "{wrong:?} must not fire it"
        );
    }
    assert!(context.event(Event::Shortcut(primary.clone())));

    // A disabled command does nothing on its shortcut.
    command.enabled = false;
    declared(&mut context, &command);
    assert!(!context.event(Event::Shortcut(primary)));
}

#[test]
fn toasts_stay_five_seconds_and_errors_and_actions_longer() {
    let five = Some(Duration::from_secs(5));
    let eight = Some(Duration::from_secs(8));
    assert_eq!(Toast::new("a").duration, five);
    assert_eq!(Toast::new("a").kind, ToastKind::Info);
    assert_eq!(Toast::success("a").duration, five);
    assert_eq!(Toast::warning("a").duration, five);
    assert_eq!(Toast::success("a").kind, ToastKind::Success);
    assert_eq!(Toast::warning("a").kind, ToastKind::Warning);
    assert_eq!(Toast::error("a").duration, eight);
    assert_eq!(Toast::error("a").kind, ToastKind::Error);

    // An error whose duration is not the default five seconds keeps it.
    let short = Duration::from_secs(3);
    assert_eq!(
        Toast::new("a")
            .duration(short)
            .kind(ToastKind::Error)
            .duration,
        Some(short)
    );
    // The default is recognised by its value: five seconds set by hand is
    // lengthened too.
    assert_eq!(
        Toast::new("a")
            .duration(Duration::from_secs(5))
            .kind(ToastKind::Error)
            .duration,
        eight
    );

    // An action needs at least eight seconds, and never shortens or ends a
    // sticky toast.
    assert_eq!(Toast::new("a").action("Undo").duration, eight);
    let long = Duration::from_secs(20);
    assert_eq!(
        Toast::new("a").duration(long).action("Undo").duration,
        Some(long)
    );
    assert_eq!(Toast::new("a").sticky().action("Undo").duration, None);
    assert_eq!(Toast::new("a").sticky().duration, None);
    assert_eq!(Toast::new("a").tag("t").tag, "t");
}

#[test]
fn a_cancelled_or_superseded_job_is_not_listed_as_running() {
    let mut tasks = Tasks::<&str, u32>::new(8, || true);
    let first = tasks.start("search");
    let other = tasks.start("index");
    let mut keys: Vec<_> = tasks.running_keys().copied().collect();
    keys.sort_unstable();
    assert_eq!(keys, ["index", "search"]);

    // Cancelled: the job's sender is still alive, but the key is no longer
    // listed, and neither is the job reported as running.
    tasks.cancel(&"index");
    assert!(!first.cancelled() && other.cancelled());
    let keys: Vec<_> = tasks.running_keys().copied().collect();
    assert_eq!(keys, ["search"]);
    assert!(!tasks.running(&"index"));

    // Superseded: the old sender is cancelled and the key is the new job's.
    let newer = tasks.start("search");
    assert!(first.cancelled() && !newer.cancelled());
    assert_eq!(tasks.running_keys().count(), 1);

    // Ended: dropping the sender ends it.
    drop(newer);
    assert_eq!(tasks.running_keys().count(), 0);
    tasks.cancel_all();
}

#[test]
fn a_builtin_message_inserts_text_as_it_is_and_writes_numbers_plainly() {
    let context = Context::new();
    let hide = |value: MessageArg| context.tr("glassmere-grid-hide", &[("name", value)]);
    assert_eq!(hide("City".into()), "Hide City");
    assert_eq!(hide("a{b}".into()), "Hide a{b}");
    assert_eq!(hide(3.0.into()), "Hide 3");
    assert_eq!(hide(2.5.into()), "Hide 2.5");
    assert_eq!(hide(0.1_f32.into()), "Hide 0.1");
    assert_eq!(hide(7_u32.into()), "Hide 7");
}

#[test]
fn a_theme_is_dark_when_its_window_is() {
    for (theme, dark) in [
        (Theme::dark(), true),
        (Theme::light(), false),
        (Theme::high_contrast(), true),
        (Theme::high_contrast_light(), false),
    ] {
        assert_eq!(theme.is_dark(), dark, "{}", theme.name);
    }
}

#[test]
fn tokens_are_hyphenated_and_each_names_one_colour() {
    assert_eq!(glassmere_core::TOKENS.len(), 26);
    let theme = Theme::dark();
    for name in glassmere_core::TOKENS {
        assert!(theme.token(name).is_some(), "{name}");
    }
    assert_eq!(theme.token("control-hover"), Some(theme.control_hover));
    assert_eq!(
        theme.token("selection-inactive"),
        Some(theme.selection_inactive)
    );
    assert_eq!(theme.token("control_hover"), None);
    assert_eq!(theme.token("font-size"), None);
    assert_eq!(
        (Theme::dark().name.as_str(), Theme::light().name.as_str()),
        ("dark", "light")
    );
    let mut theme = theme;
    assert!(!theme.set_token("nope", glassmere_scene::Color::WHITE));
}

#[test]
fn a_theme_change_repaints_and_lays_out_only_when_the_font_changes() {
    let mut context = Context::new();
    let run = |context: &mut Context| {
        context.run(ROOT, &mut MonospaceMeasurer, |ui: &mut Ui<'_>| {
            ui.label("Hello");
        })
    };
    run(&mut context);
    let same = run(&mut context);
    assert_eq!(same.layout_passes, 0);

    let mut colours = Theme::dark();
    colours.accent = glassmere_scene::Color::rgb(1, 2, 3);
    colours.window = glassmere_scene::Color::rgb(4, 5, 6);
    context.set_theme(colours.clone());
    let stats = run(&mut context);
    assert_eq!(stats.layout_passes, 0, "colours only");
    assert!(stats.scene_rebuilt);

    let mut bigger = colours;
    bigger.font_size = 24.0;
    context.set_theme(bigger);
    let stats = run(&mut context);
    assert!(stats.layout_passes > 0, "a larger font");
}

#[test]
fn every_drag_payload_has_the_drop_kind_that_takes_it() {
    assert_eq!(DragPayload::Text("a".into()).kind(), DropKind::Text);
    assert_eq!(
        DragPayload::Item {
            domain: "list".into(),
            id: glassmere_core::ItemId(3)
        }
        .kind(),
        DropKind::Item
    );
    assert_eq!(DragPayload::Files(Vec::new()).kind(), DropKind::Files);
}

#[test]
fn the_resize_edges_are_all_eight_with_distinct_names() {
    let mut names: Vec<_> = ResizeEdge::ALL.iter().map(|edge| edge.name()).collect();
    assert_eq!(names.len(), 8);
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 8);
    assert_eq!(ResizeEdge::NorthEast.name(), "north-east");
}
