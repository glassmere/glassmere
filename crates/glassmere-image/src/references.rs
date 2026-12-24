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
//! everything its attributes, its `style` and the style sheet make it use. A
//! property that is inherited (`fill`, `stroke` and the markers) is passed to
//! every element below, and through a `use` to the whole target. The answer is
//! the number of elements on the longest path from the root. `usvg` drops the
//! reference that closes a cycle, and so does the walk.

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

/// The `name: value` pairs of a `style` attribute or a rule body.
fn declarations(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.split(';')
        .filter_map(|declaration| declaration.split_once(':'))
        .map(|(name, value)| (name.trim(), value))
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

/// What an element is looked up by in a style sheet: its class (0), else its
/// id (1), else its tag (2), where `*` stands for every element. The last
/// compound selector decides, and a selector that needs more than a name to
/// match is left to every element.
fn selector_key(selector: &str) -> (usize, &str) {
    let compound = selector
        .rsplit(|c: char| c.is_whitespace() || matches!(c, '>' | '+' | '~'))
        .find(|part| !part.is_empty())
        .unwrap_or("*");
    if compound.contains(['[', '(', ':', '@']) {
        return (2, "*");
    }
    let name = |marker| {
        compound
            .split_once(marker)
            .map(|(_, rest)| rest.split(['.', '#']).next().unwrap_or(""))
    };
    if let Some(class) = name('.') {
        (0, class)
    } else if let Some(id) = name('#') {
        (1, id)
    } else {
        (2, compound.split(['.', '#']).next().unwrap_or("*"))
    }
}

/// A style sheet with a space for each comment, which may hold braces and may
/// stand between a selector and its rule.
fn without_comments(mut text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    while let Some((before, comment)) = text.split_once("/*") {
        kept.push_str(before);
        kept.push(' ');
        // An unclosed comment runs to the end.
        text = comment.split_once("*/").map_or("", |(_, after)| after);
    }
    kept + text
}

/// The rules of the `<style>` elements that use a resource, by `selector_key`,
/// as two nodes each: what they make the element use, and what they make it
/// inherit. A rule is read without its specificity or its order, so an element
/// counts every rule that could match it.
type Sheet = [HashMap<String, [usize; 2]>; 3];

fn style_sheet(xml: &Document, ids: &Ids, graph: &mut Graph) -> Sheet {
    let mut sheet = Sheet::default();
    for style in xml.descendants().filter(|node| node.has_tag_name("style")) {
        let text: String = style.children().filter_map(|child| child.text()).collect();
        let text = without_comments(&text);
        // A nested at-rule leaves its own header in front of the selector.
        for rule in text.split('}') {
            let Some((selectors, body)) = rule.rsplit_once('{') else {
                continue;
            };
            let (mut own, mut paint) = (Vec::new(), Vec::new());
            for (name, value) in declarations(body) {
                sort(name, value, ids, &mut own, &mut paint);
            }
            if own.is_empty() && paint.is_empty() {
                continue;
            }
            for selector in selectors.rsplit('{').next().unwrap_or("").split(',') {
                let (kind, name) = selector_key(selector);
                let [own_node, paint_node] = *sheet[kind]
                    .entry(name.to_string())
                    .or_insert_with(|| [graph.add(0), graph.add(0)]);
                graph.edges[own_node].extend(&own);
                graph.edges[paint_node].extend(&paint);
            }
        }
    }
    sheet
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

    let sheet = style_sheet(xml, &ids, &mut graph);
    // Per element, the node that stands for what it inherits.
    let mut inherited: Vec<Option<usize>> = vec![None; count];
    for node in &elements {
        let index = node.id().get_usize();
        let (mut own, mut paint) = (Vec::new(), Vec::new());
        for attribute in node.attributes() {
            if attribute.name() == "style" {
                for (name, value) in declarations(attribute.value()) {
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
        let classes = node.attribute("class").unwrap_or("").split_whitespace();
        let matched = classes
            .filter_map(|class| sheet[0].get(class))
            .chain(node.attribute("id").and_then(|id| sheet[1].get(id)))
            .chain(
                [node.tag_name().name(), "*"]
                    .into_iter()
                    .filter_map(|tag| sheet[2].get(tag)),
            );
        for [own_node, paint_node] in matched {
            own.push(*own_node);
            paint.push(*paint_node);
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
