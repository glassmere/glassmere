mod support;

use glassmere_core::app::Action as Message;
use glassmere_core::{
    Axis, Button, Context, CustomWidget, DialogOptions, DockArea, DockFloat, DockLayout, DockNode,
    DockOptions, DockPanel, DockPlace, DockTabs, DockTarget, DockWindowId, DockZone, Event,
    ImageOptions, Key, Length, Modifiers, NodeId, NodeSnapshot, Role, Style, TOOLTIP_DELAY,
    TouchPhase, Ui, WidgetBuilder, WidgetInput,
};
use glassmere_scene::{Image, ImageFrame, Point, Primitive, Rect, Size};
use std::time::Duration;
use support::{Driven, act, key, labelled, on, shows};

const ROOT: Size = Size::new(800.0, 600.0);
/// For the tests of what a panel keeps: tall enough that its text area stays in
/// view in every group it is moved to. A scroll area does not paint what it
/// clips away, and those tests read what the area scrolled to from its lines.
const TALL: Size = Size::new(800.0, 2000.0);

fn workspace() -> DockLayout {
    DockLayout::new(DockNode::row(
        0.25,
        DockNode::tabs(["files"]),
        DockNode::column(
            0.7,
            DockNode::tabs(["editor", "preview"]),
            DockNode::tabs(["output"]),
        ),
    ))
}

#[cfg(target_pointer_width = "64")]
#[test]
fn a_new_window_past_the_largest_id_is_refused() {
    let mut layout = DockLayout::parse(
        "dock v1
main { tabs 0 \"a\" \"b\" }
window 18446744073709551615 300 300 { tabs 0 \"c\" }
",
    )
    .unwrap();
    let before = layout.clone();
    let target = DockTarget::Window {
        width: 400.0,
        height: 300.0,
    };
    assert!(!layout.move_panel("b", target));
    assert_eq!(layout, before);
}

fn group<'a>(layout: &'a DockLayout, panel: &str) -> Vec<&'a str> {
    layout
        .group_of(panel)
        .unwrap()
        .iter()
        .map(String::as_str)
        .collect()
}

#[test]
fn panels_move_between_groups_edges_floats_and_windows_and_empty_containers_collapse() {
    let mut layout = workspace();
    // Into another group.
    assert!(layout.move_panel(
        "preview",
        DockTarget::Group {
            anchor: "output".into(),
            zone: DockZone::Center,
        },
    ));
    assert_eq!(group(&layout, "output"), ["output", "preview"]);
    // Beside a group: the group becomes a split with the panel on that side.
    assert!(layout.move_panel(
        "preview",
        DockTarget::Group {
            anchor: "editor".into(),
            zone: DockZone::Right,
        },
    ));
    assert_eq!(group(&layout, "preview"), ["preview"]);
    assert_eq!(layout.groups_in(DockArea::Main).len(), 4);
    // Whole-edge dock wraps the root.
    assert!(layout.move_panel(
        "output",
        DockTarget::Edge {
            area: DockArea::Main,
            zone: DockZone::Bottom,
        },
    ));
    let Some(DockNode::Split { axis, fraction, .. }) = &layout.root else {
        panic!("root should be a split");
    };
    assert_eq!((*axis, *fraction), (Axis::Vertical, 0.75));
    // Float and detach; the emptied groups disappear.
    assert!(layout.move_panel(
        "files",
        DockTarget::Float {
            x: 10.0,
            y: 20.0,
            width: 300.0,
            height: 200.0,
        },
    ));
    assert_eq!(layout.place_of("files"), Some(DockPlace::Float(0)));
    assert!(layout.move_panel(
        "preview",
        DockTarget::Window {
            width: 640.0,
            height: 480.0,
        },
    ));
    assert_eq!(
        layout.place_of("preview"),
        Some(DockPlace::Window(DockWindowId(1)))
    );
    assert_eq!(layout.groups_in(DockArea::Main).len(), 3);
    // A floating group takes tabs but never splits.
    assert!(layout.move_panel(
        "editor",
        DockTarget::Group {
            anchor: "files".into(),
            zone: DockZone::Left,
        },
    ));
    assert_eq!(group(&layout, "files"), ["files", "editor"]);
    // Closing the last panel of a window forgets the window.
    assert!(layout.close("preview"));
    assert!(layout.windows.is_empty());
    assert_eq!(layout.panels(), ["output", "files", "editor"]);
}

#[test]
fn pointless_and_unknown_moves_change_nothing_and_tab_positions_follow_the_visible_strip() {
    let mut layout = workspace();
    let before = layout.clone();
    for target in [
        // Alone in its group: splitting beside itself or tabbing into itself.
        DockTarget::Group {
            anchor: "files".into(),
            zone: DockZone::Left,
        },
        DockTarget::Tab {
            anchor: "files".into(),
            index: 0,
        },
        DockTarget::Group {
            anchor: "ghost".into(),
            zone: DockZone::Center,
        },
        DockTarget::Edge {
            area: DockArea::Window(DockWindowId(9)),
            zone: DockZone::Left,
        },
    ] {
        assert!(!layout.move_panel("files", target.clone()), "{target:?}");
        assert_eq!(layout, before);
    }
    assert!(!layout.move_panel(
        "ghost",
        DockTarget::Window {
            width: 1.0,
            height: 1.0
        }
    ));
    // Same group, centre: nothing to do.
    assert!(!layout.move_panel(
        "preview",
        DockTarget::Group {
            anchor: "editor".into(),
            zone: DockZone::Center,
        },
    ));
    // Reorder within the strip: "before index 0" and "after the last tab".
    assert!(layout.move_panel(
        "preview",
        DockTarget::Tab {
            anchor: "editor".into(),
            index: 0,
        },
    ));
    assert_eq!(group(&layout, "editor"), ["preview", "editor"]);
    assert!(layout.move_panel(
        "preview",
        DockTarget::Tab {
            anchor: "preview".into(),
            index: 2,
        },
    ));
    assert_eq!(group(&layout, "editor"), ["editor", "preview"]);
    // Dropping a tab where it already is changes nothing.
    assert!(!layout.move_panel(
        "preview",
        DockTarget::Tab {
            anchor: "editor".into(),
            index: 2,
        },
    ));
    // Splitting a group with one of its own panels uses a group mate as the anchor.
    assert!(layout.move_panel(
        "editor",
        DockTarget::Group {
            anchor: "editor".into(),
            zone: DockZone::Left,
        },
    ));
    assert_eq!(group(&layout, "editor"), ["editor"]);
}

#[test]
fn show_redock_and_retain_keep_a_layout_usable() {
    let mut layout = workspace();
    layout.show("search");
    assert_eq!(group(&layout, "search"), ["files", "search"]);
    layout.show("editor");
    assert!(layout.move_panel(
        "output",
        DockTarget::Window {
            width: 500.0,
            height: 300.0
        }
    ));
    assert!(layout.move_panel(
        "preview",
        DockTarget::Edge {
            area: DockArea::Window(DockWindowId(1)),
            zone: DockZone::Right,
        },
    ));
    assert_eq!(layout.groups_in(DockArea::Window(DockWindowId(1))).len(), 2);
    assert!(layout.redock(DockWindowId(1)));
    assert!(layout.windows.is_empty());
    assert_eq!(layout.place_of("output"), Some(DockPlace::Main));
    layout.retain_panels(|id| id != "files" && id != "search" && id != "output");
    assert_eq!(layout.panels(), ["preview", "editor"]);
    let mut empty = DockLayout::default();
    empty.show("first");
    assert_eq!(empty.root, Some(DockNode::tabs(["first"])));
}

#[test]
fn the_text_format_round_trips_tolerates_damage_and_reports_lines() {
    let mut layout = workspace();
    layout.activate("preview");
    assert!(layout.move_panel(
        "files",
        DockTarget::Float {
            x: 12.5,
            y: 40.0,
            width: 320.0,
            height: 240.0,
        },
    ));
    assert!(layout.move_panel(
        "output",
        DockTarget::Window {
            width: 640.0,
            height: 480.0,
        },
    ));
    layout.show("a \"quoted\" \\ id");
    // The float and the window are in the layout, so the text has them to
    // round-trip.
    assert_eq!(layout.floating.len(), 1);
    assert_eq!(layout.windows.len(), 1);
    let text = layout.to_text();
    assert!(text.contains("float 12.5 40 320 240 {"), "{text}");
    assert!(text.contains("window 1 640 480 {"), "{text}");
    let parsed = DockLayout::parse(&text).unwrap();
    assert_eq!(parsed, layout);
    assert_eq!(parsed.place_of("files"), Some(DockPlace::Float(0)));
    assert_eq!(
        parsed.place_of("output"),
        Some(DockPlace::Window(DockWindowId(1)))
    );

    let repaired = DockLayout::parse(
        "dock v1 // comment\n\
         main {\n\
           split horizontal 7 {\n\
             tabs 9 \"a\" \"b\" \"a\"\n\
             tabs 0\n\
           }\n\
         }\n\
         window 4 10 10 { tabs 0 \"b\" \"c\" }\n",
    )
    .unwrap();
    // The empty group collapses the split, duplicates go, numbers are repaired.
    assert_eq!(
        repaired.root,
        Some(DockNode::Tabs(glassmere_core::DockTabs {
            panels: vec!["a".into(), "b".into()],
            active: 1,
        }))
    );
    assert_eq!(repaired.windows[0].root, DockNode::tabs(["c"]));
    assert_eq!(
        (repaired.windows[0].width, repaired.windows[0].height),
        (200.0, 150.0)
    );
    assert_eq!(
        DockLayout::parse("dock v1\nmain { }\n").unwrap(),
        DockLayout::default()
    );

    // `//` comments run to the end of the line, anywhere on it.
    assert_eq!(
        DockLayout::parse("dock v1 // header\n// alone\nmain { } // trailing\n").unwrap(),
        DockLayout::default()
    );

    for (text, line, message) in [
        // A single `/` is not a comment, and is reported rather than skipped.
        ("dock v1\nmain { } / oops", 2, "a comment starts with `//`"),
        ("dock v2", 1, "expected `v1`, found `v2`"),
        (
            "dock v1\nmain {\n  split sideways 0.5 { }\n}",
            3,
            "expected `horizontal` or `vertical`, found `sideways`",
        ),
        (
            "dock v1\nmain {\n  split vertical 0.5 {\n    tabs 0 \"a\"\n  }\n}",
            3,
            "a split needs two children",
        ),
        ("dock v1\nmain {\n  tabs 0 \"a", 3, "unclosed string"),
        (
            "dock v1\nfloat 1 2 nan 4 { tabs 0 \"a\" }",
            2,
            "invalid number `nan`",
        ),
        (
            "dock v1\nmain {",
            2,
            "expected `tabs` or `split`, found the end",
        ),
        ("dock v1\nmain { }\nmain { }", 3, "`main` appears twice"),
    ] {
        let error = DockLayout::parse(text).unwrap_err();
        assert_eq!(
            (error.line, error.message.as_str()),
            (line, message),
            "{text}"
        );
    }
}

/// `main { split { split { .. tabs "leaf" tabs "p0" } tabs "p1" } }` with
/// `levels` splits.
fn nested_splits(levels: usize) -> String {
    let mut text = String::from("dock v1\nmain {\n");
    text.push_str(&"split horizontal 0.5 {\n".repeat(levels));
    text.push_str("tabs 0 \"leaf\"\n");
    for level in 0..levels {
        text.push_str(&format!("tabs 0 \"p{level}\"\n}}\n"));
    }
    text.push_str("}\n");
    text
}

/// Parses on a thread with a 1 MiB stack, the smallest main thread of the
/// platforms; a stack overflow aborts the process and so fails the run.
fn parse_on_small_stack(text: String) -> Result<DockLayout, glassmere_core::DockLayoutError> {
    std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || DockLayout::parse(&text))
        .unwrap()
        .join()
        .unwrap()
}

