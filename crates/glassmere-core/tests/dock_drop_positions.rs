//! Pins where a dragged dock tab lands: the position reported for a drop on a
//! tab strip counts the group's full panel list (so panels the app does not
//! declare do not shift it), and the side a drop zone indicator shows is the
//! side the panel ends up on, in left-to-right and right-to-left windows.

mod support;

use glassmere_core::app::Action as Message;
use glassmere_core::{
    Context, Direction, DockAction, DockArea, DockLayout, DockNode, DockOptions, DockPanel,
    DockTarget, DockZone, Event, Modifiers, Role, Ui,
};
use glassmere_scene::{Point, Rect, Size};
use support::{Driven, act, labelled, shows};

const ROOT: Size = Size::new(800.0, 600.0);

struct Docked {
    layout: DockLayout,
    actions: Vec<DockAction>,
}

/// Every panel but `ghost`, which layouts list and the app does not declare.
fn panels() -> Vec<DockPanel> {
    ["a", "b", "c", "x"]
        .into_iter()
        .map(|id| DockPanel::pinned(id, id.to_uppercase()))
        .collect()
}

fn view(state: &Docked, ui: &mut Ui<'_, Message<Docked>>) {
    ui.dock(
        &state.layout,
        &panels(),
        DockOptions::default(),
        |action| {
            act(move |s: &mut Docked| {
                s.actions.push(action.clone());
                s.layout.apply(action.clone());
            })
        },
        |ui, id| ui.label(format!("content:{id}")),
    );
}

fn start(layout: DockLayout, direction: Direction) -> Driven<Docked> {
    let mut driven = Driven::new(
        ROOT,
        Docked {
            layout,
            actions: Vec::new(),
        },
        view,
    );
    driven.context.set_direction(direction);
    driven.frame();
    driven.frame();
    driven
}

fn center(rect: Rect) -> Point {
    Point {
        x: rect.x + rect.width / 2.0,
        y: rect.y + rect.height / 2.0,
    }
}

/// Presses the tab, moves past the drag threshold, then to `to` and releases.
fn drag(driven: &mut Driven<Docked>, from: Point, to: Point) {
    let context: &mut Context = &mut driven.context;
    context.event(Event::pointer_moved(from));
    context.event(Event::pointer_down());
    context.event(Event::pointer_moved(Point {
        x: from.x + 20.0,
        y: from.y + 20.0,
    }));
    context.event(Event::pointer_moved(to));
    context.event(Event::pointer_up());
    driven.frame();
    driven.frame();
}

fn tab(driven: &Driven<Docked>, title: &str) -> Rect {
    labelled(&driven.context, Role::Tab, title)
}

fn group(layout: &DockLayout, panel: &str) -> Vec<String> {
    layout.group_of(panel).unwrap().to_vec()
}

/// Drops `x` just past the middle of the tab titled `after` ("" for the strip
/// start), on a layout with `ghost` where the tests put it.
fn drop_x_after(tabs: &[&str], after: &str, direction: Direction) -> (Vec<String>, DockAction) {
    let layout = DockLayout::new(DockNode::row(
        0.5,
        DockNode::tabs(tabs.iter().copied()),
        DockNode::tabs(["x"]),
    ));
    let mut driven = start(layout, direction);
    let x = center(tab(&driven, "X"));
    let rtl = direction == Direction::Rtl;
    let to = if after.is_empty() {
        // The edge of the first tab at the start of the strip.
        let declared = tabs.iter().find(|id| **id != "ghost").unwrap();
        let first = tab(&driven, &declared.to_uppercase());
        let edge = if rtl { first.x + first.width } else { first.x };
        Point {
            x: edge + if rtl { -2.0 } else { 2.0 },
            y: center(first).y,
        }
    } else {
        let tab = tab(&driven, &after.to_uppercase());
        let edge = if rtl { tab.x } else { tab.x + tab.width };
        Point {
            x: edge + if rtl { -2.0 } else { 2.0 },
            y: center(tab).y,
        }
    };
    // The strip must be where the point is.
    drag(&mut driven, x, to);
    let state = driven.state();
    assert_eq!(state.actions.len(), 1, "one action: {:?}", state.actions);
    (group(&state.layout, "a"), state.actions[0].clone())
}

