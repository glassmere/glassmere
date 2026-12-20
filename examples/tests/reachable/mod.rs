//! What the examples' small-window tests share: a way to find content that a
//! window too small for it cuts off with nothing to scroll.
//!
//! An example wraps its page in a scroll view, so that a window smaller than
//! the page reaches the rest by scrolling. A scroll view's range is set by its
//! direct children only, so a node that sits deeper and reaches past them is
//! cut off by the window and no scrolling brings it back.
use glassmere::{Action, Context, NodeId, NodeSnapshot, Rect, Role, ScrollState};
use glassmere_testing::Harness;
use std::collections::HashMap;

/// Pixels of rounding a layout may leave.
const SLACK: f32 = 0.5;

/// The scroll view that is the window's one child, the page.
pub fn page(context: &Context) -> NodeSnapshot {
    let root = context.node(context.root()).expect("the window has a root");
    root.children
        .iter()
        .filter_map(|child| context.node(*child))
        .find(|child| child.semantics.role == Role::ScrollView)
        .expect("the window's page is a scroll view")
}

/// How far the page scrolls, down and across: zero where the window shows all
/// of it.
pub fn scroll(context: &Context) -> ScrollState {
    page(context)
        .scroll
        .expect("a scroll view reports its range")
}

/// Scrolls the page to its end.
pub fn scroll_to_end<S>(harness: &mut Harness<S>) {
    let page = page(harness.context()).id;
    harness.action(page, Action::ScrollBy(100_000.0));
    harness.run();
}

/// The nodes the page cannot scroll into the window, one line each. The page
/// is the scroll view that is the window's one child, looked at as it stands
/// (not scrolled). Only nodes that hold nothing (text, controls, images) are
/// looked at: a container may be wider than the box that clips it on purpose.
/// A node inside a list, a grid or another scrolling node is left to that
/// node, which scrolls what it holds.
pub fn out_of_reach(context: &Context) -> Vec<String> {
    let nodes: HashMap<NodeId, NodeSnapshot> = context
        .snapshots()
        .into_iter()
        .map(|node| (node.id, node))
        .collect();
    let page = &page(context);
    let scroll = scroll(context);
    let reach = Rect {
        x: page.bounds.x,
        y: page.bounds.y,
        width: page.bounds.width + scroll.maximum_x,
        height: page.bounds.height + scroll.maximum,
    };
    let mut found: Vec<String> = nodes
        .values()
        .filter(|node| node.children.is_empty() && !scrolls_inside(&nodes, node, page.id))
        .filter_map(|node| {
            let past = [
                (reach.x - node.bounds.x, "left"),
                (
                    node.bounds.x + node.bounds.width - (reach.x + reach.width),
                    "right",
                ),
                (reach.y - node.bounds.y, "top"),
                (
                    node.bounds.y + node.bounds.height - (reach.y + reach.height),
                    "bottom",
                ),
            ]
            .into_iter()
            .find(|(by, _)| *by > SLACK)?;
            Some(format!(
                "{:?} {:?} reaches {:.1} px past the {} of what the page scrolls to",
                node.semantics.role, node.semantics.label, past.0, past.1,
            ))
        })
        .collect();
    found.sort();
    found
}

/// Whether a node is inside a scrolling node or a data grid that sits below
/// `page`.
fn scrolls_inside(
    nodes: &HashMap<NodeId, NodeSnapshot>,
    node: &NodeSnapshot,
    page: NodeId,
) -> bool {
    let mut parent = node.parent;
    while let Some(id) = parent.filter(|id| *id != page) {
        // A data grid scrolls its columns sideways, header included.
        if nodes[&id].scroll.is_some() || nodes[&id].semantics.role == Role::Grid {
            return true;
        }
        parent = nodes[&id].parent;
    }
    false
}
