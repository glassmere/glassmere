//! Moves what the style sheets of an SVG say into the `style` attributes of its
//! elements, so that `usvg` has no style sheet to apply.
//!
//! `usvg` applies them at a cost that the size of a file does not bound: its CSS
//! parser counts the lines from the start of the text at every value, every
//! rule is tried on every element, and a selector of many parts on every choice
//! of ancestors, so that a file of 1 KB could take minutes. Here a style sheet
//! is read once, an element is tried only on the rules that its id, class or
//! tag picks, each part of a selector at most once on each ancestor, and what
//! is left is counted in [`Steps`].
//!
//! The CSS is read as `simplecss`, the parser of `usvg`, reads it: with what it
//! leaves out, and with the place where it goes on after a mistake. So the
//! picture is the one `usvg` would make.

use crate::ImageError;
use roxmltree::{Document, Node};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};

/// What may still be done for a file, in steps of a few nanoseconds: one for
/// its styles, up to three for parsing it and eight for converting it. The SVGs
/// inside an SVG share those of the file.
pub(crate) struct Steps(AtomicUsize);

impl Steps {
    pub(crate) fn new() -> Self {
        Self(AtomicUsize::new(1 << 30))
    }

    /// Takes `count` steps. False once there are none left.
    pub(crate) fn take(&self, count: usize) -> bool {
        let left = self.0.load(Ordering::Relaxed).saturating_sub(count);
        self.0.store(left, Ordering::Relaxed);
        left > 0
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Declaration<'a> {
    pub(crate) name: &'a str,
    pub(crate) value: &'a str,
    important: bool,
}

/// How a part of a selector is tied to the one before it.
#[derive(Clone, Copy)]
enum Tie {
    /// It is the first one, or anywhere inside it.
    Inside,
    /// `>`
    Child,
    /// `+`
    Next,
}

/// What a part of a selector asks of an element beside its tag.
enum Test<'a> {
    Has(&'a str),
    Is(&'a str, &'a str),
    HasWord(&'a str, &'a str),
    /// The value, or it and a `-` before anything else.
    StartsWith(&'a str, &'a str),
    FirstChild,
    /// A state no element of a picture is in, such as `:hover`.
    Never,
}

struct Part<'a> {
    tie: Tie,
    tag: Option<&'a str>,
    tests: Vec<Test<'a>>,
}

/// One selector of a rule, with the declarations of the rule.
struct Selector<'a> {
    parts: Vec<Part<'a>>,
    declarations: Range<usize>,
}

impl<'a> Selector<'a> {
    /// How many ids, other tests and tags it asks for: the higher one wins.
    fn specificity(&self) -> [u8; 3] {
        let mut counts = [0_u8; 3];
        for part in &self.parts {
            let tests = part.tests.iter().map(|test| match test {
                Test::Has("id")
                | Test::Is("id", _)
                | Test::HasWord("id", _)
                | Test::StartsWith("id", _) => 0,
                _ => 1,
            });
            for kind in tests.chain(part.tag.map(|_| 2)) {
                counts[kind] = counts[kind].saturating_add(1);
            }
        }
        counts
    }

    /// What an element must have to match: an attribute and a word in it, else
    /// a tag, which is `*` for any.
    fn key(&self) -> (&'static str, &'a str) {
        let last = &self.parts[self.parts.len() - 1];
        let mut key = ("", last.tag.unwrap_or("*"));
        for test in &last.tests {
            match *test {
                Test::Is("id", id) => return ("id", id),
                Test::HasWord("class", class) => key = ("class", class),
                _ => {}
            }
        }
        key
    }
}

#[derive(Default)]
struct Sheet<'a> {
    selectors: Vec<Selector<'a>>,
    declarations: Vec<Declaration<'a>>,
}

/// CSS that is still to be read. Each function takes what it is named after from
/// the front. Where that is missing it gives `None`, and what it has read by
/// then is gone, as in `simplecss`.
struct Css<'a> {
    rest: &'a str,
    /// How many terms were asked for. `usvg` goes back to the start at each.
    terms: usize,
}