#[test]
fn a_drop_after_the_last_declared_tab_counts_the_undeclared_tab_before_it() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let (layout, action) = drop_x_after(&["a", "ghost", "b"], "b", direction);
        assert_eq!(layout, ["a", "ghost", "b", "x"], "{direction:?}");
        assert_eq!(
            action,
            DockAction::Move {
                panel: "x".into(),
                target: DockTarget::Tab {
                    anchor: "a".into(),
                    index: 3
                },
            }
        );
    }
}

#[test]
fn a_drop_between_two_declared_tabs_goes_right_after_the_first() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let (layout, action) = drop_x_after(&["a", "ghost", "b"], "a", direction);
        assert_eq!(layout, ["a", "x", "ghost", "b"], "{direction:?}");
        assert_eq!(
            action,
            DockAction::Move {
                panel: "x".into(),
                target: DockTarget::Tab {
                    anchor: "a".into(),
                    index: 1
                },
            }
        );
    }
}

#[test]
fn a_drop_at_the_end_with_an_undeclared_tab_last_goes_right_after_the_last_declared_tab() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let (layout, _) = drop_x_after(&["a", "b", "ghost"], "b", direction);
        assert_eq!(layout, ["a", "b", "x", "ghost"], "{direction:?}");
    }
}

#[test]
fn a_drop_before_the_first_declared_tab_goes_to_the_start_even_after_an_undeclared_one() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let (layout, action) = drop_x_after(&["ghost", "a", "b"], "", direction);
        assert_eq!(layout, ["x", "ghost", "a", "b"], "{direction:?}");
        assert_eq!(
            action,
            DockAction::Move {
                panel: "x".into(),
                target: DockTarget::Tab {
                    anchor: "a".into(),
                    index: 0
                },
            }
        );
    }
}

#[test]
fn reordering_inside_a_group_with_an_undeclared_tab_moves_the_tab_past_the_one_it_was_dropped_after()
 {
    let layout = DockLayout::new(DockNode::row(
        0.5,
        DockNode::tabs(["a", "ghost", "b", "c"]),
        DockNode::tabs(["x"]),
    ));
    let mut driven = start(layout, Direction::Ltr);
    let a = center(tab(&driven, "A"));
    let b = tab(&driven, "B");
    drag(
        &mut driven,
        a,
        Point {
            x: b.x + b.width + 2.0,
            y: center(b).y,
        },
    );
    assert_eq!(
        group(&driven.state().layout, "b"),
        ["ghost", "b", "a", "c"],
        "a lands right after b"
    );
}

/// The group holding `a` beside the group holding `x`, and the drag of `x`'s
/// tab onto `a`'s group's indicator of `zone` (at the middle of the group).
fn drop_on_group_zone(direction: Direction, zone: DockZone) -> (DockLayout, DockAction) {
    let layout = DockLayout::new(DockNode::row(
        0.5,
        DockNode::tabs(["a", "b"]),
        DockNode::tabs(["x", "c"]),
    ));
    let mut driven = start(layout, direction);
    let x = center(tab(&driven, "X"));
    let group = group_bounds(&driven, "a");
    let middle = center(group);
    let (dx, dy) = match zone {
        DockZone::Left => (-36.0, 0.0),
        DockZone::Right => (36.0, 0.0),
        DockZone::Top => (0.0, -36.0),
        DockZone::Bottom => (0.0, 36.0),
        _ => (0.0, 0.0),
    };
    drag(
        &mut driven,
        x,
        Point {
            x: middle.x + dx,
            y: middle.y + dy,
        },
    );
    let state = driven.state();
    assert_eq!(state.actions.len(), 1);
    (state.layout.clone(), state.actions[0].clone())
}

/// The group (tab strip plus panel) showing `content:<panel>`.
fn group_bounds(driven: &Driven<Docked>, panel: &str) -> Rect {
    let context = &driven.context;
    let target = format!("content:{panel}");
    let mut stack = vec![context.root()];
    let mut label = None;
    while let Some(id) = stack.pop() {
        let node = context.node(id).unwrap();
        if node.semantics.label == target {
            label = Some(id);
            break;
        }
        stack.extend(node.children.iter().rev());
    }
    let mut id = label.expect("panel content is declared");
    for _ in 0..3 {
        id = context.node(id).unwrap().parent.unwrap();
    }
    context.node(id).unwrap().bounds
}