#[test]
fn splits_nest_at_most_64_levels_deep_in_the_text_form() {
    let layout = parse_on_small_stack(nested_splits(64)).unwrap();
    assert_eq!(layout.panels().len(), 65);
    let error = parse_on_small_stack(nested_splits(65)).unwrap_err();
    assert_eq!(error.line, 67);
    assert_eq!(error.message, "splits are nested more than 64 levels deep");
}

#[test]
fn deeply_nested_splits_that_are_never_closed_are_an_error_not_an_overflow() {
    for levels in [1_000, 100_000] {
        let text = format!(
            "dock v1\nmain {{\n{}",
            "split horizontal 0.5 {\n".repeat(levels)
        );
        let error = parse_on_small_stack(text).unwrap_err();
        assert_eq!(error.message, "splits are nested more than 64 levels deep");
    }
}

#[test]
fn the_split_depth_limit_holds_in_window_blocks_and_siblings_do_not_add_up() {
    // Two sibling subtrees of 40 levels are 40 deep, not 80.
    let side = |levels: usize| {
        let mut text = "split horizontal 0.5 {\n".repeat(levels);
        text.push_str("tabs 0 \"x\"\n");
        text.push_str(&"tabs 0 \"y\"\n}\n".repeat(levels));
        text
    };
    let sibling = format!(
        "dock v1\nmain {{\nsplit vertical 0.5 {{\n{0}{0}}}\n}}\n",
        side(40)
    );
    assert!(parse_on_small_stack(sibling).is_ok());
    let window = |levels| format!("dock v1\nwindow 1 640 480 {{\n{}}}\n", side(levels));
    assert!(parse_on_small_stack(window(64)).is_ok());
    let error = parse_on_small_stack(window(65)).unwrap_err();
    assert_eq!(error.message, "splits are nested more than 64 levels deep");
}

#[cfg(feature = "serde")]
#[test]
fn layouts_implement_serde() {
    fn assert_serde<T: serde::Serialize + for<'a> serde::Deserialize<'a>>() {}
    assert_serde::<DockLayout>();
}

/// What the application owns: the layout and the native windows option.
struct Docked {
    layout: DockLayout,
    native: bool,
}

fn panels() -> Vec<DockPanel> {
    vec![
        DockPanel::pinned("files", "Files"),
        DockPanel::new("editor", "Editor"),
        DockPanel::new("preview", "Preview"),
        DockPanel::new("output", "Output"),
    ]
}

fn view(state: &Docked, ui: &mut Ui<'_, Message<Docked>>) {
    ui.keyed("dock", |ui| {
        ui.dock(
            &state.layout,
            &panels(),
            DockOptions {
                native_windows: state.native,
                ..DockOptions::default()
            },
            |action| {
                act(move |s: &mut Docked| {
                    s.layout.apply(action.clone());
                })
            },
            |ui, id| ui.label(format!("content:{id}")),
        );
    });
}

struct App {
    driven: Driven<Docked>,
}

impl App {
    fn start(native: bool) -> Self {
        let state = Docked {
            layout: workspace(),
            native,
        };
        Self {
            driven: Driven::new(ROOT, state, view),
        }
    }

    /// One batch; whether the layout changed in it.
    fn frame(&mut self) -> bool {
        let before = self.layout().clone();
        self.driven.frame();
        *self.layout() != before
    }

    fn layout(&self) -> &DockLayout {
        &self.driven.state().layout
    }

    fn context(&mut self) -> &mut Context {
        &mut self.driven.context
    }
}

fn center(rect: Rect) -> Point {
    Point {
        x: rect.x + rect.width / 2.0,
        y: rect.y + rect.height / 2.0,
    }
}

fn press(context: &mut Context, point: Point) {
    context.event(Event::pointer_moved(point));
    context.event(Event::pointer_down());
}

fn drag(context: &mut Context, from: Point, to: Point) {
    press(context, from);
    context.event(Event::pointer_moved(Point {
        x: from.x + 20.0,
        y: from.y + 20.0,
    }));
    context.event(Event::pointer_moved(to));
    context.event(Event::pointer_up());
}

/// The group (tab strip plus panel) showing `content:<panel>`.
fn group_bounds(context: &Context, panel: &str) -> Rect {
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
    // label -> tab panel -> tabs -> dock group
    let mut id = label.expect("panel content is declared");
    for _ in 0..3 {
        id = context.node(id).unwrap().parent.unwrap();
    }
    context.node(id).unwrap().bounds
}

