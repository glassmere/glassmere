//! How many levels deep the SVG converter goes into a document once an element
//! counts what it refers to as nested in it.
//!
//! `usvg` recurses into a pattern, mask, clip path, filter or marker from the
//! element that uses it, and into a `use` target or an `feImage` target from
//! the element that names it, once per hop, on top of the nesting inside each
//! of them. A stack overflow aborts the process, and the elements of such a
//! chain can all sit side by side, so the nesting check on the bytes misses it.
//! `href` chains of patterns, gradients and filters are walked in a loop by
//! `usvg` and take no stack, so they do not count.
//!
//! The document becomes a graph: an element points to its children and to
//! everything its attributes and its `style` make it use, where `style` has
//! what the style sheets say by now. A property that is inherited (`fill`,
//! `stroke` and the markers) is passed to every element below, and through a
//! `use` to the whole target. The answer is the number of elements on the
//! longest path from the root. `usvg` drops the reference that closes a cycle,
//! and so does the walk.

use crate::styles::{Declaration, declarations};
use roxmltree::{Document, Node};
use std::collections::HashMap;

/// Properties whose `url(#id)` is inherited by the elements below.
const INHERITED: [&str; 6] = [
    "fill",
    "stroke",
    "marker",
    "marker-start",
    "marker-mid",
    "marker-end",
];

/// A directed graph whose longest weighted path is wanted.
struct Graph {
    edges: Vec<Vec<usize>>,
    weight: Vec<u32>,
}

impl Graph {
    fn add(&mut self, weight: u32) -> usize {
        self.edges.push(Vec::new());
        self.weight.push(weight);
        self.edges.len() - 1
    }

    /// The weight of the heaviest path that starts at each node. A loop and an
    /// explicit path instead of recursion, since a hostile file is what this is for.
    fn depths(&self, first: usize) -> Vec<u32> {
        const NEW: u8 = 0;
        const ON_PATH: u8 = 1;
        const DONE: u8 = 2;
        let mut state = vec![NEW; self.edges.len()];
        // Until a node is done, the heaviest path found below it.
        let mut depth = vec![0; self.edges.len()];
        let mut path = Vec::new();
        for start in std::iter::once(first).chain(0..self.edges.len()) {
            if state[start] != NEW {
                continue;
            }
            state[start] = ON_PATH;
            path.push((start, 0));
            while let Some(&mut (node, ref mut next)) = path.last_mut() {
                if let Some(&to) = self.edges[node].get(*next) {
                    *next += 1;
                    match state[to] {
                        NEW => {
                            state[to] = ON_PATH;
                            path.push((to, 0));
                        }
                        DONE => depth[node] = depth[node].max(depth[to]),
                        // A cycle: `usvg` ignores the reference that closes it.
                        _ => {}
                    }
                } else {
                    depth[node] += self.weight[node];
                    state[node] = DONE;
                    path.pop();
                    if let Some(&(parent, _)) = path.last() {
                        depth[parent] = depth[parent].max(depth[node]);
                    }
                }
            }
        }
        depth
    }
}

/// The ids in a document: the node, and whether it is a pattern, mask, clip
/// path, filter or marker. The first element with an id wins, as in `usvg`.
type Ids<'a> = HashMap<&'a str, (usize, bool)>;

/// The ids named by the `url(#id)` in `value` that are resources `usvg` walks into.
fn urls<'a>(value: &'a str, ids: &'a Ids) -> impl Iterator<Item = usize> + 'a {
    value.split("url(").skip(1).filter_map(|rest| {
        let rest = rest.trim_start().trim_start_matches(['"', '\'']);
        let id = rest.trim_start().strip_prefix('#')?;
        let id = id.split([')', '"', '\'']).next()?.trim();
        ids.get(id)
            .filter(|(_, resource)| *resource)
            .map(|&(node, _)| node)
    })
}

/// Puts the resources a property names in `own`, or in `paint` when it is inherited.
fn sort(name: &str, value: &str, ids: &Ids, own: &mut Vec<usize>, paint: &mut Vec<usize>) {
    let list = if INHERITED.contains(&name) {
        paint
    } else {
        own
    };
    list.extend(urls(value, ids));
}

/// The element a `use` or `feImage` points at.
fn href_target(node: Node, ids: &HashMap<&str, (usize, bool)>) -> impl Iterator<Item = usize> {
    let targets = matches!(node.tag_name().name(), "use" | "feImage").then(|| {
        node.attributes()
            .filter(|attribute| attribute.name() == "href")
            .filter_map(|attribute| {
                let id = attribute.value().trim().strip_prefix('#')?;
                ids.get(id.split_whitespace().next()?)
                    .map(|&(node, _)| node)
            })
            .collect::<Vec<_>>()
    });
    targets.into_iter().flatten()
}

/// The number of elements on the longest path through the document, where an
/// element counts the resources it uses and the targets it points at as nested
/// in it. A plain document is as deep as its nesting.
pub(crate) fn levels(xml: &Document) -> u32 {
    let elements: Vec<Node> = xml.descendants().filter(Node::is_element).collect();
    let count = xml.descendants().count();
    let mut graph = Graph {
        edges: vec![Vec::new(); count],
        weight: vec![0; count],
    };
    let mut ids = Ids::new();
    for node in &elements {
        let index = node.id().get_usize();
        graph.weight[index] = 1;
        if let Some(id) = node.attribute("id") {
            let resource = matches!(
                node.tag_name().name(),
                "pattern" | "mask" | "clipPath" | "filter" | "marker"
            );
            ids.entry(id).or_insert((index, resource));
        }
    }
    // Nesting, and the targets of `use` and `feImage`. How deep a `use` target
    // goes is known before the references are added, and is what an inherited
    // paint adds below the `use`, since it reaches every element of the target.
    let mut targets = HashMap::new();
    for node in &elements {
        let index = node.id().get_usize();
        if let Some(parent) = node.parent().filter(Node::is_element) {
            graph.edges[parent.id().get_usize()].push(index);
        }
        for target in href_target(*node, &ids).filter(|&target| target != index) {
            graph.edges[index].push(target);
            targets.insert(index, target);
        }
    }
    let root = xml.root_element().id().get_usize();
    let nesting = graph.depths(root);

    // Per element, the node that stands for what it inherits.
    let mut inherited: Vec<Option<usize>> = vec![None; count];
    for node in &elements {
        let index = node.id().get_usize();
        let (mut own, mut paint) = (Vec::new(), Vec::new());
        for attribute in node.attributes() {
            if attribute.name() == "style" {
                for Declaration { name, value, .. } in declarations(attribute.value()) {
                    sort(name, value, &ids, &mut own, &mut paint);
                }
            } else if attribute.name() != "href" {
                sort(
                    attribute.name(),
                    attribute.value(),
                    &ids,
                    &mut own,
                    &mut paint,
                );
            }
        }
        let from_parent = node
            .parent()
            .and_then(|parent| inherited[parent.id().get_usize()]);
        let here = if paint.is_empty() {
            from_parent
        } else {
            paint.extend(from_parent);
            let stands_for = graph.add(0);
            graph.edges[stands_for] = paint;
            Some(stands_for)
        };
        inherited[index] = here;
        graph.edges[index].extend(own);
        graph.edges[index].extend(here);
        if let (Some(paint), Some(&target)) = (here, targets.get(&index)) {
            let below_target = graph.add(nesting[target]);
            graph.edges[below_target].push(paint);
            graph.edges[index].push(below_target);
        }
    }
    graph.depths(root)[root]
}
