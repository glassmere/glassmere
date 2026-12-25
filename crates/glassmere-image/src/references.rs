//! How deep the SVG converter goes into a document, and about how long it takes,
//! once an element counts what it refers to as nested in it.
//!
//! `usvg` recurses into a pattern, mask, clip path, filter or marker from the
//! element that uses it, and into a `use` target or an `feImage` target from
//! the element that names it, once per hop, on top of the nesting inside each
//! of them. A stack overflow aborts the process, and the elements of such a
//! chain can all sit side by side, so the nesting check on the bytes misses it.
//! `href` chains of patterns, gradients and filters are walked in a loop by
//! `usvg` and take no stack, so they do not count as levels.
//!
//! It converts all of these again for every element that uses them, so a file
//! of a few KB can take hours.
//!
//! The document becomes a graph: an element points to its children and to
//! everything its attributes and its `style` make it use, where `style` has
//! what the style sheets say by now. A property that is inherited (`fill`,
//! `stroke` and the markers) is passed to every element below, and through a
//! `use` to the whole target. The levels are the number of elements on the
//! longest path from the root, and the time is a sum over all paths. `usvg`
//! drops the reference that closes a cycle, and so does the walk.

use crate::styles::declarations;
use roxmltree::{Document, Node};
use std::collections::HashMap;

/// An element that another one contains or uses.
#[derive(Clone, Copy)]
struct Edge {
    to: usize,
    /// How often `usvg` converts it for that one.
    times: f64,
    /// Whether it recurses into it.
    nested: bool,
}

impl Edge {
    fn once(to: usize, nested: bool) -> Self {
        Self {
            to,
            times: 1.0,
            nested,
        }
    }
}

/// What there is from a node down, counted as often as it is used.
#[derive(Clone, Copy, Default)]
struct Extent {
    /// The elements on the longest path.
    levels: u32,
    elements: f64,
    vertices: f64,
    /// The gradients, patterns, clip paths, masks and filters made for a user.
    resources: f64,
    nanoseconds: f64,
}

#[derive(Default)]
struct Graph {
    edges: Vec<Vec<Edge>>,
    /// What each node is by itself.
    own: Vec<Extent>,
}

impl Graph {
    fn add(&mut self, own: Extent, edges: Vec<Edge>) -> usize {
        self.own.push(own);
        self.edges.push(edges);
        self.own.len() - 1
    }

    /// What there is from each node down. A loop and an explicit path instead
    /// of recursion, since a hostile file is what this is for.
    fn extents(&self, first: usize) -> Vec<Extent> {
        const NEW: u8 = 0;
        const ON_PATH: u8 = 1;
        const DONE: u8 = 2;
        let mut state = vec![NEW; self.own.len()];
        // Until a node is done, `levels` is that of the deepest node below it.
        let mut extents: Vec<Extent> = self
            .own
            .iter()
            .map(|own| Extent { levels: 0, ..*own })
            .collect();
        let mut path = Vec::new();
        for start in std::iter::once(first).chain(0..self.own.len()) {
            if state[start] != NEW {
                continue;
            }
            state[start] = ON_PATH;
            path.push((start, 0));
            while let Some(&mut (node, ref mut next)) = path.last_mut() {
                let Some(&edge) = self.edges[node].get(*next) else {
                    extents[node].levels += self.own[node].levels;
                    state[node] = DONE;
                    path.pop();
                    continue;
                };
                if state[edge.to] == NEW {
                    // The edge is looked at again once this one is done.
                    state[edge.to] = ON_PATH;
                    path.push((edge.to, 0));
                    continue;
                }
                *next += 1;
                // Otherwise a cycle: `usvg` ignores the reference that closes it.
                if state[edge.to] == DONE {
                    let below = extents[edge.to];
                    let all = &mut extents[node];
                    if edge.nested {
                        all.levels = all.levels.max(below.levels);
                    }
                    all.elements += edge.times * below.elements;
                    all.vertices += edge.times * below.vertices;
                    all.resources += edge.times * below.resources;
                    all.nanoseconds += edge.times * below.nanoseconds;
                }
            }
        }
        extents
    }
}

/// The first element with each id, which is the one `usvg` takes.
type Ids<'a, 'input> = HashMap<&'a str, Node<'a, 'input>>;