#[test]
fn the_dock_declares_active_panels_switches_tabs_and_closes_them() {
    let mut app = App::start(false);
    for (text, shown) in [
        ("content:files", true),
        ("content:editor", true),
        ("content:output", true),
        ("content:preview", false),
    ] {
        assert_eq!(shows(app.context(), text), shown, "{text}");
    }
    // Groups fill the dock: files on the left quarter, output at the bottom.
    let files = group_bounds(app.context(), "files");
    let output = group_bounds(app.context(), "output");
    assert_eq!((files.x, files.y, files.height), (0.0, 0.0, 600.0));
    assert!((files.width - 200.0).abs() < 8.0);
    assert!((output.y + output.height - 600.0).abs() < 0.5 && output.x > files.width);

    let preview = center(labelled(app.context(), Role::Tab, "Preview"));
    press(app.context(), preview);
    app.context().event(Event::pointer_up());
    assert!(app.frame());
    assert!(shows(app.context(), "content:preview") && !shows(app.context(), "content:editor"));

    // Delete closes the focused closable tab and reports it.
    app.context().event(Event::KeyDown {
        key: Key::Delete,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    app.frame();
    app.frame();
    assert!(!app.layout().contains("preview"));
    assert!(shows(app.context(), "content:editor"));
}

/// The dividers of the dock's splits, the root split's first.
fn dividers(context: &Context) -> Vec<NodeId> {
    let mut found = Vec::new();
    let mut stack = vec![context.root()];
    while let Some(id) = stack.pop() {
        let node = context.node(id).unwrap();
        if node.semantics.role == Role::Splitter {
            found.push(id);
        }
        stack.extend(node.children.iter().rev());
    }
    found
}

/// The share of the split at `path` from the main root.
fn split_share(layout: &DockLayout, path: &[usize]) -> f32 {
    let mut node = layout.root.as_ref().unwrap();
    for &step in path {
        let DockNode::Split { first, second, .. } = node else {
            panic!("no split at {path:?}");
        };
        node = if step == 0 { first } else { second };
    }
    let DockNode::Split { fraction, .. } = node else {
        panic!("no split at {path:?}");
    };
    *fraction
}

#[test]
fn dragging_a_divider_stores_the_share_of_the_split_it_belongs_to_and_resizes_its_groups() {
    let mut app = App::start(false);
    let found = dividers(app.context());
    assert_eq!(found.len(), 2);
    let files = group_bounds(app.context(), "files");
    assert_eq!(split_share(app.layout(), &[]), 0.25);
    assert!((files.width - 200.0).abs() < 8.0, "{files:?}");

    // The root divider, 160 px to the right: files grow by as much.
    let from = center(app.context().node(found[0]).unwrap().bounds);
    drag(
        app.context(),
        from,
        Point {
            x: from.x + 160.0,
            y: from.y,
        },
    );
    assert!(app.frame());
    let share = split_share(app.layout(), &[]);
    assert!((share - 0.45).abs() < 0.01, "{share}");
    assert_eq!(split_share(app.layout(), &[1]), 0.7, "the other split");
    app.frame();
    let wider = group_bounds(app.context(), "files");
    assert!((wider.width - files.width - 160.0).abs() < 1.0, "{wider:?}");

    // The divider inside the second side, 100 px up: its share falls and the
    // root's stays.
    let output = group_bounds(app.context(), "output");
    let from = center(app.context().node(found[1]).unwrap().bounds);
    drag(
        app.context(),
        from,
        Point {
            x: from.x,
            y: from.y - 100.0,
        },
    );
    assert!(app.frame());
    assert_eq!(split_share(app.layout(), &[]), share);
    let lower = split_share(app.layout(), &[1]);
    assert!((lower - (0.7 - 100.0 / 600.0)).abs() < 0.01, "{lower}");
    app.frame();
    let taller = group_bounds(app.context(), "output");
    assert!(
        (taller.height - output.height - 100.0).abs() < 1.0,
        "{taller:?}"
    );

    // A split on the first side of the root is the one at path `[0]`.
    let layout = DockLayout::new(DockNode::row(
        0.5,
        DockNode::column(0.5, DockNode::tabs(["files"]), DockNode::tabs(["editor"])),
        DockNode::tabs(["output"]),
    ));
    let mut app = App {
        driven: Driven::new(
            ROOT,
            Docked {
                layout,
                native: false,
            },
            view,
        ),
    };
    let found = dividers(app.context());
    assert_eq!(found.len(), 2);
    // The nested divider comes first: it is in the first side, before the root's.
    let from = center(app.context().node(found[0]).unwrap().bounds);
    assert_eq!(
        app.context().node(found[0]).unwrap().orientation,
        Some(Axis::Vertical)
    );
    drag(
        app.context(),
        from,
        Point {
            x: from.x,
            y: from.y + 120.0,
        },
    );
    assert!(app.frame());
    assert_eq!(split_share(app.layout(), &[]), 0.5);
    let nested = split_share(app.layout(), &[0]);
    assert!((nested - 0.7).abs() < 0.01, "{nested}");
}

#[test]
fn dragging_a_tab_onto_indicators_strips_and_empty_space_docks_reorders_and_floats() {
    let mut app = App::start(false);
    let preview = center(labelled(app.context(), Role::Tab, "Preview"));
    let output = group_bounds(app.context(), "output");
    // Left compass indicator of the output group.
    let left = Point {
        x: output.x + output.width / 2.0 - 36.0,
        y: output.y + output.height / 2.0,
    };
    press(app.context(), preview);
    app.context().event(Event::pointer_moved(left));
    assert!(app.context().dock_dragging());
    app.frame();
    // The overlay shows the dragged title next to the pointer.
    assert!(shows(app.context(), "Preview"));
    app.context().event(Event::pointer_up());
    assert!(!app.context().dock_dragging());
    assert!(app.frame());
    let moved = group_bounds(app.context(), "preview");
    let output = group_bounds(app.context(), "output");
    assert!(moved.x < output.x && (moved.y - output.y).abs() < 0.5);

    // Escape cancels a drag.
    let editor = center(labelled(app.context(), Role::Tab, "Editor"));
    press(app.context(), editor);
    app.context().event(Event::pointer_moved(center(output)));
    app.context().event(Event::KeyDown {
        key: Key::Escape,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    app.context().event(Event::pointer_up());
    assert!(!app.frame());

    // Onto another strip, before its first tab.
    let output_tab = labelled(app.context(), Role::Tab, "Output");
    drag(
        app.context(),
        editor,
        Point {
            x: output_tab.x + 2.0,
            y: output_tab.y + output_tab.height / 2.0,
        },
    );
    app.frame();
    assert_eq!(group(app.layout(), "output"), ["editor", "output"]);

    // Over a group but on no indicator: the panel floats under the pointer.
    let editor = center(labelled(app.context(), Role::Tab, "Editor"));
    let files = group_bounds(app.context(), "files");
    drag(
        app.context(),
        editor,
        Point {
            x: files.x + 30.0,
            y: files.y + files.height - 40.0,
        },
    );
    app.frame();
    assert_eq!(app.layout().place_of("editor"), Some(DockPlace::Float(0)));
    app.frame();
    assert!(shows(app.context(), "content:editor"));

    // The whole dock's right edge indicator.
    let editor = center(labelled(app.context(), Role::Tab, "Editor"));
    drag(
        app.context(),
        editor,
        Point {
            x: 800.0 - 24.0,
            y: 300.0,
        },
    );
    app.frame();
    assert!(app.layout().floating.is_empty());
    app.frame();
    let editor = group_bounds(app.context(), "editor");
    assert_eq!((editor.y, editor.height), (0.0, 600.0));
    assert!((editor.x + editor.width - 800.0).abs() < 0.5 && (editor.width - 200.0).abs() < 8.0);
}

/// The drop indicators of the group under a tab are above floating groups:
/// they are drawn with an edge that sets them apart from a float's frame, and
/// the one under the pointer is the drop, also where a float is beneath it.
#[test]
fn a_group_s_drop_indicators_are_above_a_float_that_covers_them() {
    let mut app = App::start(false);
    app.driven.state_mut().layout.move_panel(
        "preview",
        DockTarget::Float {
            x: 400.0,
            y: 470.0,
            width: 300.0,
            height: 120.0,
        },
    );
    app.frame();
    app.frame();
    let output = group_bounds(app.context(), "output");
    let float = group_bounds(app.context(), "preview");
    // The middle of the output group, and its left indicator, are under the float.
    let left = Point {
        x: output.x + output.width / 2.0 - 36.0,
        y: output.y + output.height / 2.0,
    };
    assert!(float.contains(left), "{float:?} covers {left:?}");

    let editor = center(labelled(app.context(), Role::Tab, "Editor"));
    press(app.context(), editor);
    // Over the part of the output group the float leaves in view...
    app.context().event(Event::pointer_moved(Point {
        x: output.x + 20.0,
        y: left.y,
    }));
    // ...then onto its left indicator, over the float.
    app.context().event(Event::pointer_moved(left));
    app.frame();
    let border = app.context().theme().popup_border;
    let edged = app
        .context()
        .scene()
        .primitives
        .iter()
        .filter(|primitive| {
            matches!(primitive, Primitive::Quad { rect, color, .. }
                if *color == border && rect.width == 32.0 && rect.height == 32.0)
        })
        .count();
    // Four for the dock's edges, five for the output group's compass.
    assert_eq!(edged, 9, "each indicator has an edge");
    app.context().event(Event::pointer_up());
    app.frame();
    app.frame();
    assert_eq!(
        group(app.layout(), "preview"),
        ["preview"],
        "the float is left alone"
    );
    assert_eq!(app.layout().place_of("editor"), Some(DockPlace::Main));
    let editor = group_bounds(app.context(), "editor");
    let output = group_bounds(app.context(), "output");
    assert!(editor.x < output.x && (editor.y - output.y).abs() < 0.5);
}

#[test]
fn floating_groups_move_resize_by_pointer_and_keys_block_clicks_and_rise_to_the_front() {
    let mut app = App::start(false);
    for (panel, x) in [("preview", 100.0), ("output", 160.0)] {
        app.driven.state_mut().layout.move_panel(
            panel,
            DockTarget::Float {
                x,
                y: 100.0,
                width: 300.0,
                height: 200.0,
            },
        );
    }
    app.frame();
    let float = group_bounds(app.context(), "preview");
    assert!(float.x >= 100.0 && float.y >= 100.0 && float.width <= 300.0);

    // Pressing inside the back float raises it.
    press(app.context(), Point { x: 110.0, y: 250.0 });
    app.context().event(Event::pointer_up());
    app.frame();
    assert_eq!(app.layout().floating[1].tabs.panels, ["preview"]);
    // Its surface swallows the press instead of reaching the editor tab below.
    assert_eq!(app.layout().place_of("editor"), Some(DockPlace::Main));

    app.frame();
    let grip = center(labelled(app.context(), Role::Group, "Move floating panel"));
    press(app.context(), grip);
    app.context().event(Event::pointer_moved(Point {
        x: grip.x + 50.0,
        y: grip.y + 30.0,
    }));
    app.context().event(Event::pointer_up());
    app.frame();
    let moved = app.layout().floating.last().unwrap();
    assert_eq!((moved.x, moved.y), (150.0, 130.0));

    // The grip keeps focus: arrows nudge by ten pixels.
    key(app.context(), Key::ArrowLeft);
    app.frame();
    assert_eq!(app.layout().floating.last().unwrap().x, 140.0);

    // Resizing the back float (the first in tree order) stops at the minimum
    // size and brings it to the front.
    app.frame();
    assert_eq!(app.layout().floating[0].tabs.panels, ["output"]);
    let resize = center(labelled(
        app.context(),
        Role::Group,
        "Resize floating panel",
    ));
    press(app.context(), resize);
    app.context()
        .event(Event::pointer_moved(Point { x: 0.0, y: 0.0 }));
    app.context().event(Event::pointer_up());
    app.frame();
    let float = app.layout().floating.last().unwrap();
    assert_eq!(float.tabs.panels, ["output"]);
    assert_eq!((float.width, float.height), (160.0, 100.0));
}

/// Opens the focused tab's panel menu and activates the item `downs` enabled
/// entries below the first; arrow keys skip disabled items.
fn choose(app: &mut App, downs: usize) {
    key(app.context(), Key::ContextMenu);
    app.frame();
    key(app.context(), Key::Home);
    for _ in 0..downs {
        key(app.context(), Key::ArrowDown);
    }
    key(app.context(), Key::Enter);
    app.frame();
    app.frame();
}

/// Focuses the editor tab again: a moved tab is a new node.
fn refocus(app: &mut App) {
    let tab = center(labelled(app.context(), Role::Tab, "Editor"));
    press(app.context(), tab);
    app.context().event(Event::pointer_up());
    app.frame();
}

#[test]
fn the_panel_menu_docks_floats_and_detaches_panels_from_the_keyboard() {
    let mut app = App::start(true);
    let editor = center(labelled(app.context(), Role::Tab, "Editor"));
    press(app.context(), editor);
    app.context().event(Event::pointer_up());
    app.frame();

    // Float, new window, (main window: disabled), dock left, dock right.
    choose(&mut app, 3);
    let bounds = group_bounds(app.context(), "editor");
    assert!((bounds.x + bounds.width - 800.0).abs() < 0.5 && bounds.height == 600.0);

    refocus(&mut app);
    choose(&mut app, 0);
    assert_eq!(app.layout().place_of("editor"), Some(DockPlace::Float(0)));

    // Item 1: a new window is created, and the panel leaves the main dock.
    // "Float" is disabled for a lone floating panel, so the first enabled item
    // is "Move to new window".
    refocus(&mut app);
    key(app.context(), Key::ContextMenu);
    app.frame();
    key(app.context(), Key::Home);
    key(app.context(), Key::Enter);
    assert!(app.frame());
    assert_eq!(
        app.layout()
            .windows
            .iter()
            .map(|w| w.id)
            .collect::<Vec<_>>(),
        [DockWindowId(1)]
    );
    app.frame();
    assert!(!shows(app.context(), "content:editor"));
}

#[test]
fn right_click_on_a_tab_opens_its_menu_and_a_release_outside_the_window_detaches() {
    let mut app = App::start(true);
    let preview = center(labelled(app.context(), Role::Tab, "Preview"));
    app.context().event(Event::ContextMenu(preview));
    app.frame();
    // The right-clicked tab became active and the menu is open.
    assert!(shows(app.context(), "content:preview"));
    assert!(shows(app.context(), "Move to new window"));
    key(app.context(), Key::Escape);
    app.frame();

    let preview = center(labelled(app.context(), Role::Tab, "Preview"));
    drag(app.context(), preview, Point { x: 900.0, y: 300.0 });
    app.frame();
    assert_eq!(
        app.layout()
            .windows
            .iter()
            .map(|w| w.id)
            .collect::<Vec<_>>(),
        [DockWindowId(1)]
    );

    // Without native windows the same release changes nothing.
    let mut app = App::start(false);
    let preview = center(labelled(app.context(), Role::Tab, "Preview"));
    drag(app.context(), preview, Point { x: 900.0, y: 300.0 });
    assert!(!app.frame());
    assert_eq!(*app.layout(), workspace());
}

fn node_labelled(context: &Context, role: Role, label: &str) -> NodeId {
    let mut stack = vec![context.root()];
    while let Some(id) = stack.pop() {
        let node = context.node(id).unwrap();
        if node.semantics.role == role && node.semantics.label == label {
            return id;
        }
        stack.extend(node.children.iter().rev());
    }
    panic!("no {role:?} labelled {label}");
}

/// The panel menu button in the tab strip of `tab`.
fn menu_button(context: &Context, tab: NodeId) -> NodeId {
    let strip = context.node(tab).unwrap().parent.unwrap();
    *context
        .node(strip)
        .unwrap()
        .children
        .iter()
        .find(|id| context.node(**id).unwrap().semantics.label == "Panel options")
        .expect("the strip has a panel menu button")
}

/// What the winit host sends for Shift+F10: the menu key, with Shift held.
fn shift_f10(context: &mut Context) {
    context.event(Event::KeyDown {
        key: Key::ContextMenu,
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
        repeat: false,
    });
}

/// Focuses the tab by a click, so that no tooltip waits for it.
fn click_tab(app: &mut App, label: &str) -> NodeId {
    let point = center(labelled(app.context(), Role::Tab, label));
    press(app.context(), point);
    app.context().event(Event::pointer_up());
    app.frame();
    node_labelled(app.context(), Role::Tab, label)
}

/// Lets `delay` pass and declares, as the host does when a tooltip falls due.
fn wait(app: &mut App, delay: Duration) {
    let now = app.context().now();
    app.context().set_now(now + delay);
    app.frame();
}

#[test]
fn one_escape_closes_the_panel_menu_shift_f10_opened_on_a_tab_and_focus_stays_on_the_tab() {
    let mut app = App::start(true);
    let tab = click_tab(&mut app, "Editor");
    assert_eq!(app.context().focused(), Some(tab));

    shift_f10(app.context());
    app.frame();
    assert!(shows(app.context(), "Move to new window"));
    // The menu is what the user is looking at: its button's help stays away.
    wait(&mut app, TOOLTIP_DELAY * 2);
    assert!(!shows(app.context(), "Panel options"));

    assert!(app.context().event(Event::KeyDown {
        key: Key::Escape,
        modifiers: Modifiers::default(),
        repeat: false,
    }));
    app.frame();
    assert!(!shows(app.context(), "Move to new window"));
    assert_eq!(app.context().focused(), Some(tab));
    wait(&mut app, TOOLTIP_DELAY * 2);
    assert!(!shows(app.context(), "Panel options"));
}

#[test]
fn one_escape_closes_the_panel_menu_the_keyboard_opened_from_its_button() {
    let mut app = App::start(true);
    let tab = click_tab(&mut app, "Editor");
    let button = menu_button(app.context(), tab);
    let mut presses = 0;
    while app.context().focused() != Some(button) {
        assert!(presses < 20, "Tab never reaches the panel menu button");
        key(app.context(), Key::Tab);
        presses += 1;
    }
    app.frame();
    // Its help comes up after a pause, and Enter takes it away with the menu open.
    wait(&mut app, TOOLTIP_DELAY * 2);
    assert!(shows(app.context(), "Panel options"));
    key(app.context(), Key::Enter);
    app.frame();
    assert!(shows(app.context(), "Move to new window"));
    assert!(!shows(app.context(), "Panel options"));

    key(app.context(), Key::Escape);
    app.frame();
    assert!(!shows(app.context(), "Move to new window"));
    assert_eq!(app.context().focused(), Some(button));
}

#[test]
fn one_escape_closes_the_panel_menu_a_right_click_opened_on_a_tab() {
    let mut app = App::start(true);
    let tab = node_labelled(app.context(), Role::Tab, "Preview");
    let point = center(labelled(app.context(), Role::Tab, "Preview"));
    app.context().event(Event::pointer_moved(point));
    app.context().event(Event::ContextMenu(point));
    app.frame();
    assert!(shows(app.context(), "Move to new window"));

    key(app.context(), Key::Escape);
    app.frame();
    assert!(!shows(app.context(), "Move to new window"));
    assert_eq!(app.context().focused(), Some(tab));
    wait(&mut app, TOOLTIP_DELAY * 2);
    assert!(!shows(app.context(), "Panel options"));
}

#[test]
fn escape_gives_the_focus_to_the_tab_that_was_right_clicked_last() {
    let mut app = App::start(true);
    for label in ["Preview", "Editor"] {
        let point = center(labelled(app.context(), Role::Tab, label));
        app.context().event(Event::ContextMenu(point));
        app.frame();
        assert!(shows(app.context(), "Move to new window"));
    }
    key(app.context(), Key::Escape);
    app.frame();
    let tab = node_labelled(app.context(), Role::Tab, "Editor");
    assert_eq!(app.context().focused(), Some(tab));
}

mod detached {
    //! A detached window's dock is a second context: the app opens an OS
    //! window for it with `Effects::open_window` and closes it when the layout
    //! drops it, and `window_closed` is how a closed window comes back.
    use super::*;
    use glassmere_core::{WindowId, WindowRequest};
    use support::act_fx;

    const WINDOW: DockWindowId = DockWindowId(1);

    struct Detached {
        layout: DockLayout,
        window: Option<WindowId>,
    }

    fn open(app: &mut Driven<Detached>) -> WindowId {
        app.effects(|state, effects| {
            state.window = Some(effects.open_window(WindowRequest {
                title: "Docking (detached)".into(),
                size: Some(ROOT),
                modal_owner: None,
            }));
        });
        app.frame();
        app.state().window.expect("the window was opened")
    }

    fn start() -> (Driven<Detached>, WindowId) {
        let mut layout = workspace();
        layout.move_panel(
            "editor",
            DockTarget::Window {
                width: 640.0,
                height: 480.0,
            },
        );
        let state = Detached {
            layout,
            window: None,
        };
        let mut app = Driven::new(ROOT, state, |state, ui| {
            ui.keyed("dock", |ui| {
                ui.dock(
                    &state.layout,
                    &panels(),
                    DockOptions {
                        native_windows: true,
                        ..DockOptions::default()
                    },
                    |action| {
                        act(move |s: &mut Detached| {
                            s.layout.apply(action.clone());
                        })
                    },
                    |ui, id| ui.label(format!("content:{id}")),
                );
            });
        });
        app.set_window_view(|state, _, ui| {
            ui.keyed("dock", |ui| {
                ui.dock_window(
                    &state.layout,
                    WINDOW,
                    &panels(),
                    DockOptions {
                        native_windows: true,
                        ..DockOptions::default()
                    },
                    |action| {
                        // What changed the layout may have emptied the window.
                        act_fx(move |s: &mut Detached, effects| {
                            s.layout.apply(action.clone());
                            if s.layout.window(WINDOW).is_none()
                                && let Some(window) = s.window.take()
                            {
                                effects.close_window(window);
                            }
                        })
                    },
                    |ui, id| ui.label(format!("content:{id}")),
                );
            });
        });
        app.on_window_closed(|state, window, _| {
            if state.window == Some(window) {
                state.window = None;
                state.layout.redock(WINDOW);
            }
        });
        let window = open(&mut app);
        (app, window)
    }

    #[test]
    fn a_window_panel_menu_docks_it_back_into_the_main_window() {
        let (mut app, id) = start();
        assert!(shows(&app.window(id).context, "content:editor"));
        assert!(!shows(&app.context, "content:editor"));

        // Alone in its window, the panel's first enabled item is "Move to main window".
        let tab = center(labelled(&app.window(id).context, Role::Tab, "Editor"));
        press(&mut app.window(id).context, tab);
        app.window(id).context.event(Event::pointer_up());
        app.frame();
        key(&mut app.window(id).context, Key::ContextMenu);
        app.frame();
        key(&mut app.window(id).context, Key::Home);
        key(&mut app.window(id).context, Key::Enter);
        app.frame();
        let state = app.state();
        assert!(state.layout.windows.is_empty());
        assert_eq!(state.layout.place_of("editor"), Some(DockPlace::Main));
        assert!(app.window_ids().is_empty(), "the app closed the window");
        app.frame();
        assert!(shows(&app.context, "content:editor"));
    }

    #[test]
    fn closing_the_window_returns_its_panels_to_the_main_window() {
        let (mut app, id) = start();
        assert!(!app.state().layout.windows.is_empty());
        app.close_window_from_outside(id);
        app.frame();
        assert!(app.window_ids().is_empty());
        assert!(app.state().layout.windows.is_empty());
        assert_eq!(app.state().layout.place_of("editor"), Some(DockPlace::Main));
        assert!(
            shows(&app.context, "content:editor"),
            "the main dock shows it"
        );
    }

    #[test]
    fn the_app_closing_a_window_is_not_a_window_closed_call() {
        let (mut app, id) = start();
        app.effects(move |_, effects| effects.close_window(id));
        app.frame();
        assert!(app.window_ids().is_empty());
        // `window_closed` did not run, so the panel is still detached.
        assert_eq!(app.state().layout.windows.len(), 1);
    }
}

/// A dock of one group with more tabs than fit its strip.
fn crowded() -> Driven<DockLayout> {
    let ids: Vec<String> = (0..30).map(|n| format!("panel-{n}")).collect();
    Driven::new(ROOT, DockLayout::new(DockNode::tabs(ids)), |layout, ui| {
        let panels: Vec<DockPanel> = (0..30)
            .map(|n| DockPanel::new(format!("panel-{n}"), format!("Panel {n}")))
            .collect();
        ui.keyed("dock", |ui| {
            ui.dock(
                layout,
                &panels,
                DockOptions::default(),
                |action| {
                    act(move |layout: &mut DockLayout| {
                        layout.apply(action.clone());
                    })
                },
                |ui, id| ui.label(format!("content:{id}")),
            );
        });
    })
}

const STRIP: [&str; 4] = ["dock", "$group", "$tabs", "$strip"];

fn in_strip(context: &Context, key: &str) -> Rect {
    let path: Vec<&str> = STRIP.iter().copied().chain([key]).collect();
    context.node(context.find(&path).unwrap()).unwrap().bounds
}

fn clip_in_strip(context: &Context, key: &str) -> Rect {
    let path: Vec<&str> = STRIP.iter().copied().chain([key]).collect();
    context.node(context.find(&path).unwrap()).unwrap().clip
}

/// What the first frame of a crowded strip lays out and paints: its menu at
/// the end, and its tabs cut where the scroll button starts.
fn assert_the_strip_is_cut_at_its_scroll_button(app: &Driven<DockLayout>, strip: Rect) {
    let end = strip.x + strip.width;
    // The menu sits at the end of the strip, and the tabs stop where it starts.
    let menu = in_strip(&app.context, "$menu");
    assert!((menu.x + menu.width - end).abs() < 0.5, "{menu:?}");
    assert_eq!(in_strip(&app.context, "0").x, strip.x);
    let last = in_strip(&app.context, "29");
    assert!(last.x > end, "the last tab is past the edge: {last:?}");
    assert_eq!(clip_in_strip(&app.context, "29").width, 0.0);
    let cut = app
        .context
        .node(app.context.find(&STRIP).unwrap())
        .unwrap()
        .children
        .into_iter()
        .map(|id| app.context.node(id).unwrap())
        .filter(|node| node.semantics.role == Role::Tab && node.clip.width > 0.0)
        .map(|node| node.clip.x + node.clip.width)
        .fold(0.0_f32, f32::max);
    // The scroll button fills the end of the area the menu leaves, and the
    // tabs are cut where it starts: nothing of one is drawn under it.
    let button = in_strip(&app.context, "$scroll-end");
    assert!(
        (button.x + button.width - menu.x).abs() < 0.001,
        "{button:?} {menu:?}"
    );
    assert!(
        cut <= button.x + 0.001,
        "tabs are drawn under the button: {cut}"
    );
    // That holds for what is painted: a tab the button covers in part is cut
    // there, and one past it is not drawn.
    let primitives = &app.context.scene().primitives;
    let straddling = app
        .context
        .node(app.context.find(&STRIP).unwrap())
        .unwrap()
        .children
        .into_iter()
        .map(|id| app.context.node(id).unwrap())
        .find(|node| {
            node.semantics.role != Role::Button
                && node.bounds.x < button.x
                && node.bounds.x + node.bounds.width > button.x + 0.5
        })
        .expect("a tab or its close button under the button");
    assert!(
        primitives.iter().any(
            |primitive| matches!(primitive, Primitive::PushClip(rect) if *rect == straddling.clip)
        ),
        "{:?} is not cut at the button",
        straddling.semantics.label
    );
    let texts: Vec<&str> = primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::StyledText { text, .. } | Primitive::Text { text, .. } => {
                Some(text.as_str())
            }
            _ => None,
        })
        .collect();
    assert!(
        texts.contains(&"Panel 0") && !texts.contains(&"Panel 29"),
        "{texts:?}"
    );
}

#[test]
fn a_tab_strip_with_more_tabs_than_fit_scrolls_and_keeps_its_menu_in_place() {
    let mut app = crowded();
    let strip = app
        .context
        .node(app.context.find(&STRIP).unwrap())
        .unwrap()
        .bounds;
    assert_the_strip_is_cut_at_its_scroll_button(&app, strip);
    let menu = in_strip(&app.context, "$menu");

    // A wheel turned over the strip moves the tabs, not the menu.
    app.context.event(Event::pointer_moved(center(strip)));
    app.context.event(Event::scroll(0.0, 120.0));
    app.frame();
    assert_eq!(in_strip(&app.context, "0").x, strip.x - 120.0);
    assert_eq!(in_strip(&app.context, "$menu"), menu);
    assert_eq!(clip_in_strip(&app.context, "0").width, 0.0);

    // Choosing a panel that is out of sight brings its tab in, whole and
    // with its close button, beside the menu.
    app.state_mut()
        .apply(glassmere_core::DockAction::Select("panel-29".into()));
    app.frame();
    let last = in_strip(&app.context, "29");
    let close = in_strip(&app.context, "$close-29");
    assert!(last.x >= strip.x && close.x + close.width <= menu.x + 0.5);
    let shown = clip_in_strip(&app.context, "$close-29");
    assert!((shown.width - close.width).abs() < 0.01, "{shown:?}");
    // The range ends a gap further on, and the wheel stops there.
    for _ in 0..2 {
        app.context.event(Event::scroll(0.0, 500.0));
        app.frame();
    }
    let end_of_range = in_strip(&app.context, "29");
    assert!(last.x - end_of_range.x <= 4.5, "{end_of_range:?}");
    app.context.event(Event::scroll(0.0, 500.0));
    app.frame();
    assert_eq!(in_strip(&app.context, "29"), end_of_range);

    // The keyboard walks back to the first tab and the strip follows.
    let tab = app
        .context
        .find(&["dock", "$group", "$tabs", "$strip", "29"])
        .unwrap();
    app.context.action(tab, glassmere_core::Action::Focus);
    app.context.event(Event::KeyDown {
        key: Key::Home,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    app.frame();
    assert_eq!(app.state().group_of("panel-0").unwrap().len(), 30);
    assert_eq!(in_strip(&app.context, "0").x, strip.x);
    assert_eq!(in_strip(&app.context, "$menu"), menu);
}

#[test]
fn a_dock_group_strip_has_scroll_buttons_beside_its_menu_that_leave_the_layout_alone() {
    let mut app = crowded();
    let strip = app
        .context
        .node(app.context.find(&STRIP).unwrap())
        .unwrap()
        .bounds;
    let menu = in_strip(&app.context, "$menu");
    let shown = |app: &Driven<DockLayout>, key: &str| clip_in_strip(&app.context, key).width > 0.0;
    let gradients = |app: &Driven<DockLayout>| {
        app.context
            .scene()
            .primitives
            .iter()
            .filter(|primitive| matches!(primitive, Primitive::Gradient { .. }))
            .count()
    };

    // Tabs are hidden past the end, so that button shows, next to the menu
    // rather than over it.
    assert!(!shown(&app, "$scroll-start") && shown(&app, "$scroll-end"));
    assert_eq!(gradients(&app), 1);
    let end = in_strip(&app.context, "$scroll-end");
    assert!((end.x + end.width - menu.x).abs() < 0.5, "{end:?} {menu:?}");
    let path: Vec<&str> = STRIP.iter().copied().chain(["$scroll-end"]).collect();
    let named = app.context.node(app.context.find(&path).unwrap()).unwrap();
    assert_eq!(named.semantics.label, "Show later tabs");
    assert_eq!(named.semantics.role, Role::Button);
    let layout = app.state().clone();
    let before = in_strip(&app.context, "0").x;

    // A click moves the tabs and nothing else: no panel is chosen, none
    // moves, and the menu stays where it was.
    let point = center(end);
    press(&mut app.context, point);
    app.context.event(Event::pointer_up());
    app.frame();
    assert!(in_strip(&app.context, "0").x < before);
    assert_eq!(*app.state(), layout);
    assert_eq!(in_strip(&app.context, "$menu"), menu);
    assert!(shown(&app, "$scroll-start"));
    assert_eq!(gradients(&app), 2);
    assert!(
        !app.context.snapshots().iter().any(|node| node.is_popup),
        "no menu opened"
    );
    let start = in_strip(&app.context, "$scroll-start");
    assert!((start.x - strip.x).abs() < 0.5, "{start:?}");
}

#[test]
fn a_tab_strip_whose_tabs_fit_does_not_scroll() {
    let mut app = App::start(false);
    app.frame();
    let path = ["dock", "$split", "$first", "$group", "$tabs", "$strip"];
    let strip = app.context().find(&path).unwrap();
    let before = app.context().node(strip).unwrap().bounds;
    let context = app.context();
    context.event(Event::pointer_moved(center(before)));
    context.event(Event::scroll(0.0, 120.0));
    app.frame();
    let first = app.context().node(strip).unwrap().children[0];
    assert_eq!(app.context().node(first).unwrap().bounds.x, before.x);
}

#[test]
fn a_tab_brought_into_view_on_the_first_frame_leaves_the_window_drawn() {
    // The left group is too narrow for its first tab and the close button,
    // so the strip scrolls as it is first laid out.
    let layout = DockLayout::new(DockNode::row(
        0.14,
        DockNode::tabs(["files", "search"]),
        DockNode::tabs(["editor"]),
    ));
    let app = Driven::new(ROOT, layout, |layout, ui| {
        let panels = [
            DockPanel::new("files", "Files"),
            DockPanel::new("search", "Search"),
            DockPanel::new("editor", "Editor"),
        ];
        ui.keyed("dock", |ui| {
            ui.dock(
                layout,
                &panels,
                DockOptions::default(),
                |action| {
                    act(move |layout: &mut DockLayout| {
                        layout.apply(action.clone());
                    })
                },
                |ui, id| ui.label(format!("content:{id}")),
            );
        });
    });
    let group = app
        .context
        .find(&["dock", "$split", "$first", "$group"])
        .unwrap();
    let group = app.context.node(group).unwrap();
    assert_eq!(group.clip, group.bounds);
    // The case the test is for: the strip is wider than its group, so it has
    // a button to scroll it on.
    let buttons: Vec<_> = app
        .context
        .snapshots()
        .into_iter()
        .filter(|node| {
            ["Show later tabs", "Show earlier tabs"].contains(&node.semantics.label.as_str())
                && node.clip.width > 0.5
        })
        .collect();
    assert!(!buttons.is_empty(), "the strip does not overflow");
}

/// The docking example's panels, in a dock that shows `layout`.
fn example_dock(size: Size, layout: DockLayout) -> Driven<DockLayout> {
    Driven::new(size, layout, |layout, ui| {
        let panels = [
            DockPanel::pinned("editor", "Editor"),
            DockPanel::new("files", "Files"),
            DockPanel::new("search", "Search"),
            DockPanel::new("outline", "Outline"),
            DockPanel::new("history", "History"),
            DockPanel::new("tasks", "Tasks"),
            DockPanel::new("preview", "Preview"),
            DockPanel::new("output", "Output"),
            DockPanel::new("problems", "Problems"),
            DockPanel::new("inspector", "Inspector"),
        ];
        ui.keyed("dock", |ui| {
            ui.dock(
                layout,
                &panels,
                DockOptions::default(),
                |action| {
                    act(move |layout: &mut DockLayout| {
                        layout.apply(action.clone());
                    })
                },
                |ui, id| ui.label(format!("content:{id}")),
            );
        });
    })
}

/// The docking example's layout, its left group's tabs in the given order,
/// with `selected` chosen in it and Problems in the bottom group.
fn example_layout(left: [&str; 5], selected: &str) -> DockLayout {
    let mut layout = DockLayout::new(DockNode::row(
        0.22,
        DockNode::tabs(left),
        DockNode::row(
            0.72,
            DockNode::column(
                0.7,
                DockNode::tabs(["editor", "preview"]),
                DockNode::tabs(["output", "problems"]),
            ),
            DockNode::tabs(["inspector"]),
        ),
    ));
    assert!(layout.activate(selected) && layout.activate("problems"));
    layout
}

const LEFT: [&str; 5] = ["files", "search", "outline", "history", "tasks"];

/// In every tab strip, the selected tab shows at least in part, and nothing
/// of a tab or a close button is drawn under a scroll button.
fn assert_strips_show_their_selected_tab(context: &Context) {
    let snapshots = context.snapshots();
    for strip in snapshots
        .iter()
        .filter(|node| node.semantics.role == Role::TabList)
    {
        let children: Vec<_> = strip
            .children
            .iter()
            .map(|id| context.node(*id).unwrap())
            .collect();
        let drawn =
            |node: &&glassmere_core::NodeSnapshot| node.clip.width > 0.5 && node.clip.height > 0.5;
        let selected = children
            .iter()
            .find(|node| node.semantics.role == Role::Tab && node.selected == Some(true))
            .unwrap();
        assert!(
            drawn(&selected),
            "{:?} is out of sight: {:?} in {:?}",
            selected.semantics.label,
            selected.bounds,
            strip.bounds
        );
        let arrows = children.iter().filter(|node| {
            drawn(node)
                && matches!(
                    node.semantics.label.as_str(),
                    "Show earlier tabs" | "Show later tabs"
                )
        });
        for arrow in arrows {
            for other in children.iter().filter(drawn) {
                if other.id == arrow.id || other.semantics.label == "Panel options" {
                    continue;
                }
                let (left, right) = (other.clip.x, other.clip.x + other.clip.width);
                assert!(
                    right <= arrow.bounds.x + 0.001
                        || left >= arrow.bounds.x + arrow.bounds.width - 0.001,
                    "{:?} is drawn under {:?}: {:?} over {:?}",
                    other.semantics.label,
                    arrow.semantics.label,
                    other.clip,
                    arrow.bounds
                );
            }
        }
    }
}

#[test]
fn a_loaded_layout_shows_the_selected_tab_of_every_strip() {
    for size in [Size::new(1100.0, 760.0), Size::new(600.0, 450.0)] {
        let app = example_dock(size, example_layout(LEFT, "tasks"));
        assert_strips_show_their_selected_tab(&app.context);
    }
}

#[test]
fn a_strip_that_narrows_keeps_its_selected_tab_in_sight() {
    let mut app = example_dock(Size::new(1600.0, 760.0), example_layout(LEFT, "tasks"));
    assert_strips_show_their_selected_tab(&app.context);
    for width in [1100.0, 800.0, 600.0, 450.0, 300.0] {
        app.size = Size::new(width, 450.0);
        app.frame();
        assert_strips_show_their_selected_tab(&app.context);
    }
    // And the first tab, once selected, when the window narrows again.
    app.state_mut().activate("files");
    app.size = Size::new(1600.0, 760.0);
    app.frame();
    app.size = Size::new(600.0, 450.0);
    app.frame();
    assert_strips_show_their_selected_tab(&app.context);
}

#[test]
fn replacing_the_layout_shows_the_selected_tab_where_it_now_is() {
    let mut app = example_dock(Size::new(1100.0, 760.0), example_layout(LEFT, "tasks"));
    assert_strips_show_their_selected_tab(&app.context);
    // The strip is scrolled back to its start by hand.
    let path = ["dock", "$split", "$first", "$group", "$tabs", "$strip"];
    let bounds = app
        .context
        .node(app.context.find(&path).unwrap())
        .unwrap()
        .bounds;
    app.context.event(Event::pointer_moved(center(bounds)));
    app.context.event(Event::scroll(0.0, -10_000.0));
    app.frame();
    // A layout comes in whose selected tab is at the same place in the
    // strip, but is another panel, past the strip's end.
    *app.state_mut() = example_layout(
        ["files", "search", "outline", "tasks", "history"],
        "history",
    );
    app.frame();
    assert_strips_show_their_selected_tab(&app.context);
}

#[test]
fn the_later_tabs_button_scrolls_a_strip_narrower_than_its_selected_tab() {
    for width in [600.0, 700.0] {
        let mut app = example_dock(Size::new(width, 450.0), example_layout(LEFT, "files"));
        let strips: Vec<_> = app
            .context
            .snapshots()
            .into_iter()
            .filter(|node| node.semantics.role == Role::TabList)
            .map(|node| node.id)
            .collect();
        assert!(!strips.is_empty(), "{width}: no tab strip");
        // How often each button was pressed, over every strip.
        let mut pressed = [0, 0];
        for strip in strips {
            let first_x = |app: &Driven<DockLayout>| {
                let first = app.context.node(strip).unwrap().children[0];
                app.context.node(first).unwrap().bounds.x
            };
            let button = |app: &Driven<DockLayout>, label: &str| {
                app.context
                    .node(strip)
                    .unwrap()
                    .children
                    .into_iter()
                    .map(|id| app.context.node(id).unwrap())
                    .find(|node| node.semantics.label == label && node.clip.width > 0.5)
                    .map(|node| node.bounds)
            };
            // Each press moves the tabs on, and they stay moved, until that
            // end of the strip, where the button goes away; then back.
            for (which, (label, sign)) in [("Show later tabs", -1.0), ("Show earlier tabs", 1.0)]
                .into_iter()
                .enumerate()
            {
                let mut presses = 0;
                while let Some(at) = button(&app, label) {
                    let before = first_x(&app);
                    press(&mut app.context, center(at));
                    app.context.event(Event::pointer_up());
                    app.frame();
                    let after = first_x(&app);
                    app.frame();
                    assert!(
                        (after - before) * sign > 0.0,
                        "{width} {label}: did nothing"
                    );
                    assert_eq!(first_x(&app), after, "{width}: the strip moved back");
                    presses += 1;
                    assert!(presses < 20, "{width} {label}: never goes away");
                }
                pressed[which] += presses;
            }
        }
        // A strip narrower than its selected tab has both buttons in turn.
        assert!(pressed[0] > 0, "{width}: no strip offered later tabs");
        assert!(pressed[1] > 0, "{width}: no strip offered earlier tabs");
    }
}

#[test]
fn a_selected_tab_wider_than_its_strip_shows_from_its_start() {
    for selected in ["outline", "files", "tasks"] {
        let mut app = example_dock(Size::new(1100.0, 760.0), example_layout(LEFT, selected));
        app.size = Size::new(600.0, 450.0);
        app.frame();
        assert_strips_show_their_selected_tab(&app.context);
        let tab = app
            .context
            .snapshots()
            .into_iter()
            .find(|node| node.semantics.role == Role::Tab && node.selected == Some(true))
            .unwrap();
        // Its label shows from its first character: nothing of its start is
        // cut by the strip's edge or a scroll button.
        assert!(
            tab.clip.width > 0.5 && (tab.clip.x - tab.bounds.x).abs() < 0.5,
            "{selected}: {:?} shown of {:?}",
            tab.clip,
            tab.bounds
        );
    }
}

mod retained {
    //! What a panel keeps while the dock is rearranged around it, or while its
    //! tab is not the selected one: its content is the same nodes before and
    //! after, so focus, scroll offsets and the undo history of an editor
    //! carry over.
    use super::*;
    use glassmere_core::{
        Action, CodeEditorOptions, Command, DockAction, EditorCommand, Length, NodeId, Shortcut,
        Style, TextDocument,
    };
    use glassmere_core::{TextEdit, TextInput, TextOp};
    use std::cell::Cell;
    use support::on;

    struct Retained {
        layout: DockLayout,
        notes: String,
        source: TextDocument,
        /// How many times the view declared the editor panel.
        declared: Cell<u32>,
        /// How many times the panel's own command ran.
        saved: u32,
    }

    fn view(state: &Retained, ui: &mut Ui<'_, Message<Retained>>) {
        ui.keyed("dock", |ui| {
            ui.dock(
                &state.layout,
                &panels(),
                DockOptions::default(),
                |action| {
                    act(move |s: &mut Retained| {
                        s.layout.apply(action.clone());
                    })
                },
                |ui, id| {
                    if id != "editor" {
                        ui.label(format!("content:{id}"));
                        return;
                    }
                    state.declared.set(state.declared.get() + 1);
                    ui.column(Style::default().gap(4.0), |ui| {
                        ui.command_button(
                            &Command::with_id("editor.save", "Save", Some(Shortcut::primary('s'))),
                            act(|s: &mut Retained| s.saved += 1),
                        );
                        ui.scroll(
                            Style::default().height(Length::Px(40.0)).shrink(0.0),
                            |ui| {
                                for row in 0..30 {
                                    ui.label(format!("row {row}"));
                                }
                            },
                        );
                        ui.text_input(
                            TextInput::new("Notes"),
                            &state.notes,
                            on(|s: &mut Retained, text: String| s.notes = text),
                        );
                        ui.code_editor(
                            &state.source,
                            CodeEditorOptions {
                                label: "Source".into(),
                                style: Style::default()
                                    .width(Length::Percent(1.0))
                                    .height(Length::Px(80.0))
                                    .padding(8.0),
                                line_numbers: false,
                                ..CodeEditorOptions::default()
                            },
                            on(|s: &mut Retained, op: TextOp| s.source.apply(op)),
                        );
                    });
                },
            );
        });
    }

    /// The nodes of the editor panel, found by what they are.
    #[derive(Debug, PartialEq)]
    struct Content {
        scroll: NodeId,
        input: NodeId,
        area: NodeId,
    }

    fn find(context: &Context, role: Role) -> NodeId {
        locate(context, role).unwrap_or_else(|| panic!("no {role:?}"))
    }

    fn locate(context: &Context, role: Role) -> Option<NodeId> {
        let mut stack = vec![context.root()];
        while let Some(id) = stack.pop() {
            let node = context.node(id).unwrap();
            if node.semantics.role == role {
                return Some(id);
            }
            stack.extend(node.children.iter().rev());
        }
        None
    }

    fn content(context: &Context) -> Content {
        Content {
            scroll: find(context, Role::ScrollView),
            input: find(context, Role::TextInput),
            area: find(context, Role::MultilineTextInput),
        }
    }

    /// The first line the text area declares, and where it is drawn from the
    /// area's own top edge: what the area scrolled to.
    fn top_line(context: &Context) -> (String, f32) {
        let area = context.node(content(context).area).unwrap().bounds;
        context
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::RichText { rect, spans, .. } => {
                    let text: String = spans.iter().map(|span| span.text.as_str()).collect();
                    Some((text, rect.y - area.y))
                }
                _ => None,
            })
            .expect("the text area draws lines")
    }

    fn scrolled(context: &Context, id: NodeId) -> f32 {
        context.node(id).unwrap().scroll.unwrap().offset
    }

    fn edit(app: &mut Driven<Retained>, edit: TextEdit) {
        app.context.event(Event::Text(edit));
        app.frame();
    }

    fn retained(layout: DockLayout) -> Retained {
        let source: String = (0..60).map(|line| format!("line {line}\n")).collect();
        Retained {
            layout,
            notes: String::new(),
            source: TextDocument::from_text(&source),
            declared: Cell::new(0),
            saved: 0,
        }
    }

    /// What the panel has: the editor scrolled, a field with two edits and
    /// the keyboard in it.
    fn start() -> (Driven<Retained>, Content) {
        let mut app = Driven::new(TALL, retained(workspace()), view);
        app.frame();
        let nodes = content(&app.context);
        for id in [nodes.scroll, nodes.area] {
            let bounds = app.context.node(id).unwrap().bounds;
            app.context.event(Event::pointer_moved(center(bounds)));
            app.context.event(Event::scroll(0.0, 60.0));
            app.frame();
        }
        assert!(scrolled(&app.context, nodes.scroll) > 0.0);
        assert_ne!(top_line(&app.context).0.trim_end(), "line 0");
        app.context.action(nodes.input, Action::Focus);
        edit(&mut app, TextEdit::Insert("one".into()));
        edit(&mut app, TextEdit::Insert("two".into()));
        assert_eq!(app.state().notes, "onetwo");
        (app, nodes)
    }

    /// Applies each change to the layout and checks, after every one, that
    /// the panel is the node it was and still has what the user gave it.
    fn survives(changes: &[&dyn Fn(&mut DockLayout)]) {
        let (mut app, nodes) = start();
        let offset = scrolled(&app.context, nodes.scroll);
        let line = top_line(&app.context);
        // The nodes the panel hangs from: they change when it is re-parented.
        let hung = |app: &Driven<Retained>| {
            let mut chain = Vec::new();
            let mut next = Some(nodes.scroll);
            while let Some(id) = next {
                chain.push(id);
                next = app.context.node(id).and_then(|node| node.parent);
            }
            chain
        };
        let mut at = hung(&app);
        for (n, change) in changes.iter().enumerate() {
            change(&mut app.state_mut().layout);
            app.frame();
            app.frame();
            assert_eq!(content(&app.context), nodes, "change {n}");
            let now = hung(&app);
            assert_ne!(now, at, "change {n} re-parents the panel");
            at = now;
            assert_eq!(scrolled(&app.context, nodes.scroll), offset, "change {n}");
            let now = top_line(&app.context);
            assert_eq!(now.0, line.0, "change {n}");
            assert!((now.1 - line.1).abs() < 0.01, "change {n}: {now:?}");
            assert_eq!(app.context.focused(), Some(nodes.input), "change {n}");
            // The history is the one the user made: undo and redo walk it.
            edit(&mut app, TextEdit::Undo);
            assert_eq!(app.state().notes, "one", "change {n}");
            edit(&mut app, TextEdit::Redo);
            assert_eq!(app.state().notes, "onetwo", "change {n}");
        }
    }

    #[test]
    fn a_panel_keeps_its_state_when_its_group_moves_into_a_new_split() {
        survives(&[&|layout| {
            layout.move_panel(
                "preview",
                DockTarget::Group {
                    anchor: "editor".into(),
                    zone: DockZone::Right,
                },
            );
        }]);
    }

    #[test]
    fn a_panel_keeps_its_state_when_its_tab_moves_to_another_group() {
        survives(&[&|layout| {
            layout.move_panel(
                "editor",
                DockTarget::Group {
                    anchor: "output".into(),
                    zone: DockZone::Center,
                },
            );
        }]);
    }

    #[test]
    fn a_panel_keeps_its_state_when_it_floats_and_docks_back() {
        survives(&[
            &|layout| {
                layout.move_panel(
                    "editor",
                    DockTarget::Float {
                        x: 40.0,
                        y: 40.0,
                        width: 360.0,
                        height: 260.0,
                    },
                );
            },
            &|layout| {
                layout.move_panel(
                    "editor",
                    DockTarget::Edge {
                        area: DockArea::Main,
                        zone: DockZone::Left,
                    },
                );
            },
        ]);
    }

    #[test]
    fn a_panel_keeps_its_state_when_a_sibling_closes_and_its_split_collapses() {
        survives(&[
            &|layout| {
                layout.close("output");
            },
            &|layout| {
                layout.close("files");
            },
        ]);
    }

    /// Brings `panel` forward in its group, as a click on its tab does.
    fn select(app: &mut Driven<Retained>, panel: &str) {
        app.state_mut()
            .layout
            .apply(DockAction::Select(panel.into()));
        app.frame();
        app.frame();
    }

    /// Whether a screen reader is told of the editor panel's content.
    fn exposed(context: &Context) -> bool {
        context.snapshots().iter().any(|node| {
            node.semantics.label == "Save"
                || matches!(
                    node.semantics.role,
                    Role::ScrollView | Role::TextInput | Role::MultilineTextInput
                )
        })
    }

    #[test]
    fn a_panel_keeps_its_state_while_its_tab_is_not_selected() {
        let (mut app, nodes) = start();
        let offset = scrolled(&app.context, nodes.scroll);
        let line = top_line(&app.context);
        assert!(exposed(&app.context));
        let declared = app.state().declared.get();

        select(&mut app, "preview");
        assert!(shows(&app.context, "content:preview"));
        // The hidden content is not drawn, announced or reachable, and the
        // view is not asked to declare it.
        assert!(!exposed(&app.context));
        assert!(!shows(&app.context, "row 0"));
        assert_eq!(app.state().declared.get(), declared);
        assert_eq!(app.context.focused(), None);
        assert!(!app.context.action(nodes.input, Action::Focus));
        assert_eq!(app.context.focused(), None);
        let hidden = [nodes.scroll, nodes.input, nodes.area];
        for shift in [false, true] {
            for _ in 0..12 {
                app.context.event(Event::KeyDown {
                    key: Key::Tab,
                    modifiers: Modifiers {
                        shift,
                        ..Modifiers::default()
                    },
                    repeat: false,
                });
                app.frame();
                let focused = app.context.focused();
                assert!(!matches!(focused, Some(id) if hidden.contains(&id)));
            }
        }
        // Keys and shortcuts have nowhere to go in it.
        edit(&mut app, TextEdit::Insert("x".into()));
        assert_eq!(app.state().notes, "onetwo");
        assert!(!app.context.event(Event::Shortcut(Shortcut::primary('s'))));
        app.frame();
        assert_eq!(app.state().saved, 0);
        assert_eq!(app.state().declared.get(), declared);

        select(&mut app, "editor");
        assert_eq!(content(&app.context), nodes);
        assert_eq!(scrolled(&app.context, nodes.scroll), offset);
        let now = top_line(&app.context);
        assert_eq!(now.0, line.0);
        assert!((now.1 - line.1).abs() < 0.01, "{now:?}");
        assert!(exposed(&app.context));
        // The command is there again, where the keyboard is not in a field.
        assert!(app.context.event(Event::Shortcut(Shortcut::primary('s'))));
        app.frame();
        assert_eq!(app.state().saved, 1);
        // The history is the one the user made.
        assert!(app.context.action(nodes.input, Action::Focus));
        edit(&mut app, TextEdit::Undo);
        assert_eq!(app.state().notes, "one");
        edit(&mut app, TextEdit::Redo);
        assert_eq!(app.state().notes, "onetwo");
    }

    #[test]
    fn a_text_area_whose_tab_was_hidden_takes_presses_and_added_cursors_when_shown_again() {
        let mut app = Driven::new(TALL, retained(workspace()), view);
        app.frame();
        let area = content(&app.context).area;
        select(&mut app, "preview");
        select(&mut app, "editor");
        assert_eq!(content(&app.context).area, area);
        let bounds = app.context.node(area).unwrap().bounds;
        // Two characters in on the first line, with the area's 8 px of padding
        // and 14 px type.
        let at = Point {
            x: bounds.x + 8.0 + 2.0 * 8.4 + 1.0,
            y: bounds.y + 8.0 + 4.0,
        };
        support::click(&mut app.context, at);
        app.frame();
        let source = &app.state().source;
        assert_eq!(source.position(source.primary().cursor), (0, 2));

        let below = Point {
            x: at.x,
            y: at.y + 14.0 * 1.4,
        };
        assert!(
            app.context
                .event(Event::Editor(EditorCommand::AddCursorAt(below)))
        );
        app.frame();
        assert_eq!(app.state().source.selections().len(), 2);
    }

    #[test]
    fn panels_of_one_group_may_each_have_a_command_on_the_same_keys() {
        struct Saves {
            layout: DockLayout,
            saved: Vec<String>,
        }
        let state = Saves {
            layout: DockLayout::new(DockNode::tabs(["editor", "preview"])),
            saved: Vec::new(),
        };
        let mut app = Driven::new(
            ROOT,
            state,
            |state: &Saves, ui: &mut Ui<'_, Message<Saves>>| {
                ui.dock(
                    &state.layout,
                    &panels(),
                    DockOptions::default(),
                    |action| {
                        act(move |s: &mut Saves| {
                            s.layout.apply(action.clone());
                        })
                    },
                    |ui, id| {
                        let owner = id.to_owned();
                        ui.command_button(
                            &Command::with_id(
                                format!("{id}.save"),
                                "Save",
                                Some(Shortcut::primary('s')),
                            ),
                            act(move |s: &mut Saves| s.saved.push(owner.clone())),
                        );
                    },
                );
            },
        );
        for (panel, saved) in [
            ("preview", ["preview"].as_slice()),
            ("editor", &["preview", "editor"]),
        ] {
            app.state_mut()
                .layout
                .apply(DockAction::Select(panel.into()));
            app.frame();
            app.frame();
            assert!(app.context.event(Event::Shortcut(Shortcut::primary('s'))));
            app.frame();
            assert_eq!(app.state().saved, saved);
        }
    }

    #[test]
    fn a_hidden_panel_keeps_its_state_when_it_is_moved_and_shown_in_another_group() {
        let (mut app, nodes) = start();
        let offset = scrolled(&app.context, nodes.scroll);
        select(&mut app, "preview");
        app.state_mut().layout.move_panel(
            "editor",
            DockTarget::Group {
                anchor: "output".into(),
                zone: DockZone::Center,
            },
        );
        app.frame();
        app.frame();
        assert_eq!(content(&app.context), nodes);
        assert_eq!(scrolled(&app.context, nodes.scroll), offset);
    }

    #[test]
    fn closing_a_hidden_panel_drops_what_it_kept() {
        let (mut app, nodes) = start();
        select(&mut app, "preview");
        let kept = app.context.node_count();
        app.state_mut().layout.close("editor");
        app.frame();
        app.frame();
        // The dock has as many nodes as one that never had the panel.
        let mut without = workspace();
        without.close("editor");
        let never = Driven::new(TALL, retained(without), view);
        assert!(app.context.node_count() < kept);
        assert_eq!(app.context.node_count(), never.context.node_count());
        // Shown again, it starts afresh.
        app.state_mut().layout.show("editor");
        app.frame();
        app.frame();
        let fresh = content(&app.context);
        assert_ne!(fresh.input, nodes.input);
        assert_eq!(scrolled(&app.context, fresh.scroll), 0.0);
        assert!(app.context.action(fresh.input, Action::Focus));
        edit(&mut app, TextEdit::Undo);
        assert_eq!(app.state().notes, "onetwo");
    }

    #[test]
    fn a_dock_that_leaves_the_view_takes_its_hidden_panels_with_it() {
        let (mut app, _) = start();
        select(&mut app, "preview");
        app.set_view(|_, _| {});
        app.frame();
        app.frame();
        let empty = Driven::new(TALL, retained(workspace()), |_, _| {});
        assert_eq!(app.context.node_count(), empty.context.node_count());
    }
}

/// The panel menu's arrow is a small triangle in most fonts: it is drawn
/// half as large again as the strip's text, and its button is no taller for it.
#[test]
fn the_panel_menu_arrow_is_drawn_larger_than_text_on_a_line_as_tall_as_the_tabs() {
    let app = crowded();
    let size_of = |needle: &str| {
        app.context
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::StyledText { text, style, .. } if text == needle => {
                    Some(style.font_size)
                }
                Primitive::Text {
                    text, font_size, ..
                } if text == needle => Some(*font_size),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{needle} is drawn"))
    };
    assert_eq!(size_of("▾"), size_of("×") * 1.5);
    let menu = in_strip(&app.context, "$menu");
    let close = in_strip(&app.context, "$close-0");
    assert!(
        (menu.height - close.height).abs() < 0.5,
        "{menu:?} {close:?}"
    );
}

#[test]
fn removing_panels_before_the_selected_tab_keeps_it_selected() {
    let selected = |layout: &DockLayout| {
        let Some(DockNode::Tabs(tabs)) = &layout.root else {
            panic!("one group");
        };
        tabs.panels[tabs.active].clone()
    };
    let group = |panels: &[&str], active| {
        DockLayout::new(DockNode::Tabs(DockTabs {
            panels: panels.iter().map(ToString::to_string).collect(),
            active,
        }))
    };
    let mut layout = group(&["a", "b", "c", "d"], 2);
    layout.retain_panels(|id| id != "a");
    assert_eq!(selected(&layout), "c");
    // A removed selection passes to the tab after it, as `close` does.
    layout.retain_panels(|id| id != "c");
    assert_eq!(selected(&layout), "d");
    let mut layout = group(&["a", "a", "b", "c"], 2);
    layout.normalize();
    assert_eq!(selected(&layout), "b");
}

#[test]
fn moves_never_nest_splits_deeper_than_the_text_form_reads() {
    let ids: Vec<String> = (0..70).map(|index| format!("p{index}")).collect();
    let mut layout = DockLayout::new(DockNode::tabs(ids.iter().cloned()));
    let moved = ids
        .windows(2)
        .take_while(|pair| {
            let target = DockTarget::Group {
                anchor: pair[0].clone(),
                zone: DockZone::Right,
            };
            layout.move_panel(&pair[1], target)
        })
        .count();
    assert_eq!(moved, 64, "one split level each, up to the limit");
    assert_eq!(DockLayout::parse(&layout.to_text()), Ok(layout));
}

#[test]
fn a_comment_may_follow_a_word_without_a_space() {
    let text = "dock v1// saved by hand\nmain { split vertical 0.5{ tabs 0//one\n \"a//b\" tabs 0 \"c\" } }";
    let layout = DockLayout::parse(text).unwrap();
    assert_eq!(layout.panels(), ["a//b", "c"]);
    assert_eq!(
        DockLayout::parse("dock v1 main { tabs 0/ }")
            .unwrap_err()
            .line,
        1
    );
}

#[test]
fn the_only_panel_of_a_detached_window_is_not_moved_to_a_new_one() {
    let mut layout = DockLayout::new(DockNode::tabs(["files", "console"]));
    let window = || DockTarget::Window {
        width: 640.0,
        height: 480.0,
    };
    assert!(layout.move_panel("console", window()));
    // As the panel menu says: it has nowhere to go.
    let before = layout.clone();
    assert!(!layout.move_panel("console", window()));
    assert_eq!(layout, before);
}

fn release_on(layout: DockLayout, tab: &str, over: &str, to: Point) -> App {
    let mut app = App::start(false);
    app.driven.state_mut().layout = layout;
    app.frame();
    let from = center(labelled(app.context(), Role::Tab, tab));
    let over = center(group_bounds(app.context(), over));
    press(app.context(), from);
    app.context().event(Event::pointer_moved(over));
    app.context().event(Event::pointer_moved(to));
    app.context().event(Event::pointer_up());
    app.frame();
    app
}

#[test]
fn a_compass_indicator_wins_over_the_strip_and_the_edge_indicator_under_it() {
    // The top group is so short that its "top" indicator covers its own strip.
    let short = DockLayout::new(DockNode::row(
        0.5,
        DockNode::column(0.2, DockNode::tabs(["files"]), DockNode::tabs(["output"])),
        DockNode::tabs(["editor"]),
    ));
    let mut probe = App::start(false);
    probe.driven.state_mut().layout = short.clone();
    probe.frame();
    let files = group_bounds(probe.context(), "files");
    let top = Point {
        x: files.x + files.width / 2.0,
        y: files.y + files.height / 2.0 - 36.0,
    };
    let app = release_on(short, "Editor", "files", top);
    let group = group_bounds(&app.driven.context, "editor");
    // Above the files group alone: not a tab of it, nor a quarter of the dock.
    assert_eq!(
        app.layout().group_of("editor").map(<[String]>::len),
        Some(1)
    );
    assert!(group.y < 1.0 && group.height < 100.0, "{group:?}");

    // A narrow group at the start: its "center" indicator covers part of the
    // dock's left edge indicator.
    let narrow = DockLayout::new(DockNode::row(
        0.12,
        DockNode::tabs(["files"]),
        DockNode::tabs(["editor"]),
    ));
    let mut probe = App::start(false);
    probe.driven.state_mut().layout = narrow.clone();
    probe.frame();
    let files = group_bounds(probe.context(), "files");
    let on_both = Point {
        x: files.x + files.width / 2.0 - 12.0,
        y: files.y + files.height / 2.0,
    };
    assert!(on_both.x < 40.0, "{on_both:?}");
    let app = release_on(narrow, "Editor", "files", on_both);
    assert_eq!(
        app.layout().group_of("editor").map(<[String]>::len),
        Some(2)
    );
}

#[test]
fn a_tab_released_on_a_float_frame_does_not_dock_into_the_group_behind() {
    let mut layout = workspace();
    layout.move_panel(
        "output",
        DockTarget::Float {
            x: 420.0,
            y: 0.0,
            width: 300.0,
            height: 200.0,
        },
    );
    let mut probe = App::start(false);
    probe.driven.state_mut().layout = layout.clone();
    probe.frame();
    let grip = center(labelled(
        probe.context(),
        Role::Group,
        "Move floating panel",
    ));
    let app = release_on(layout, "Files", "editor", grip);
    assert!(
        matches!(app.layout().place_of("files"), Some(DockPlace::Float(_))),
        "{:?}",
        app.layout()
    );
}

#[test]
fn a_tab_released_on_a_divider_floats() {
    let mut probe = App::start(false);
    let files = group_bounds(probe.context(), "files");
    let divider = Point {
        x: files.x + files.width + 3.0,
        y: 120.0,
    };
    let app = release_on(workspace(), "Editor", "files", divider);
    assert_eq!(app.layout().place_of("editor"), Some(DockPlace::Float(0)));
}

#[test]
fn closing_the_dragged_panel_ends_the_drag() {
    let mut app = App::start(false);
    let preview = center(labelled(app.context(), Role::Tab, "Preview"));
    press(app.context(), preview);
    app.context().event(Event::pointer_moved(Point {
        x: preview.x + 40.0,
        y: preview.y + 60.0,
    }));
    assert!(app.context().dock_dragging());
    app.driven.state_mut().layout.close("preview");
    app.frame();
    assert!(!app.context().dock_dragging());
}

/// The release beneath the dialog docked the tab.
#[test]
fn a_modal_dialog_that_opens_ends_the_drag_of_a_tab_beneath_it() {
    let mut driven = Driven::new(ROOT, (workspace(), false), |state, ui| {
        ui.dock(
            &state.0,
            &panels(),
            DockOptions::default(),
            |_| act(|_| {}),
            |ui, id| ui.label(id),
        );
        ui.dialog(
            "ask",
            state.1,
            DialogOptions::default(),
            |_| act(|_| {}),
            |ui| ui.label("Really?"),
        );
    });
    let preview = center(labelled(&driven.context, Role::Tab, "Preview"));
    press(&mut driven.context, preview);
    driven.context.event(Event::pointer_moved(Point {
        x: preview.x + 40.0,
        y: preview.y + 60.0,
    }));
    assert!(driven.context.dock_dragging());
    driven.state_mut().1 = true;
    driven.frame();
    assert!(!driven.context.dock_dragging());
}

#[test]
fn a_float_of_undeclared_panels_is_not_shown() {
    let mut app = App::start(false);
    app.driven.state_mut().layout.floating.push(DockFloat {
        x: 10.0,
        y: 10.0,
        width: 300.0,
        height: 200.0,
        tabs: DockTabs {
            panels: vec!["removed-in-this-version".into()],
            active: 0,
        },
    });
    app.frame();
    let context = app.context();
    let mut stack = vec![context.root()];
    while let Some(id) = stack.pop() {
        let node = context.node(id).unwrap();
        assert_ne!(node.semantics.label, "Floating panel");
        stack.extend(node.children.iter());
    }
}

/// A floating group near the right edge of a dock as wide as the state says,
/// in a memo or not: 60 pixels of it stay in the dock without any input.
fn float_in_reach(memoized: bool) {
    let mut layout = DockLayout::new(DockNode::tabs(["editor", "output"]));
    layout.move_panel(
        "output",
        DockTarget::Float {
            x: 600.0,
            y: 100.0,
            width: 300.0,
            height: 200.0,
        },
    );
    let dock = move |ui: &mut Ui<'_, Message<f32>>| {
        let options = DockOptions::default();
        ui.dock(&layout, &panels(), options, |_| act(|_| {}), |_, _| {});
    };
    let mut driven = Driven::new(ROOT, 500.0, move |width: &f32, ui| {
        let style = Style::default().width(Length::Px(*width));
        ui.column(style.height(Length::Px(400.0)), |ui| {
            if memoized {
                let style = Style::default().width(Length::Percent(1.0));
                ui.memo(&(), style.grow(1.0), &dock);
            } else {
                dock(ui);
            }
        });
    });
    driven.frame();
    let float = |driven: &Driven<f32>| labelled(&driven.context, Role::Group, "Floating panel").x;
    assert_eq!(float(&driven), 440.0, "memoized: {memoized}, at the start");
    for (width, x) in [(300.0, 240.0), (800.0, 600.0)] {
        *driven.state_mut() = width;
        driven.frame();
        driven.frame();
        assert_eq!(float(&driven), x, "memoized: {memoized}, {width} wide");
    }
    for width in [300.0, 800.0] {
        *driven.state_mut() = width;
        driven.frame();
    }
    driven.frame();
    assert_eq!(
        float(&driven),
        600.0,
        "memoized: {memoized}, there and back"
    );
    assert!(!driven.frame().declared, "and it is settled");
}

