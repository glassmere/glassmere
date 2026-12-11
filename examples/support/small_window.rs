//! What the examples' small-window tests share: a page that does not fit its
//! window must scroll, and nothing of it may sit where it cannot be reached.
use glassmere::{Action, Role, ScrollState, Size};
use glassmere_testing::Harness;
use std::collections::HashMap;

/// A window smaller than any example's page.
pub const SMALL: Size = Size::new(320.0, 240.0);

/// How far the page, the first scroll view of `harness`, scrolls.
pub fn page_scroll<S>(harness: &Harness<S>) -> ScrollState {
    let page = harness
        .context()
        .snapshots()
        .into_iter()
        .find(|node| node.semantics.role == Role::ScrollView)
        .expect("the page is a scroll view");
    page.scroll.expect("a scroll view reports its scroll")
}

/// Asserts that the page fits a window of `window`, scrolls, and has nothing
/// laid out sideways beyond it, where only a horizontal scrollbar would reach
/// it, and that once scrolled to its end the last thing the page lays out ends
/// in the window. What a view inside the page scrolls is that view's own.
pub fn assert_page_reachable<S>(harness: &mut Harness<S>, window: Size) {
    let nodes = harness.context().snapshots();
    let page = nodes
        .iter()
        .find(|node| node.semantics.role == Role::ScrollView)
        .expect("the page is a scroll view");
    let scroll = page_scroll(harness);
    let view = page.bounds;
    assert!(
        view.x >= 0.0
            && view.y >= 0.0
            && view.x + view.width <= window.width + 0.5
            && view.y + view.height <= window.height + 0.5,
        "the page lies inside the window: {view:?}"
    );
    assert!(
        scroll.maximum > 0.0,
        "the page is taller than the window, so it scrolls: {scroll:?}"
    );
    let by_id: HashMap<_, _> = nodes.iter().map(|node| (node.id, node)).collect();
    // What the page lays out itself: not what another scroll view holds.
    let own: Vec<_> = nodes
        .iter()
        .filter(|node| {
            let mut ancestor = node.parent;
            while let Some(parent) = ancestor.and_then(|id| by_id.get(&id)) {
                if parent.id != page.id && parent.semantics.role == Role::ScrollView {
                    return false;
                }
                ancestor = parent.parent;
            }
            node.id != page.id
        })
        .collect();
    for node in &own {
        let bounds = node.bounds;
        let what = format!("{:?} {:?}", node.semantics.role, node.semantics.label);
        assert!(
            bounds.x >= view.x - 0.5 && bounds.x + bounds.width <= view.x + view.width + 0.5,
            "{what} is not inside the page's width {view:?}: {bounds:?}"
        );
    }
    assert_eq!(
        scroll.maximum_x, 0.0,
        "nothing makes the page scroll sideways"
    );
    let last = own
        .iter()
        .max_by(|a, b| (a.bounds.y + a.bounds.height).total_cmp(&(b.bounds.y + b.bounds.height)))
        .expect("the page holds something");
    let (id, what) = (last.id, format!("{:?}", last.semantics.label));
    harness.action(page.id, Action::ScrollTo(scroll.maximum));
    harness.run();
    let end = harness.bounds(id);
    assert!(
        end.y + end.height > 0.0 && end.y + end.height <= window.height + 0.5,
        "scrolled to its end, the page ends with {what} in the window: {end:?}"
    );
}