fn on_screen(driven: &mut Driven<Docked>, panel: &str) -> Rect {
    driven.frame();
    group_bounds(driven, panel)
}

/// Where the panel lands on screen, for each group zone the user can see: it
/// is on the side of the indicator it was dropped on, in either direction.
#[test]
fn a_panel_dropped_on_a_group_indicator_lands_on_the_side_the_indicator_is_on() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        for zone in [DockZone::Left, DockZone::Right] {
            let layout = DockLayout::new(DockNode::row(
                0.5,
                DockNode::tabs(["a", "b"]),
                DockNode::tabs(["x", "c"]),
            ));
            let mut driven = start(layout, direction);
            let x = center(tab(&driven, "X"));
            let middle = center(group_bounds(&driven, "a"));
            let dx = if zone == DockZone::Left { -36.0 } else { 36.0 };
            drag(
                &mut driven,
                x,
                Point {
                    x: middle.x + dx,
                    y: middle.y,
                },
            );
            assert!(
                shows(&driven.context, "content:x"),
                "{direction:?} {zone:?}"
            );
            let x = on_screen(&mut driven, "x");
            let a = on_screen(&mut driven, "a");
            assert!(
                (x.x < a.x) == (zone == DockZone::Left),
                "{direction:?} {zone:?}: x at {} a at {}",
                x.x,
                a.x
            );
        }
    }
}

#[test]
fn the_move_names_the_logical_side_that_is_the_physical_one_in_the_window_direction() {
    for (direction, drop, logical) in [
        (Direction::Ltr, DockZone::Left, DockZone::Left),
        (Direction::Ltr, DockZone::Right, DockZone::Right),
        (Direction::Rtl, DockZone::Left, DockZone::Right),
        (Direction::Rtl, DockZone::Right, DockZone::Left),
        (Direction::Rtl, DockZone::Top, DockZone::Top),
        (Direction::Rtl, DockZone::Bottom, DockZone::Bottom),
    ] {
        let (_, action) = drop_on_group_zone(direction, drop);
        assert_eq!(
            action,
            DockAction::Move {
                panel: "x".into(),
                target: DockTarget::Group {
                    anchor: "a".into(),
                    zone: logical
                },
            },
            "{direction:?} {drop:?}"
        );
    }
}

#[test]
fn a_panel_dropped_on_a_window_edge_indicator_lands_on_that_edge_in_either_direction() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        for zone in [DockZone::Left, DockZone::Right] {
            let layout = DockLayout::new(DockNode::row(
                0.5,
                DockNode::tabs(["a", "b"]),
                DockNode::tabs(["x", "c"]),
            ));
            let mut driven = start(layout, direction);
            let x = center(tab(&driven, "X"));
            let to = Point {
                x: if zone == DockZone::Left {
                    24.0
                } else {
                    ROOT.width - 24.0
                },
                y: ROOT.height / 2.0,
            };
            drag(&mut driven, x, to);
            let logical = match (direction, zone) {
                (Direction::Rtl, DockZone::Left) => DockZone::Right,
                (Direction::Rtl, DockZone::Right) => DockZone::Left,
                (_, zone) => zone,
            };
            assert_eq!(
                driven.state().actions,
                [DockAction::Move {
                    panel: "x".into(),
                    target: DockTarget::Edge {
                        area: DockArea::Main,
                        zone: logical
                    },
                }],
                "{direction:?} {zone:?}"
            );
            let x = on_screen(&mut driven, "x");
            let a = on_screen(&mut driven, "a");
            assert!(
                (x.x < a.x) == (zone == DockZone::Left),
                "{direction:?} {zone:?}"
            );
            // A quarter of the window, on the physical edge.
            assert!((x.width - ROOT.width / 4.0).abs() < 8.0, "{}", x.width);
            if zone == DockZone::Left {
                assert!(x.x.abs() < 0.5);
            } else {
                assert!((x.x + x.width - ROOT.width).abs() < 0.5);
            }
        }
    }
}