#[test]
fn a_float_stays_in_reach_when_layout_resizes_the_dock() {
    float_in_reach(false);
    float_in_reach(true);
}

/// But for the first that differs, with which it is noticed.
#[test]
fn a_dock_whose_float_is_docked_again_is_not_declared_for_its_size() {
    let docked = DockLayout::new(DockNode::tabs(["editor", "output"]));
    let mut floating = docked.clone();
    floating.move_panel(
        "output",
        DockTarget::Float {
            x: 100.0,
            y: 100.0,
            width: 200.0,
            height: 200.0,
        },
    );
    let mut driven = Driven::new(ROOT, (floating, 500.0), |(layout, width), ui| {
        let style = Style::default().width(Length::Px(*width));
        ui.column(style.height(Length::Px(400.0)), |ui| {
            let options = DockOptions::default();
            ui.dock(layout, &panels(), options, |_| act(|_| {}), |_, _| {});
        });
    });
    while driven.frame().declared {}
    driven.state_mut().0 = docked;
    while driven.frame().declared {}
    for (width, at_most) in [(300.0, 2), (420.0, 1), (640.0, 1)] {
        driven.state_mut().1 = width;
        let declared = (0..5).filter(|_| driven.frame().declared).count();
        assert!(declared <= at_most, "{width} wide: {declared}");
    }
}

