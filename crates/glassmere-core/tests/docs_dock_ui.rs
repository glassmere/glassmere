//! Pins what the doc comments of the dock types say about a dock on screen:
//! logical coordinates are measured from the dock's own top-left corner, a
//! float is moved by its grip and resized by its other handle, and a pinned
//! panel cannot be closed.

mod support;

use glassmere_core::app::Action as Message;
use glassmere_core::{
    Action, Context, DockAction, DockArea, DockLayout, DockNode, DockOptions, DockPanel,
    DockTarget, DockZone, Event, Key, Length, Modifiers, NodeId, Role, Style, Ui,
};
use glassmere_scene::{Point, Rect, Size};
use support::{Driven, act, labelled};

const ROOT: Size = Size::new(800.0, 600.0);
const INSET: f32 = 30.0;

struct Docked {
    layout: DockLayout,
    actions: Vec<DockAction>,
    native: bool,
}

fn panels() -> Vec<DockPanel> {
    vec![
        DockPanel::pinned("files", "Files"),
        DockPanel::new("editor", "Editor"),
        DockPanel::new("inspector", "Inspector"),
    ]
}

fn view(state: &Docked, ui: &mut Ui<'_, Message<Docked>>) {
    // The dock sits inside a padded column, so its corner is not the window's.
    ui.column(
        Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Percent(1.0))
            .padding(INSET),
        |ui| {
            ui.dock(
                &state.layout,
                &panels(),
                DockOptions {
                    native_windows: state.native,
                    ..DockOptions::default()
                },
                |action| {
                    act(move |s: &mut Docked| {
                        s.actions.push(action.clone());
                        s.layout.apply(action.clone());
                    })
                },
                |ui, id| ui.label(format!("content:{id}")),
            );
        },
    );
}

fn start() -> Driven<Docked> {
    let layout = DockLayout::new(DockNode::row(
        0.5,
        DockNode::tabs(["files"]),
        DockNode::tabs(["editor", "inspector"]),
    ));
    let mut driven = Driven::new(
        ROOT,
        Docked {
            layout,
            actions: Vec::new(),
            native: false,
        },
        view,
    );
    driven.state_mut().layout.move_panel(
        "inspector",
        DockTarget::Float {
            x: 100.0,
            y: 50.0,
            width: 300.0,
            height: 200.0,
        },
    );
    driven.frame();
    driven.frame();
    driven
}

fn find(context: &Context, matches: impl Fn(&glassmere_core::NodeSnapshot) -> bool) -> NodeId {
    let mut stack = vec![context.root()];
    while let Some(id) = stack.pop() {
        let node = context.node(id).unwrap();
        if matches(&node) {
            return id;
        }
        stack.extend(node.children.iter().rev());
    }
    panic!("not found");
}

fn up(context: &Context, mut id: NodeId, steps: usize) -> NodeId {
    for _ in 0..steps {
        id = context.node(id).unwrap().parent.unwrap();
    }
    id
}

fn bounds(context: &Context, id: NodeId) -> Rect {
    context.node(id).unwrap().bounds
}

fn center(rect: Rect) -> Point {
    Point {
        x: rect.x + rect.width / 2.0,
        y: rect.y + rect.height / 2.0,
    }
}

#[test]
fn a_float_is_placed_in_logical_pixels_from_the_corner_of_the_dock_that_fills_its_parent() {
    let mut driven = start();
    let context = &mut driven.context;
    let label = find(context, |node| node.semantics.label == "content:inspector");
    // label, tab panel, tabs, dock group, float, dock.
    let float = up(context, label, 4);
    let dock = up(context, label, 5);
    let (dock, float) = (bounds(context, dock), bounds(context, float));
    assert_eq!(
        dock,
        Rect {
            x: INSET,
            y: INSET,
            width: ROOT.width - 2.0 * INSET,
            height: ROOT.height - 2.0 * INSET
        }
    );
    assert_eq!(
        (
            float.x - dock.x,
            float.y - dock.y,
            float.width,
            float.height
        ),
        (100.0, 50.0, 300.0, 200.0)
    );
    // `Horizontal` puts the first side on the left.
    let files = bounds(
        context,
        find(context, |node| node.semantics.label == "content:files"),
    );
    let editor = bounds(
        context,
        find(context, |node| node.semantics.label == "content:editor"),
    );
    assert!(files.x < editor.x && files.y == editor.y);
}