/// The elements named by the `url(#id)` in `value`.
fn urls<'a, 'input>(
    value: &'a str,
    ids: &Ids<'a, 'input>,
) -> impl Iterator<Item = Node<'a, 'input>> {
    value.split("url(").skip(1).filter_map(|rest| {
        let rest = rest.trim_start().trim_start_matches(['"', '\'']);
        let id = rest.trim_start().strip_prefix('#')?;
        ids.get(id.split([')', '"', '\'']).next()?.trim()).copied()
    })
}

/// The elements that `node` names in an `href`, except for a link.
fn linked<'a, 'input>(
    node: Node<'a, 'input>,
    ids: &Ids<'a, 'input>,
) -> impl Iterator<Item = Node<'a, 'input>> {
    let attributes = node.attributes().filter(move |_| !node.has_tag_name("a"));
    let values = attributes.filter(|a| a.name() == "href").map(|a| a.value());
    values
        .filter_map(|value| {
            let id = value.trim().strip_prefix('#')?;
            ids.get(id.split_whitespace().next()?).copied()
        })
        .filter(move |&target| target != node)
}

/// About how many numbers are in `list`.
fn numbers(list: &str) -> f64 {
    let number = |byte: u8| byte.is_ascii_digit() || byte == b'.';
    let ends = list.bytes().zip(list.bytes().skip(1).chain(*b" "));
    ends.filter(|&(byte, next)| number(byte) && !number(next))
        .count() as f64
}

/// About how many vertices a shape has, each of which may get a marker.
fn vertices(node: Node) -> f64 {
    let points = node.attribute("d").or_else(|| node.attribute("points"));
    points.map_or(5.0, |points| 1.0 + numbers(points) / 2.0)
}

/// About how long `usvg` takes for the characters of a `text`, in nanoseconds:
/// it shapes each chunk once for every span in it, and looks each character up
/// in the chunk. A position starts a chunk.
fn text_time(node: Node) -> f64 {
    let chunk = |characters: f64, spans: f64| {
        20_000.0 + characters * (0.6 * characters + 200.0 * spans + 1600.0)
    };
    // One that `usvg` cannot read is none.
    let position = |list: &str| {
        numbers(list) > 0.0 && list.bytes().all(|byte| b" ,.-0123456789".contains(&byte))
    };
    let everything = node.document().input_text().len() as f64;
    let (mut time, mut characters, mut spans) = (0.0, 0.0, 0.0);
    for part in node.descendants() {
        if let Some(text) = part.text().filter(|_| part.is_text()) {
            characters += text.chars().count() as f64;
            spans += 1.0;
        } else if part.has_tag_name("tref") {
            // It has the text of any element.
            characters += everything;
        } else if part.first_child().is_some_and(|child| child.is_text())
            && (part.attribute("x").is_some_and(position)
                || part.attribute("y").is_some_and(position))
        {
            time += chunk(characters, spans);
            (characters, spans) = (0.0, 0.0);
        }
    }
    time + chunk(characters, spans)
}

/// About how long `usvg` takes for `node` itself, in nanoseconds, where it
/// reads `inherited` bytes again of what the elements around it say.
fn own_time(node: Node, inherited: f64) -> f64 {
    let values: usize = node.attributes().map(|a| a.value().len()).sum();
    let more = match node.tag_name().name() {
        "text" => text_time(node),
        // Equal stops are taken out one by one.
        "linearGradient" | "radialGradient" => (node.children().count() as f64).powi(2) / 8.0,
        _ => 0.0,
    };
    2000.0 + 16.0 * (values as f64 + inherited) + more
}

/// What the elements in an element inherit.
#[derive(Clone, Copy, Default)]
struct Inherited {
    /// The nodes that stand for what each of them uses because of it, and for
    /// the markers that each of its vertices gets.
    paint: [Option<usize>; 2],
    /// The bytes of the values, which `usvg` reads again for each of them.
    bytes: f64,
}