impl<'a> Css<'a> {
    fn new(rest: &'a str) -> Self {
        Self { rest, terms: 0 }
    }

    fn take(&mut self, len: usize) -> &'a str {
        let (taken, rest) = self.rest.split_at(len);
        self.rest = rest;
        taken
    }

    fn eat(&mut self, token: &str) -> bool {
        let rest = self.rest.strip_prefix(token);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    fn expect(&mut self, token: &str) -> Option<()> {
        self.eat(token).then_some(())
    }

    /// Takes all before the first character that `ends` is true for.
    fn until(&mut self, ends: impl FnMut(char) -> bool) -> &'a str {
        self.take(self.rest.find(ends).unwrap_or(self.rest.len()))
    }

    fn spaces(&mut self) {
        self.until(|c| !matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0c'));
    }

    fn comment(&mut self) -> Option<()> {
        self.expect("/")?;
        self.expect("*")?;
        let end = self.rest.find("*/").map(|end| end + 2);
        self.take(end.unwrap_or(self.rest.len()));
        end.map(|_| ())
    }

    fn spaces_and_comments(&mut self) -> Option<()> {
        self.spaces();
        while self.rest.starts_with("/*") {
            self.comment()?;
            self.spaces();
        }
        Some(())
    }

    fn name(&mut self) -> Option<&'a str> {
        let starts = |c: char| c == '_' || c.is_ascii_alphabetic() || c > '\u{ed}';
        let all = self.rest;
        self.eat("-");
        if self.rest.starts_with(|c| !starts(c)) {
            return None;
        }
        self.until(|c| !(starts(c) || c.is_ascii_digit() || c == '-'));
        Some(&all[..all.len() - self.rest.len()]).filter(|name| !name.is_empty())
    }

    /// The text between two quotes, or a name.
    fn string(&mut self) -> Option<&'a str> {
        if !self.rest.starts_with(['"', '\'']) {
            return self.name();
        }
        let quote = self.take(1);
        let mut escaped = false;
        let text = self.until(|c| {
            let ends = quote.starts_with(c) && !escaped;
            escaped = c == '\\';
            ends
        });
        self.expect(quote)?;
        Some(text)
    }

    /// One colour, number, string, comma, word or function of a value.
    fn term(&mut self) -> Option<()> {
        self.terms += 1;
        match self.rest.chars().next()? {
            '#' => {
                self.take(1);
                if self.name().is_none() {
                    self.until(|c| !c.is_ascii_hexdigit());
                }
            }
            '+' | '-' | '.' | '0'..='9' => {
                self.take(1);
                self.until(|c| !c.is_ascii_digit());
                if self.eat(".") {
                    self.until(|c| !c.is_ascii_digit());
                }
                if !self.eat("%") {
                    // A unit.
                    self.name();
                }
            }
            '"' | '\'' => {
                self.string()?;
            }
            ',' => {
                self.take(1);
            }
            _ => {
                self.name()?;
                if self.rest.starts_with('(') {
                    self.until(|c| c == ')');
                    self.expect(")")?;
                }
            }
        }
        Some(())
    }

    fn declaration(&mut self) -> Option<Declaration<'a>> {
        self.spaces_and_comments()?;
        self.eat("*");
        let name = self.name()?;
        self.spaces_and_comments()?;
        self.expect(":")?;
        self.spaces_and_comments()?;
        let from = self.rest;
        let mut left = from.len();
        while self.term().is_some() {
            left = self.rest.len();
            self.spaces_and_comments()?;
        }
        let value = from[..from.len() - left].trim();
        self.spaces_and_comments()?;
        let mut important = false;
        if self.eat("!") {
            self.spaces_and_comments()?;
            important = self.eat("important");
        }
        self.spaces_and_comments()?;
        while self.eat(";") {
            self.spaces_and_comments()?;
        }
        (!value.is_empty()).then_some(Declaration {
            name,
            value,
            important,
        })
    }

    /// Skips the rest of a block, with the blocks in it.
    fn block(&mut self) {
        let mut inner = 0;
        self.until(|c| {
            match c {
                '{' => inner += 1,
                '}' if inner == 0 => return true,
                '}' => inner -= 1,
                _ => {}
            }
            false
        });
        self.eat("}");
    }

    /// An at-rule, which is skipped, or a rule, which goes into `sheet`.
    fn statement(&mut self, sheet: &mut Sheet<'a>) -> Option<()> {
        if self.eat("@") {
            self.name()?;
            self.until(|c| matches!(c, ';' | '{'));
            if !self.eat(";") && self.eat("{") {
                self.block();
            }
            return Some(());
        }
        let first = sheet.selectors.len();
        loop {
            self.eat(",");
            let parts = self.selector();
            sheet.selectors.extend(parts.map(|parts| Selector {
                parts,
                declarations: 0..0,
            }));
            self.spaces();
            if !self.rest.starts_with(',') {
                break;
            }
        }
        self.until(|c| c == '{');
        self.eat("{");
        let from = sheet.declarations.len();
        while !self.rest.is_empty() && !self.rest.starts_with('}') {
            let Some(declaration) = self.declaration() else {
                self.block();
                break;
            };
            sheet.declarations.push(declaration);
        }
        self.eat("}");
        for selector in &mut sheet.selectors[first..] {
            selector.declarations = from..sheet.declarations.len();
        }
        Some(())
    }

    fn selector(&mut self) -> Option<Vec<Part<'a>>> {
        let mut parts: Vec<Part> = Vec::new();
        // How the next part is tied, where there has to be one.
        let mut tie = Some(Tie::Inside);
        while let Some(next) = self.rest.chars().next() {
            let part = |tie, tag| Part {
                tie,
                tag,
                tests: Vec::new(),
            };
            match next {
                '*' => {
                    parts.push(part(tie.take()?, None));
                    self.take(1);
                }
                '#' | '.' | '[' | ':' => {
                    parts.extend(tie.take().map(|tie| part(tie, None)));
                    let test = self.test()?;
                    parts.last_mut()?.tests.push(test);
                }
                '>' | '+' if tie.is_some() => return None,
                '>' => {
                    self.take(1);
                    tie = Some(Tie::Child);
                }
                '+' => {
                    self.take(1);
                    tie = Some(Tie::Next);
                }
                ' ' | '\t' | '\n' | '\r' | '\x0c' => {
                    self.spaces();
                    if tie.is_none() {
                        while self.rest.starts_with('/') {
                            self.comment()?;
                            self.spaces();
                        }
                        if !self.rest.is_empty() && !self.rest.starts_with(['>', '+', ',', '{']) {
                            tie = Some(Tie::Inside);
                        }
                    }
                }
                '/' if self.rest.starts_with("/*") => self.comment()?,
                '/' | ',' | '{' => break,
                _ => {
                    let tag = self.name()?;
                    parts.push(part(tie.take()?, Some(tag)));
                }
            }
        }
        tie.is_none().then_some(parts)
    }

    fn test(&mut self) -> Option<Test<'a>> {
        let kind = self.take(1);
        let name = self.name()?;
        Some(match kind {
            "#" => Test::Is("id", name),
            "." => Test::HasWord("class", name),
            "[" => {
                let test = if self.eat("=") {
                    Test::Is(name, self.string()?)
                } else if self.eat("~") {
                    self.expect("=")?;
                    Test::HasWord(name, self.string()?)
                } else if self.eat("|") {
                    self.expect("=")?;
                    Test::StartsWith(name, self.string()?)
                } else {
                    Test::Has(name)
                };
                self.expect("]")?;
                test
            }
            _ => match name {
                "first-child" => Test::FirstChild,
                "link" | "visited" | "hover" | "active" | "focus" => Test::Never,
                "lang" => {
                    self.expect("(")?;
                    let language = self.until(|c| c == ')').trim();
                    self.expect(")")?;
                    if language.is_empty() {
                        return None;
                    }
                    Test::Never
                }
                _ => return None,
            },
        })
    }
}

