//! A window that draws its own title bar: moving it, sizing it and the three
//! buttons. The host is a test here, taking the commands and answering with
//! what it did.
mod support;

use glassmere_core::{
    App, Button, Context, DialogOptions, Effects, Event, Length, MonospaceMeasurer, ResizeEdge,
    Style, Ui, WindowCommand, WindowInfo,
};
use glassmere_scene::{Point, Size};
use std::time::Duration;
use support::Host;

const ROOT: Size = Size::new(400.0, 300.0);

#[derive(Clone)]
enum Msg {
    Menu,
    Window(WindowCommand),
    Dialog(bool),
}

#[derive(Default)]
struct Chrome {
    clicks: usize,
    dialog: bool,
}

impl App for Chrome {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Menu => self.clicks += 1,
            Msg::Window(command) => effects.window_command(command),
            Msg::Dialog(open) => self.dialog = open,
        }
    }

    /// A window with a title bar of its own: a label, a button inside the bar,
    /// the window buttons, and the resize edges over everything.
    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.keyed("bar", |ui| {
            ui.title_bar(
                Style {
                    padding: 6.0,
                    gap: 8.0,
                    width: Length::Percent(1.0),
                    ..Style::default()
                },
                |ui| {
                    ui.keyed("title", |ui| ui.label("My application"));
                    ui.keyed("menu", |ui| {
                        ui.button(Button::new("File").on_click(Msg::Menu))
                    });
                    // Empty space, which is where a title bar is grabbed.
                    ui.keyed("gap", |ui| ui.container(Style::default().grow(1.0), |_| {}));
                    ui.keyed("buttons", |ui| ui.window_buttons(Msg::Window));
                },
            );
        });
        ui.keyed("body", |ui| ui.label("Content"));
        ui.keyed("edges", |ui| ui.resize_frame(6.0));
        ui.dialog(
            "sure",
            self.dialog,
            DialogOptions::new("Sure?"),
            Msg::Dialog,
            |ui| {
                ui.keyed("yes", |ui| ui.button("Yes"));
            },
        );
    }
}

fn centre(context: &Context, path: &[&str]) -> Point {
    let bounds = context.node(context.find(path).unwrap()).unwrap().bounds;
    Point {
        x: bounds.x + bounds.width / 2.0,
        y: bounds.y + bounds.height / 2.0,
    }
}

fn press(context: &mut Context, at: Point) {
    context.event(Event::pointer_moved(at));
    context.event(Event::pointer_down());
    context.event(Event::pointer_up());
}

#[test]
fn pressing_the_bar_moves_the_window_and_pressing_it_twice_maximizes_it() {
    let mut h = Host::new(Chrome::default(), ROOT);
    h.frame();
    assert!(h.context.take_window_commands().is_empty());

    // The empty stretch of the strip, which is where it is grabbed.
    let empty = centre(&h.context, &["bar", "gap"]);
    h.context.set_now(Duration::from_millis(100));
    press(&mut h.context, empty);
    assert_eq!(h.context.take_window_commands(), [WindowCommand::Drag]);

    // Again, soon and near: that is the gesture for maximizing.
    h.context.set_now(Duration::from_millis(300));
    press(&mut h.context, empty);
    assert_eq!(
        h.context.take_window_commands(),
        [WindowCommand::ToggleMaximize]
    );
    // A third, long after the second, is a move again.
    h.context.set_now(Duration::from_secs(2));
    press(&mut h.context, empty);
    assert_eq!(h.context.take_window_commands(), [WindowCommand::Drag]);
}

#[test]
fn a_control_in_the_bar_is_pressed_rather_than_the_window_moved() {
    let mut h = Host::new(Chrome::default(), ROOT);
    h.frame();
    let at = centre(&h.context, &["bar", "menu"]);
    press(&mut h.context, at);
    assert!(
        h.context.take_window_commands().is_empty(),
        "the button took the press"
    );
    h.frame();
    assert_eq!(h.app.clicks, 1);
}

#[test]
fn the_window_buttons_ask_for_what_they_say() {
    let mut h = Host::new(Chrome::default(), ROOT);
    h.frame();
    for (key, command) in [
        ("minimize", WindowCommand::Minimize),
        ("maximize", WindowCommand::ToggleMaximize),
        ("close", WindowCommand::Close),
    ] {
        let at = centre(&h.context, &["bar", "buttons", key]);
        press(&mut h.context, at);
        // The button sends its command as a message; the app asks the window
        // for it, and the host takes it from the batch.
        h.frame();
        assert_eq!(h.context.take_window_commands(), [command], "{key}");
    }
}

#[test]
fn the_middle_button_follows_what_the_host_says_about_the_window() {
    let mut h = Host::new(Chrome::default(), ROOT);
    let glyph = |context: &Context| {
        context
            .details(context.find(&["bar", "buttons", "maximize"]).unwrap())
            .unwrap()
            .text
    };
    h.frame();
    let restored = glyph(&h.context);
    h.context.set_window_info(WindowInfo {
        maximized: true,
        focused: true,
    });
    h.frame();
    assert_ne!(glyph(&h.context), restored, "it says restore now");
    h.context.set_window_info(WindowInfo::default());
    h.frame();
    assert_eq!(glyph(&h.context), restored);
}