/// What `node` says by its attributes and its `style`: what it uses itself, and
/// what every element in it does, or every vertex of these.
fn uses<'a, 'input>(
    node: Node<'a, 'input>,
    ids: &Ids<'a, 'input>,
    here: &mut Inherited,
) -> [Vec<Edge>; 3] {
    const INHERITED: [&str; 8] = [
        "fill", "stroke", "marker", "font", "text-", "letter-", "word-", "color",
    ];
    let mut uses = [Vec::new(), Vec::new(), Vec::new()];
    let attributes = node.attributes().filter(|a| a.name() != "style");
    let style = declarations(node.attribute("style").unwrap_or(""));
    let attributes = attributes.map(|a| (a.name(), a.value()));
    for (name, value) in attributes.chain(style.map(|d| (d.name, d.value))) {
        if INHERITED.iter().any(|start| name.starts_with(start)) {
            // Each family of a list is looked up among the fonts.
            let each = if name.starts_with("font") { 16.0 } else { 1.0 };
            here.bytes += each * value.len() as f64;
        }
        let list = match name {
            "fill" | "stroke" | "marker-start" | "marker-end" => 1,
            "marker" | "marker-mid" => 2,
            _ => 0,
        };
        uses[list].extend(urls(value, ids).map(|resource| {
            let kind = resource.tag_name().name();
            let nested = matches!(kind, "pattern" | "mask" | "clipPath" | "filter" | "marker");
            Edge::once(resource.id().get_usize(), nested)
        }));
    }
    uses
}

/// The number of elements on the longest path through the document, where an
/// element counts the resources it uses and the targets it points at as nested
/// in it, and about how many nanoseconds `usvg` takes to convert it. A plain
/// document is as deep as its nesting.
pub(crate) fn levels_and_time(xml: &Document) -> (u32, f64) {
    let elements: Vec<Node> = xml.descendants().filter(Node::is_element).collect();
    let mut graph = Graph::default();
    let mut ids = Ids::new();
    // One for each node, in the order of their ids.
    for node in xml.descendants() {
        let mut own = Extent::default();
        if node.is_element() {
            own.levels = 1;
            own.elements = 1.0;
            own.vertices = vertices(node);
        }
        graph.add(own, Vec::new());
        if let Some(id) = node.attribute("id") {
            ids.entry(id).or_insert(node);
        }
    }
    // Nesting, and what an `href` names. What a `use` target comes to is known
    // before the other references are added, and is what an inherited paint
    // adds below the `use`, since it reaches every element of the target.
    let mut targets = HashMap::new();
    for &node in &elements {
        let index = node.id().get_usize();
        if let Some(parent) = node.parent().filter(Node::is_element) {
            graph.edges[parent.id().get_usize()].push(Edge::once(index, true));
        }
        let used = matches!(node.tag_name().name(), "use" | "feImage");
        for target in linked(node, &ids) {
            graph.edges[index].push(Edge::once(target.id().get_usize(), used));
            if used {
                targets.insert(index, target);
            }
        }
    }
    let root = xml.root_element().id().get_usize();
    let inside = graph.extents(root);

    let mut inherited = vec![Inherited::default(); graph.own.len()];
    for &node in &elements {
        let index = node.id().get_usize();
        let around = node.parent().map_or_else(Inherited::default, |parent| {
            inherited[parent.id().get_usize()]
        });
        let mut here = around;
        let [own, each, vertex] = uses(node, &ids, &mut here);
        let target = targets.get(&index).copied();
        let below = target.map(|target| inside[target.id().get_usize()]);

        let extent = &mut graph.own[index];
        extent.nanoseconds = own_time(node, around.bytes)
            + below.map_or(0.0, |below| 16.0 * here.bytes * below.elements);
        extent.resources = own.len() as f64;
        // These get a clip path each.
        if matches!(node.tag_name().name(), "svg" | "symbol") {
            extent.resources += 1.0;
        }
        graph.edges[index].extend(own);

        for (list, mut uses) in [each, vertex].into_iter().enumerate() {
            if !uses.is_empty() {
                let own = Extent {
                    resources: uses.len() as f64,
                    ..Extent::default()
                };
                uses.extend(around.paint[list].map(|paint| Edge::once(paint, true)));
                here.paint[list] = Some(graph.add(own, uses));
            }
            let Some(to) = here.paint[list] else {
                continue;
            };
            let paint = |users: Extent| Edge {
                to,
                times: [users.elements, users.vertices][list],
                nested: true,
            };
            let edge = paint(graph.own[index]);
            graph.edges[index].push(edge);
            if let Some(below) = below {
                let levels = Extent {
                    levels: below.levels,
                    ..Extent::default()
                };
                let below = graph.add(levels, vec![paint(below)]);
                graph.edges[index].push(Edge::once(below, true));
            }
        }
        inherited[index] = here;
    }
    let all = graph.extents(root)[root];
    // `usvg` compares each resource it makes for a user with all the others.
    let compared = all.resources * all.resources / 4.0;
    (all.levels, all.nanoseconds + compared)
}