/// Its tab goes before the widget has learned the size layout has just given
/// it, which it does once it is back.
#[test]
fn a_widget_in_a_hidden_tab_does_not_ask_for_declarations() {
    let layout = DockLayout::new(DockNode::tabs(["editor", "output"]));
    let mut driven = Driven::new(ROOT, layout, |layout: &DockLayout, ui| {
        let options = DockOptions::default();
        ui.dock(
            layout,
            &panels(),
            options,
            |_| act(|_| {}),
            |ui, panel| {
                if panel == "editor" {
                    let full = Style::default().width(Length::Percent(1.0));
                    let build = |input: &WidgetInput| CustomWidget {
                        size: input.size,
                        ..CustomWidget::default()
                    };
                    ui.widget(full, WidgetBuilder::new(build));
                }
            },
        );
    });
    while driven.frame().declared {}
    driven.size.width = 700.0;
    driven.frame();
    driven.state_mut().activate("output");
    for width in [700.0, 600.0, 500.0] {
        driven.size.width = width;
        let declared = (0..5).filter(|_| driven.frame().declared).count();
        assert_eq!(declared, 1, "{width} wide");
    }
}

#[test]
fn every_repeat_of_an_arrow_in_one_batch_moves_a_float() {
    let mut app = App::start(false);
    app.driven.state_mut().layout.move_panel(
        "output",
        DockTarget::Float {
            x: 100.0,
            y: 100.0,
            width: 300.0,
            height: 200.0,
        },
    );
    app.frame();
    let grip = center(labelled(app.context(), Role::Group, "Move floating panel"));
    press(app.context(), grip);
    app.context().event(Event::pointer_up());
    app.frame();
    key(app.context(), Key::ArrowRight);
    key(app.context(), Key::ArrowRight);
    key(app.context(), Key::ArrowDown);
    app.frame();
    let float = app.layout().floating.last().unwrap();
    assert_eq!((float.x, float.y), (120.0, 110.0));
}

