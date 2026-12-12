//! Pins that `DockLayout::apply` returns true only when the layout changed, for
//! the two float actions and the divider as for the others.

use glassmere_core::{
    DockAction, DockArea, DockLayout, DockNode, DockTarget, DockWindow, DockWindowId,
};

fn float(layout: &mut DockLayout, panel: &str, x: f32) {
    assert!(layout.move_panel(
        panel,
        DockTarget::Float {
            x,
            y: 20.0,
            width: 300.0,
            height: 200.0,
        },
    ));
}

/// Floats `one` and `two`, `two` in front.
fn floats() -> DockLayout {
    let mut layout = DockLayout::new(DockNode::tabs(["main", "one", "two"]));
    float(&mut layout, "one", 10.0);
    float(&mut layout, "two", 50.0);
    assert_eq!(layout.floating.len(), 2);
    layout
}

fn rect(panel: &str, x: f32, y: f32, width: f32, height: f32) -> DockAction {
    DockAction::FloatRect {
        float: panel.into(),
        x,
        y,
        width,
        height,
    }
}

#[test]
fn raising_the_frontmost_float_changes_nothing_and_raising_another_does() {
    let mut layout = floats();
    let before = layout.clone();
    assert!(!layout.apply(DockAction::Raise("two".into())));
    assert_eq!(layout, before);
    assert!(layout.apply(DockAction::Raise("one".into())));
    assert_eq!(layout.floating[1].tabs.panels, ["one"]);
    assert!(!layout.apply(DockAction::Raise("one".into())));
    assert!(!layout.apply(DockAction::Raise("ghost".into())));
}

#[test]
fn a_float_rect_that_changes_nothing_is_no_change() {
    let mut layout = floats();
    let before = layout.clone();
    // The same rectangle, for the frontmost float.
    assert!(!layout.apply(rect("two", 50.0, 20.0, 300.0, 200.0)));
    assert_eq!(layout, before);
    // Moved, resized, or the same rectangle of a float that is behind (which
    // comes to the front).
    assert!(layout.apply(rect("two", 51.0, 20.0, 300.0, 200.0)));
    assert!(layout.apply(rect("two", 51.0, 20.0, 310.0, 200.0)));
    assert!(layout.apply(rect("two", 51.0, 21.0, 310.0, 200.0)));
    assert!(layout.apply(rect("one", 10.0, 20.0, 300.0, 200.0)));
    assert_eq!(layout.floating[1].tabs.panels, ["one"]);
    assert!(!layout.apply(rect("one", 10.0, 20.0, 300.0, 200.0)));
    assert!(!layout.apply(rect("ghost", 10.0, 20.0, 300.0, 200.0)));
}

#[test]
fn a_float_rect_is_compared_as_the_layout_repairs_it() {
    let mut layout = floats();
    // A width under 160 and a height under 100 are raised to them.
    assert!(layout.apply(rect("two", 50.0, 20.0, 100.0, 50.0)));
    let small = layout.floating[1].clone();
    assert_eq!((small.width, small.height), (160.0, 100.0));
    assert!(!layout.apply(rect("two", 50.0, 20.0, 160.0, 100.0)));
    assert!(!layout.apply(rect("two", 50.0, 20.0, 90.0, 10.0)));
    assert_eq!(layout.floating[1], small);
    // A position that is not a number becomes 0.
    assert!(layout.apply(rect("two", f32::NAN, 20.0, 160.0, 100.0)));
    assert_eq!(layout.floating[1].x, 0.0);
    assert!(!layout.apply(rect("two", f32::NAN, 20.0, 160.0, 100.0)));
}

/// `main` is a row at 0.5 whose second side is a column at 0.4; window 1 is a
/// column at 0.3.
fn splits() -> DockLayout {
    let mut layout = DockLayout::new(DockNode::row(
        0.5,
        DockNode::tabs(["a"]),
        DockNode::column(0.4, DockNode::tabs(["b"]), DockNode::tabs(["c"])),
    ));
    layout.windows.push(DockWindow {
        id: DockWindowId(1),
        width: 300.0,
        height: 300.0,
        root: DockNode::column(0.3, DockNode::tabs(["d"]), DockNode::tabs(["e"])),
    });
    layout
}