#[test]
fn the_grip_moves_a_float_and_the_other_handle_resizes_it_in_dock_coordinates() {
    let mut driven = start();
    let grip = center(labelled(
        &driven.context,
        Role::Group,
        "Move floating panel",
    ));
    driven.context.event(Event::pointer_moved(grip));
    driven.context.event(Event::pointer_down());
    driven.context.event(Event::pointer_moved(Point {
        x: grip.x + 20.0,
        y: grip.y + 10.0,
    }));
    driven.context.event(Event::pointer_up());
    driven.frame();
    let Some(DockAction::FloatRect {
        float,
        x,
        y,
        width,
        height,
    }) = driven.state().actions.last().cloned()
    else {
        panic!("{:?}", driven.state().actions);
    };
    assert_eq!(
        (float.as_str(), x, y, width, height),
        ("inspector", 120.0, 60.0, 300.0, 200.0)
    );

    driven.frame();
    let resize = center(labelled(
        &driven.context,
        Role::Group,
        "Resize floating panel",
    ));
    driven.context.event(Event::pointer_moved(resize));
    driven.context.event(Event::pointer_down());
    driven.context.event(Event::pointer_moved(Point {
        x: resize.x + 40.0,
        y: resize.y + 30.0,
    }));
    driven.context.event(Event::pointer_up());
    driven.frame();
    let Some(DockAction::FloatRect {
        x,
        y,
        width,
        height,
        ..
    }) = driven.state().actions.last().cloned()
    else {
        panic!();
    };
    assert_eq!((x, y, width, height), (120.0, 60.0, 340.0, 230.0));
}

#[test]
fn a_pinned_panel_has_no_close_button_and_a_closable_one_is_closed_by_delete() {
    let mut driven = start();
    // Only the closable panel's tab has a close button.
    let closes: Vec<_> = {
        let context = &driven.context;
        let mut stack = vec![context.root()];
        let mut found = Vec::new();
        while let Some(id) = stack.pop() {
            let node = context.node(id).unwrap();
            if node.semantics.label.starts_with("Close") {
                found.push(node.semantics.label.clone());
            }
            stack.extend(node.children.iter().rev());
        }
        found
    };
    assert_eq!(closes.len(), 2, "{closes:?}");
    assert!(closes.iter().any(|label| label.contains("Editor")));
    assert!(closes.iter().any(|label| label.contains("Inspector")));
    assert!(!closes.iter().any(|label| label.contains("Files")));

    let editor = center(labelled(&driven.context, Role::Tab, "Editor"));
    driven.context.event(Event::pointer_moved(editor));
    driven.context.event(Event::pointer_down());
    driven.context.event(Event::pointer_up());
    driven.frame();
    driven.context.event(Event::KeyDown {
        key: Key::Delete,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    driven.frame();
    assert_eq!(
        driven.state().actions.last(),
        Some(&DockAction::Close("editor".into()))
    );
    assert!(!driven.state().layout.contains("editor"));
}

#[test]
fn each_entry_of_the_main_docks_panel_menu_sends_the_move_its_label_names() {
    let editor = |target| DockAction::Move {
        panel: "editor".into(),
        target,
    };
    let edge = |zone| DockTarget::Edge {
        area: DockArea::Main,
        zone,
    };
    // "Move to main window" is for a panel in a window of its own, which the
    // window tests in `docking.rs` cover.
    for (label, expected) in [
        (
            // The inspector floats already, so the next float is offset by one.
            "Float",
            editor(DockTarget::Float {
                x: 64.0,
                y: 64.0,
                width: 360.0,
                height: 260.0,
            }),
        ),
        (
            "Move to new window",
            editor(DockTarget::Window {
                width: 640.0,
                height: 480.0,
            }),
        ),
        ("Dock left", editor(edge(DockZone::Left))),
        ("Dock right", editor(edge(DockZone::Right))),
        ("Dock top", editor(edge(DockZone::Top))),
        ("Dock bottom", editor(edge(DockZone::Bottom))),
        (
            "Move to next group",
            editor(DockTarget::Group {
                anchor: "inspector".into(),
                zone: DockZone::Center,
            }),
        ),
        ("Close", DockAction::Close("editor".into())),
    ] {
        let mut driven = start();
        driven.state_mut().native = true;
        driven.frame();
        let tab = center(labelled(&driven.context, Role::Tab, "Editor"));
        driven.context.event(Event::pointer_moved(tab));
        driven.context.event(Event::pointer_down());
        driven.context.event(Event::pointer_up());
        driven.frame();
        driven.context.event(Event::KeyDown {
            key: Key::ContextMenu,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        driven.frame();
        let entry = find(&driven.context, |node| node.semantics.label == label);
        assert!(driven.context.action(entry, Action::Activate), "{label}");
        driven.frame();
        assert_eq!(driven.state().actions.last(), Some(&expected), "{label}");
    }
}