#[test]
fn the_dragged_label_is_not_drawn_in_the_corner_once_the_pointer_left() {
    let mut app = App::start(false);
    let preview = center(labelled(app.context(), Role::Tab, "Preview"));
    press(app.context(), preview);
    app.context().event(Event::pointer_moved(Point {
        x: preview.x + 40.0,
        y: preview.y + 60.0,
    }));
    app.context().event(Event::PointerLeft);
    app.frame();
    let ghost = app.context().scene().primitives.iter().any(|primitive| {
        matches!(primitive, Primitive::StyledText { rect, text, .. }
            if text == "Preview" && rect.x < 40.0 && rect.y < 40.0)
    });
    assert!(!ghost);
}

#[test]
fn escape_during_a_press_on_a_tab_keeps_it_from_being_dragged() {
    let mut app = App::start(false);
    let preview = center(labelled(app.context(), Role::Tab, "Preview"));
    press(app.context(), preview);
    key(app.context(), Key::Escape);
    app.context().event(Event::pointer_moved(Point {
        x: preview.x + 40.0,
        y: preview.y + 60.0,
    }));
    assert!(!app.context().dock_dragging());
}

/// Two tabs of one group, and which buttons in them were pressed.
struct Tabs {
    layout: DockLayout,
    film: Image,
    pressed: Vec<String>,
}