fn ratio(area: DockArea, path: &[usize], fraction: f32) -> DockAction {
    DockAction::Ratio {
        area,
        path: path.to_vec(),
        fraction,
    }
}

/// The share of the split at `path` in the main tree, `None` if there is none.
fn share(layout: &DockLayout, path: &[usize]) -> Option<f32> {
    let mut node = layout.root.as_ref()?;
    for &step in path {
        let DockNode::Split { first, second, .. } = node else {
            return None;
        };
        node = if step == 0 { first } else { second };
    }
    let DockNode::Split { fraction, .. } = node else {
        return None;
    };
    Some(*fraction)
}

#[test]
fn a_ratio_sets_the_share_of_the_split_at_its_path_and_reports_the_change() {
    let mut layout = splits();
    assert!(layout.apply(ratio(DockArea::Main, &[], 0.3)));
    assert_eq!(share(&layout, &[]), Some(0.3));
    assert_eq!(share(&layout, &[1]), Some(0.4));
    assert!(layout.apply(ratio(DockArea::Main, &[1], 0.6)));
    assert_eq!(share(&layout, &[]), Some(0.3));
    assert_eq!(share(&layout, &[1]), Some(0.6));
    // Where a window's split is.
    assert!(layout.apply(ratio(DockArea::Window(DockWindowId(1)), &[], 0.7)));
    assert_eq!(layout.windows[0].root, {
        DockNode::column(0.7, DockNode::tabs(["d"]), DockNode::tabs(["e"]))
    });
    // The share it already has is no change.
    let before = layout.clone();
    assert!(!layout.apply(ratio(DockArea::Main, &[], 0.3)));
    assert!(!layout.apply(ratio(DockArea::Window(DockWindowId(1)), &[], 0.7)));
    assert_eq!(layout, before);
}

#[test]
fn a_ratio_for_a_split_the_layout_does_not_have_or_for_no_number_changes_nothing() {
    let mut layout = splits();
    let before = layout.clone();
    for action in [
        // A group, a path past a group, a path that is not in the tree.
        ratio(DockArea::Main, &[0], 0.3),
        ratio(DockArea::Main, &[1, 0, 0], 0.3),
        ratio(DockArea::Main, &[2], 0.3),
        // A window the layout does not have.
        ratio(DockArea::Window(DockWindowId(2)), &[], 0.3),
        ratio(DockArea::Main, &[], f32::NAN),
        ratio(DockArea::Main, &[], f32::INFINITY),
        ratio(DockArea::Main, &[], f32::NEG_INFINITY),
    ] {
        assert!(!layout.apply(action.clone()), "{action:?}");
        assert_eq!(layout, before, "{action:?}");
    }
}

#[test]
fn a_ratio_past_the_range_the_layout_keeps_reports_what_the_stored_share_did() {
    let mut layout = splits();
    // 0.5 to 0.99 is a change: the share becomes 0.95.
    assert!(layout.apply(ratio(DockArea::Main, &[], 0.99)));
    assert_eq!(share(&layout, &[]), Some(0.95));
    // 0.95 to 0.99, or to 1, is not: the share is clamped to the 0.95 it has.
    let before = layout.clone();
    assert!(!layout.apply(ratio(DockArea::Main, &[], 0.99)));
    assert!(!layout.apply(ratio(DockArea::Main, &[], 1.0)));
    assert!(!layout.apply(ratio(DockArea::Main, &[], 7.0)));
    assert_eq!(layout, before);
    // The same at the other end.
    assert!(layout.apply(ratio(DockArea::Main, &[], 0.01)));
    assert_eq!(share(&layout, &[]), Some(0.05));
    let before = layout.clone();
    assert!(!layout.apply(ratio(DockArea::Main, &[], 0.01)));
    assert!(!layout.apply(ratio(DockArea::Main, &[], 0.0)));
    assert!(!layout.apply(ratio(DockArea::Main, &[], -3.0)));
    assert_eq!(layout, before);
}