/// The declarations of a `style` attribute, up to the first mistake.
pub(crate) fn declarations(style: &str) -> impl Iterator<Item = Declaration<'_>> {
    let mut css = Css::new(style);
    std::iter::from_fn(move || css.declaration())
}

/// How much `usvg` reads for a `style` attribute.
fn cost(style: &str) -> usize {
    let mut css = Css::new(style);
    while css.declaration().is_some() {}
    css.terms.saturating_mul(style.len())
}

/// The elements of a document, as selectors see them.
struct Elements<'a, 'input, 's> {
    /// By the id of a node: the element before it in its parent.
    before: Vec<Option<Node<'a, 'input>>>,
    steps: &'s Steps,
}

impl<'a, 'input> Elements<'a, 'input, '_> {
    /// Whether `selector` matches `node`. False when the steps run out.
    fn matches(&self, selector: &Selector, node: Node<'a, 'input>) -> bool {
        // All that can stand for the part at hand, the innermost first. Each is
        // an ancestor of `node`, or a sibling of one or of `node`, so what is
        // around the innermost is around the others.
        let mut found = vec![node];
        for (index, part) in selector.parts.iter().enumerate().rev() {
            found.retain(|node| self.fits(part, *node));
            if index == 0 || found.is_empty() {
                break;
            }
            found = match part.tie {
                Tie::Inside => found[0].ancestors().skip(1).collect(),
                Tie::Child => found.iter().filter_map(Node::parent).collect(),
                Tie::Next => found.iter().filter_map(|node| self.before(node)).collect(),
            };
            found.retain(Node::is_element);
        }
        !found.is_empty()
    }

    fn before(&self, node: &Node) -> Option<Node<'a, 'input>> {
        self.before[node.id().get_usize()]
    }

    fn fits(&self, part: &Part, node: Node) -> bool {
        let attribute = |name| {
            let value = node.attribute(name);
            let read = 10 + node.attributes().len() + value.map_or(0, str::len);
            self.steps.take(read).then_some(value).flatten()
        };
        self.steps.take(50)
            && part.tag.is_none_or(|tag| tag == node.tag_name().name())
            && part.tests.iter().all(|test| match *test {
                Test::Has(name) => attribute(name).is_some(),
                Test::Is(name, value) => attribute(name) == Some(value),
                Test::HasWord(name, word) => {
                    attribute(name).is_some_and(|value| value.split(' ').any(|part| part == word))
                }
                Test::StartsWith(name, start) => attribute(name)
                    .and_then(|value| value.strip_prefix(start))
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('-')),
                Test::FirstChild => self.steps.take(10) && self.before(&node).is_none(),
                Test::Never => false,
            })
    }
}