/// Each tab holds a button and a list in the same places.
fn tabs(state: &Tabs, ui: &mut Ui<'_, Message<Tabs>>) {
    ui.dock(
        &state.layout,
        &[DockPanel::new("a", "A"), DockPanel::new("b", "B")],
        DockOptions::default(),
        on(|state: &mut Tabs, action| {
            state.layout.apply(action);
        }),
        |ui, id| {
            let id = id.to_owned();
            if id == "a" {
                ui.image(&state.film, ImageOptions::new("Film"));
            } else {
                ui.label("No film");
            }
            ui.button(
                Button::new(format!("Press {id}"))
                    .on_click(act(move |state: &mut Tabs| state.pressed.push(id.clone()))),
            );
            ui.scroll(Style::default().height(Length::Px(300.0)), |ui| {
                for row in 0..100 {
                    ui.keyed(row.to_string(), |ui| ui.label(format!("Row {row}")));
                }
            });
        },
    );
}

/// The tab `a` on show, after a first frame.
fn first_of_two_tabs() -> Driven<Tabs> {
    let frames = [10, 20].map(|shade| ImageFrame {
        image: Image::from_premultiplied(4, 4, vec![shade; 64]).unwrap(),
        delay: Duration::from_millis(100),
    });
    let state = Tabs {
        layout: DockLayout::new(DockNode::tabs(["a", "b"])),
        film: Image::animated(frames.to_vec(), None).unwrap(),
        pressed: Vec::new(),
    };
    Driven::new(ROOT, state, tabs)
}