/// Presses each edge, which must ask for a resize by it.
fn pull_every_edge(context: &mut Context) {
    for (edge, inside) in [
        (ResizeEdge::North, Point { x: 200.0, y: 3.0 }),
        (ResizeEdge::South, Point { x: 200.0, y: 297.0 }),
        (ResizeEdge::West, Point { x: 3.0, y: 150.0 }),
        (ResizeEdge::East, Point { x: 397.0, y: 150.0 }),
        (ResizeEdge::NorthWest, Point { x: 3.0, y: 3.0 }),
        (ResizeEdge::NorthEast, Point { x: 397.0, y: 3.0 }),
        (ResizeEdge::SouthWest, Point { x: 3.0, y: 297.0 }),
        (ResizeEdge::SouthEast, Point { x: 397.0, y: 297.0 }),
    ] {
        press(context, inside);
        assert_eq!(
            context.take_window_commands(),
            [WindowCommand::Resize(edge)],
            "{}",
            edge.name()
        );
        // And the host is told which cursor to show there.
        let hovered = context.hovered().expect("a grip under the pointer");
        assert_eq!(context.resize_grip(hovered), Some(edge));
    }
}

#[test]
fn the_edges_lie_along_the_window_and_each_one_pulls_its_own_way() {
    let mut h = Host::new(Chrome::default(), ROOT);
    h.frame();
    // The first frame does not know the size yet; the second does.
    h.frame();
    pull_every_edge(&mut h.context);
    // The middle of the window is not an edge.
    press(&mut h.context, Point { x: 200.0, y: 150.0 });
    assert!(h.context.take_window_commands().is_empty());
}

#[test]
fn the_edges_resize_the_window_while_a_modal_dialog_is_open() {
    let mut h = Host::new(
        Chrome {
            dialog: true,
            ..Chrome::default()
        },
        ROOT,
    );
    h.frame();
    h.frame();
    let yes = h.context.find(&["$dialog:sure", "$panel", "yes"]);
    assert_eq!(h.context.focused(), yes);
    pull_every_edge(&mut h.context);
    h.frame();
    assert!(h.app.dialog, "it is not the scrim that was pressed");
    assert_eq!(h.context.focused(), yes, "the focus stays in the dialog");
    // Between the edge and the dialog it is.
    press(&mut h.context, Point { x: 200.0, y: 280.0 });
    assert!(h.context.take_window_commands().is_empty());
    h.frame();
    assert!(!h.app.dialog);
}

#[test]
fn the_edges_are_over_a_modal_dialog_wherever_the_view_declares_them() {
    type View = fn(&mut Ui<'_, ()>);
    fn dialog(ui: &mut Ui<'_, ()>) {
        ui.dialog("sure", true, DialogOptions::new("Sure?"), |_| (), |_| {});
    }
    let views: [(&str, View); 5] = [
        ("by a title bar", |ui| {
            ui.title_bar(Style::default(), |_| {});
            dialog(ui);
        }),
        ("after the dialog", |ui| {
            dialog(ui);
            ui.resize_frame(6.0);
        }),
        ("before the dialog", |ui| {
            ui.resize_frame(6.0);
            dialog(ui);
        }),
        ("inside a padded column", |ui| {
            ui.column(Style::default().padding(20.0), |ui| ui.resize_frame(6.0));
            dialog(ui);
        }),
        ("by one line for two columns", |ui| {
            let frame = |ui: &mut Ui<'_, ()>| ui.resize_frame(6.0);
            ui.column(Style::default(), frame);
            ui.column(Style::default(), frame);
            dialog(ui);
        }),
    ];
    for (place, view) in views {
        let mut context = Context::new();
        for _ in 0..2 {
            context.run(ROOT, &mut MonospaceMeasurer, view);
        }
        press(&mut context, Point { x: 3.0, y: 150.0 });
        assert_eq!(
            context.take_window_commands(),
            [WindowCommand::Resize(ResizeEdge::West)],
            "{place}"
        );
    }
}

/// How many of the eight grips the context declares.
fn edges(context: &Context) -> usize {
    ResizeEdge::ALL
        .into_iter()
        .filter(|edge| context.find(&["edges", edge.name()]).is_some())
        .count()
}

#[test]
fn a_window_too_small_for_its_own_edges_has_none() {
    // Of 6 px, the two edges along a side need more than 12 px between them.
    for ((width, height), grips) in [
        ((400.0, 300.0), 8),
        ((13.0, 300.0), 8),
        ((300.0, 13.0), 8),
        ((8.0, 8.0), 0),
        ((8.0, 300.0), 0),
        ((300.0, 8.0), 0),
        ((12.0, 300.0), 0),
        ((300.0, 12.0), 0),
    ] {
        let mut context = Context::new();
        // The first frame does not know the size yet; the second does.
        for _ in 0..2 {
            context.run(Size::new(width, height), &mut MonospaceMeasurer, |ui| {
                ui.keyed("edges", |ui| ui.resize_frame(6.0));
            });
        }
        assert_eq!(edges(&context), grips, "{width} x {height}");
    }
}

#[test]
fn a_maximized_window_has_no_edges_over_its_title_bar() {
    let mut h = Host::new(Chrome::default(), ROOT);
    h.context.set_window_info(WindowInfo {
        maximized: true,
        focused: true,
    });
    h.frame();
    h.frame();
    assert_eq!(edges(&h.context), 0);
    // The top row of the screen is the title bar's, as it is the system's.
    press(&mut h.context, Point { x: 200.0, y: 1.0 });
    assert_eq!(h.context.take_window_commands(), [WindowCommand::Drag]);
}