/// What to write, and in place of what, for the attribute `name` of `node` to
/// have the value `value`.
fn attribute(text: &str, node: Node, name: &str, value: &str) -> (Range<usize>, String) {
    let mut escaped = String::with_capacity(value.len());
    for c in value.chars() {
        if matches!(c, '&' | '<' | '"' | '\'' | '\t' | '\n' | '\r') {
            write!(escaped, "&#{};", u32::from(c)).expect("a string takes all");
        } else {
            escaped.push(c);
        }
    }
    if let Some(attribute) = node.attribute_node(name) {
        let Range { start, end } = attribute.range();
        let quote = text[start..].find(['"', '\'']).unwrap_or(0);
        return (start + quote + 1..end - 1, escaped);
    }
    let start = node.range().start;
    let tag = text[start..].find([' ', '\t', '\r', '\n', '/', '>']);
    let end = start + tag.unwrap_or(0);
    (end..end, format!(" {name}=\"{escaped}\""))
}

/// The document `text`, which `xml` was read from, with its style sheets
/// applied, or `None` when they change nothing.
pub(crate) fn applied(
    text: &str,
    xml: &Document,
    steps: &Steps,
) -> Result<Option<String>, ImageError> {
    let too_long = || {
        ImageError::TooLarge(
            "not a supported image: the styles of the SVG take too long to apply".into(),
        )
    };
    let mut edits = Vec::new();
    let mut sources = Vec::new();
    for style in xml.descendants().filter(|node| node.has_tag_name("style")) {
        let kind = style.attribute("type").unwrap_or("");
        if kind.is_empty() || kind.eq_ignore_ascii_case("text/css") {
            let texts = style.children().filter(Node::is_text);
            sources.push(texts.filter_map(|child| child.text()).collect::<String>());
            // Of no type that `usvg` reads.
            edits.push(attribute(text, style, "type", "-"));
        }
    }
    let mut sheet = Sheet::default();
    for source in &sources {
        let mut css = Css::new(source);
        while css.spaces_and_comments().is_some() && !css.rest.is_empty() {
            let count = sheet.selectors.len();
            css.statement(&mut sheet);
            // For the room they take.
            if !steps.take(1000 * (sheet.selectors.len() - count)) {
                return Err(too_long());
            }
        }
    }
    sheet
        .selectors
        .retain(|selector| !selector.declarations.is_empty());
    sheet.selectors.sort_by_cached_key(Selector::specificity);
    let mut selectors: HashMap<_, Vec<usize>> = HashMap::new();
    for (index, selector) in sheet.selectors.iter().enumerate() {
        selectors.entry(selector.key()).or_default().push(index);
    }

    let mut before = vec![None; xml.descendants().len()];
    for parent in xml.descendants() {
        let mut last = None;
        for child in parent.children().filter(Node::is_element) {
            before[child.id().get_usize()] = last.replace(child);
        }
    }
    let elements = Elements { before, steps };
    for node in xml.descendants().filter(Node::is_element) {
        let mut classes: Vec<&str> = node
            .attribute("class")
            .map_or_else(Vec::new, |class| class.split(' ').collect());
        classes.sort_unstable();
        classes.dedup();
        let keys = classes.into_iter().map(|class| ("class", class));
        let keys = keys.chain(node.attribute("id").map(|id| ("id", id)));
        let mut picked: Vec<usize> = keys
            .chain([("", node.tag_name().name()), ("", "*")])
            .filter_map(|key| selectors.get(&key))
            .flatten()
            .copied()
            .collect();
        if !steps.take(picked.len()) {
            return Err(too_long());
        }
        picked.sort_unstable();
        picked.retain(|&index| elements.matches(&sheet.selectors[index], node));

        let own = node.attribute("style").unwrap_or("");
        let mut style = String::new();
        let matched = picked
            .iter()
            .flat_map(|&index| &sheet.declarations[sheet.selectors[index].declarations.clone()])
            .copied();
        for declaration in matched.chain(declarations(own).filter(|_| !picked.is_empty())) {
            let important = if declaration.important {
                "!important"
            } else {
                ""
            };
            let from = style.len();
            style.extend([declaration.name, ":", declaration.value, important, ";"]);
            // It is written to the document, and read again.
            if !steps.take(16 * (style.len() - from)) {
                return Err(too_long());
            }
        }
        if !steps.take(cost(if picked.is_empty() { own } else { &style })) {
            return Err(too_long());
        }
        if !picked.is_empty() {
            edits.push(attribute(text, node, "style", &style));
        }
    }
    if edits.is_empty() {
        return Ok(None);
    }
    edits.sort_by_key(|(place, _)| place.start);
    let mut written = String::with_capacity(text.len());
    let mut from = 0;
    for (place, new) in edits {
        written += &text[from..place.start];
        written += &new;
        from = place.end;
    }
    Ok(Some(written + &text[from..]))
}