/// The application shows another tab, while the pointer or a finger is down.
fn show_tab(driven: &mut Driven<Tabs>, id: &str) {
    driven.state_mut().layout.activate(id);
    driven.frame();
}

fn touch(context: &mut Context, phase: TouchPhase, position: Point) {
    context.event(Event::Touch {
        id: 1,
        phase,
        position,
        force: None,
        pen: None,
    });
}

/// The list in the tab that is shown.
fn list(context: &Context) -> NodeSnapshot {
    let mut nodes = context.snapshots().into_iter();
    nodes
        .find(|node| node.scroll.is_some_and(|scroll| scroll.maximum > 100.0))
        .unwrap()
}

fn offset(context: &Context, list: NodeId) -> f32 {
    context.node(list).unwrap().scroll.unwrap().offset
}

#[test]
fn a_finger_that_lifts_from_a_hidden_tab_leaves_nothing_there() {
    let mut driven = first_of_two_tabs();
    let button = center(labelled(&driven.context, Role::Button, "Press a"));
    touch(&mut driven.context, TouchPhase::Started, button);
    show_tab(&mut driven, "b");
    touch(&mut driven.context, TouchPhase::Ended, button);
    assert_eq!(driven.context.focused(), None);
    driven.frame();
    assert!(driven.state().pressed.is_empty());
}

#[test]
fn a_scrollbar_held_in_a_tab_is_let_go_of_when_the_tab_is_hidden() {
    // On the thumb, and on the track beneath it, which goes on by itself.
    for below in [5.0, 200.0] {
        let mut driven = first_of_two_tabs();
        let before = list(&driven.context);
        let bar = Point {
            x: before.bounds.x + before.bounds.width - 3.0,
            y: before.bounds.y + below,
        };
        press(&mut driven.context, bar);
        show_tab(&mut driven, "b");
        let held = offset(&driven.context, before.id);
        for step in 1..=5u8 {
            driven.context.event(Event::pointer_moved(Point {
                x: bar.x,
                y: bar.y + 10.0 * f32::from(step),
            }));
            driven.context.set_now(Duration::from_secs(step.into()));
            driven.frame();
        }
        assert_eq!(offset(&driven.context, before.id), held, "{below}");
        assert_eq!(offset(&driven.context, list(&driven.context).id), 0.0);
        assert_eq!(driven.context.next_wake(), None, "{below}");
    }
}

#[test]
fn a_flick_ends_with_the_tab_it_was_made_in() {
    let mut driven = first_of_two_tabs();
    let start = center(list(&driven.context).bounds);
    let up = |step: u8| Point {
        x: start.x,
        y: start.y - 20.0 * f32::from(step),
    };
    touch(&mut driven.context, TouchPhase::Started, start);
    for step in 1..=5 {
        let now = Duration::from_millis(u64::from(step) * 10);
        driven.context.set_now(now);
        touch(&mut driven.context, TouchPhase::Moved, up(step));
        driven.frame();
    }
    touch(&mut driven.context, TouchPhase::Ended, up(5));
    show_tab(&mut driven, "b");
    for frame in 1..=20 {
        let now = Duration::from_millis(50 + frame * 16);
        driven.context.set_now(now);
        driven.frame();
    }
    assert_eq!(offset(&driven.context, list(&driven.context).id), 0.0);
    assert!(!driven.context.animating());
}

/// The clock went past its next picture, which only painting it moves on: a
/// host slept no more.
#[test]
fn an_animated_image_in_a_hidden_tab_asks_for_no_frame() {
    let mut driven = first_of_two_tabs();
    let next = Duration::from_millis(100);
    assert_eq!(driven.context.next_wake(), Some(next));
    show_tab(&mut driven, "b");
    assert_eq!(driven.context.next_wake(), None);
    // Shown again it plays on, from the frame after.
    driven.context.set_now(next * 5);
    show_tab(&mut driven, "a");
    driven.frame();
    assert_eq!(driven.context.next_wake(), Some(next * 6));
}
