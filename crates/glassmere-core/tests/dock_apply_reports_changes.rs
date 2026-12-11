//! Pins that `DockLayout::apply` returns true only when the layout changed, for
//! the two float actions as for the others.

use glassmere_core::{DockAction, DockLayout, DockNode, DockTarget};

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