/// The highlighted area a release would dock into, while the drag is over an
/// indicator.
fn preview(driven: &Driven<Docked>) -> Option<Rect> {
    driven
        .context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            glassmere_scene::Primitive::Quad {
                rect,
                color: glassmere_scene::Color(_, _, _, 70),
                ..
            } => Some(*rect),
            _ => None,
        })
}

#[test]
fn the_preview_and_the_result_of_a_left_drop_are_on_the_same_side_in_both_directions() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let layout = DockLayout::new(DockNode::row(
            0.5,
            DockNode::tabs(["a", "b"]),
            DockNode::tabs(["x", "c"]),
        ));
        let mut driven = start(layout, direction);
        let x = center(tab(&driven, "X"));
        let group = group_bounds(&driven, "a");
        let middle = center(group);
        let context = &mut driven.context;
        context.event(Event::pointer_moved(x));
        context.event(Event::pointer_down());
        context.event(Event::pointer_moved(Point {
            x: middle.x - 36.0,
            y: middle.y,
        }));
        driven.frame();
        let shown = preview(&driven).expect("a preview while over the indicator");
        // The left half of the group the pointer is over.
        assert!((shown.x - group.x).abs() < 0.5, "{direction:?}: {shown:?}");
        assert!((shown.width - group.width / 2.0).abs() < 0.5);
        driven.context.event(Event::pointer_up());
        driven.frame();
        driven.frame();
        let landed = group_bounds(&driven, "x");
        assert!(landed.x < group_bounds(&driven, "a").x, "{direction:?}");
        assert!((landed.x - shown.x).abs() < 0.5, "{direction:?}");
    }
}

/// The panel menu's "Dock left" and "Dock right" put the panel on that side of
/// the window on screen, in either direction.
#[test]
fn the_panel_menu_docks_to_the_side_it_names_on_screen_in_both_directions() {
    use glassmere_core::Key;
    let key = |context: &mut Context, key: Key| {
        context.event(Event::KeyDown {
            key,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        context.event(Event::KeyUp(key));
    };
    for direction in [Direction::Ltr, Direction::Rtl] {
        // Without native windows the enabled items start with Float, then
        // Dock left and Dock right.
        for (downs, left) in [(1, true), (2, false)] {
            let layout = DockLayout::new(DockNode::row(
                0.5,
                DockNode::tabs(["a", "b"]),
                DockNode::tabs(["x", "c"]),
            ));
            let mut driven = start(layout, direction);
            let tab = center(tab(&driven, "X"));
            driven.context.event(Event::pointer_moved(tab));
            driven.context.event(Event::pointer_down());
            driven.context.event(Event::pointer_up());
            driven.frame();
            key(&mut driven.context, Key::ContextMenu);
            driven.frame();
            key(&mut driven.context, Key::Home);
            for _ in 0..downs {
                key(&mut driven.context, Key::ArrowDown);
            }
            key(&mut driven.context, Key::Enter);
            driven.frame();
            driven.frame();
            let (x, a) = (on_screen(&mut driven, "x"), on_screen(&mut driven, "a"));
            assert_eq!(
                x.x < a.x,
                left,
                "{direction:?} dock {}",
                if left { "left" } else { "right" }
            );
            let edge = if left { 0.0 } else { ROOT.width };
            let near = if left { x.x } else { x.x + x.width };
            assert!((near - edge).abs() < 0.5, "{direction:?}");
        }
    }
}

/// The tabs of a right-to-left strip run from the right, so a drop is counted
/// from the right too.
#[test]
fn a_drop_on_a_strip_counts_the_tabs_from_the_start_side_in_both_directions() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        for (after, expected) in [
            ("a", ["a", "x", "b", "c"]),
            ("b", ["a", "b", "x", "c"]),
            ("c", ["a", "b", "c", "x"]),
        ] {
            let (layout, _) = drop_x_after(&["a", "b", "c"], after, direction);
            assert_eq!(layout, expected, "{direction:?} after {after}");
        }
    }
}
