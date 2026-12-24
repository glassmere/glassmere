//! Changes to a markup file's text, placed by the spans of its parsed tree.
//!
//! Each returns the whole new text. The caller parses it again before
//! keeping it, so a change that breaks the file is never written.
use glassmere::markup::Element;

/// The white space the element's line starts with.
fn indent<'a>(source: &'a str, element: &Element) -> &'a str {
    let line = source[..element.span.start]
        .rfind('\n')
        .map_or(0, |at| at + 1);
    let text = &source[line..element.span.start];
    &text[..text.len() - text.trim_start().len()]
}

fn replace(source: &str, range: std::ops::Range<usize>, with: &str) -> String {
    format!("{}{with}{}", &source[..range.start], &source[range.end..])
}

/// The line break the file uses.
fn newline(source: &str) -> &'static str {
    if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

/// One level of indentation as the file has it.
fn unit(source: &str) -> &'static str {
    if source.lines().any(|line| line.starts_with('\t')) {
        "\t"
    } else {
        "    "
    }
}

/// Removes `range`, and its whole line when nothing else is on it.
fn remove(source: &str, mut range: std::ops::Range<usize>) -> String {
    let after = &source[range.end..];
    let trailing = after.len() - after.trim_start_matches([' ', '\t']).len();
    if after[trailing..].starts_with(';') {
        range.end += trailing + 1;
    }
    // A byte order mark is not something else on the first line.
    let top = source.len() - source.trim_start_matches('\u{feff}').len();
    let line_start = source[..range.start].rfind('\n').map_or(top, |at| at + 1);
    let line_end = source[range.end..]
        .find('\n')
        .map_or(source.len(), |at| range.end + at);
    if source[line_start..range.start].trim().is_empty()
        && source[range.end..line_end].trim().is_empty()
    {
        range = line_start..(line_end + 1).min(source.len());
    } else {
        let after = &source[range.end..];
        range.end += after.len() - after.trim_start_matches([' ', '\t']).len();
    }
    replace(source, range, "")
}

/// Sets the value of a property the element has, or gives it the property.
#[must_use]
pub fn set_property(source: &str, element: &Element, name: &str, value: &str) -> String {
    // Of a property written twice, the last counts.
    if let Some(property) = element
        .properties
        .iter()
        .rev()
        .find(|property| property.name == name)
    {
        return replace(source, property.value_span.clone(), value);
    }
    let Some(body) = &element.body else {
        return replace(
            source,
            element.span.end..element.span.end,
            &format!(" {{ {name}: {value} }}"),
        );
    };
    // A body whose opening line holds something is not given a line before it:
    // the new property would run into what stands there.
    let opening = source[body.clone()].split('\n').next().unwrap_or_default();
    if source[body.clone()].contains('\n') && opening.trim().is_empty() {
        let inner = format!(
            "{}{}{}{name}: {value}",
            newline(source),
            indent(source, element),
            unit(source)
        );
        replace(source, body.start..body.start, &inner)
    } else {
        replace(
            source,
            body.start..body.start,
            &format!(" {name}: {value};"),
        )
    }
}

/// Removes the property called `name` from the element, with a `;` after it and
/// with its line when nothing else is on it, each time it is written. The text is
/// returned unchanged if the element has no such property.
#[must_use]
pub fn remove_property(source: &str, element: &Element, name: &str) -> String {
    // From the last, so that the places before it stay where they are.
    element
        .properties
        .iter()
        .rev()
        .filter(|property| property.name == name)
        .fold(source.to_owned(), |text, property| {
            remove(&text, property.span.clone())
        })
}

/// Sets the text after the element's name to `text`, written between new quotes exactly
/// as it is given: it is the text as it stands in the file, so a quote in it is written
/// `\"`, a backslash `\\` and a newline `\n`, and `{name}` is a value. The text of an
/// element read back from the file (`Text::raw`) is therefore what leaves it unchanged.
/// A quote with no backslash before it ends the text there, and a line break in it is
/// not allowed: the caller parses the result again before keeping it.
#[must_use]
pub fn set_text(source: &str, element: &Element, text: &str) -> String {
    let quoted = format!("\"{text}\"");
    match &element.text {
        Some(text) => replace(source, text.span.clone(), &quoted),
        None => {
            let at = header_end(element);
            replace(source, at..at, &format!(" {quoted}"))
        }
    }
}

/// Where the element's name and class end.
fn header_end(element: &Element) -> usize {
    element.span.start
        + element.kind.len()
        + element.class.as_ref().map_or(0, |class| class.len() + 1)
}

/// Sets the class after the element's name. An empty one removes it.
#[must_use]
pub fn set_class(source: &str, element: &Element, class: &str) -> String {
    let start = element.span.start + element.kind.len();
    let class = class.trim().trim_start_matches('.');
    let with = if class.is_empty() {
        String::new()
    } else {
        format!(".{class}")
    };
    replace(source, start..header_end(element), &with)
}

/// Removes the element, with a `;` after it and with its whole line when
/// nothing else is on it.
#[must_use]
pub fn remove_element(source: &str, element: &Element) -> String {
    remove(source, element.span.clone())
}

/// Puts `snippet` in the element as its last child.
#[must_use]
pub fn add_child(source: &str, element: &Element, snippet: &str) -> String {
    let outer = indent(source, element);
    let (nl, unit) = (newline(source), unit(source));
    let Some(body) = &element.body else {
        return replace(
            source,
            element.span.end..element.span.end,
            &format!(" {{{nl}{outer}{unit}{snippet}{nl}{outer}}}"),
        );
    };
    let content = &source[body.clone()];
    let end = body.start + content.trim_end().len();
    // A body on one line gets its closing brace on a line of its own.
    let closing = if content.contains('\n') {
        source[end..body.end].to_owned()
    } else {
        format!("{nl}{outer}")
    };
    replace(
        source,
        end..body.end,
        &format!("{nl}{outer}{unit}{snippet}{closing}"),
    )
}

/// Puts `snippet` after the element, as its next sibling.
#[must_use]
pub fn add_after(source: &str, element: &Element, snippet: &str) -> String {
    // The span may take in the blanks after the element.
    let written = source[element.span.clone()].trim_end();
    let mut at = element.span.start + written.len();
    // A comment that ends the line stays with the element it follows.
    let line = source[at..].split('\n').next().unwrap_or_default();
    let rest = line.trim_start();
    let rest = rest.strip_prefix(';').unwrap_or(rest).trim_start();
    if rest.is_empty() || rest.starts_with("//") {
        at += line.trim_end().len();
    }
    replace(
        source,
        at..at,
        &format!("{}{}{snippet}", newline(source), indent(source, element)),
    )
}

/// Swaps the element with the sibling written before or after it.
#[must_use]
pub fn swap(source: &str, first: &Element, second: &Element) -> String {
    let (first, second) = if first.span.start < second.span.start {
        (first, second)
    } else {
        (second, first)
    };
    // A span can end with the blank after its element; that stays in place.
    let trimmed = |element: &Element| {
        let start = element.span.start;
        start..start + source[element.span.clone()].trim_end().len()
    };
    let (first, second) = (trimmed(first), trimmed(second));
    let between = &source[first.end..second.start];
    format!(
        "{}{}{}{}{}",
        &source[..first.start],
        &source[second.clone()],
        if between.is_empty() { " " } else { between },
        &source[first],
        &source[second.end..]
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere::markup::{Markup, Node};

    const SOURCE: &str = "column {\n    padding: 12\n    label.title \"Hi\"\n    row { gap: 8; button \"Go\" { on-click: go } }\n    spacer\n}\n";

    /// The element whose source starts with `start`.
    fn find(source: &str, start: &str) -> Element {
        fn walk<'a>(nodes: &'a [Node], out: &mut Vec<&'a Element>) {
            for node in nodes {
                if let Node::Element(element) = node {
                    out.push(element);
                    walk(&element.children, out);
                }
            }
        }
        let markup = Markup::parse(source).unwrap();
        let mut all = Vec::new();
        walk(markup.nodes(), &mut all);
        all.into_iter()
            .find(|element| source[element.span.clone()].starts_with(start))
            .unwrap()
            .clone()
    }

    /// Every edit has to leave a file that still parses.
    fn checked(text: String) -> String {
        Markup::parse(&text).unwrap_or_else(|error| panic!("{error}\n{text}"));
        text
    }

    #[test]
    fn properties_are_set_added_and_removed() {
        let column = find(SOURCE, "column");
        let text = checked(set_property(SOURCE, &column, "padding", "20"));
        assert!(text.starts_with("column {\n    padding: 20\n"));
        let text = checked(set_property(SOURCE, &column, "gap", "4"));
        assert!(text.starts_with("column {\n    gap: 4\n    padding: 12\n"));
        let text = checked(remove_property(SOURCE, &column, "padding"));
        assert!(text.starts_with("column {\n    label.title"));

        let row = find(SOURCE, "row");
        let text = checked(set_property(SOURCE, &row, "padding", "2"));
        assert!(text.contains("row { padding: 2; gap: 8; button"));
        let text = checked(remove_property(SOURCE, &row, "gap"));
        assert!(text.contains("row { button \"Go\""));

        let spacer = find(SOURCE, "spacer");
        let text = checked(set_property(SOURCE, &spacer, "grow", "2"));
        assert!(text.contains("    spacer { grow: 2 }\n"));
    }

    #[test]
    fn text_and_class_are_set() {
        let label = find(SOURCE, "label");
        let text = checked(set_text(SOURCE, &label, "Say \\\"hi\\\" to {name}"));
        assert!(text.contains(r#"label.title "Say \"hi\" to {name}""#));
        let text = checked(set_class(SOURCE, &label, "muted"));
        assert!(text.contains("label.muted \"Hi\""));
        let text = checked(set_class(SOURCE, &label, ""));
        assert!(text.contains("    label \"Hi\""));
        let column = find(SOURCE, "column");
        let text = checked(set_class(SOURCE, &column, "page"));
        assert!(text.starts_with("column.page {"));
    }

    #[test]
    fn elements_are_added_removed_and_swapped() {
        let column = find(SOURCE, "column");
        let text = checked(add_child(SOURCE, &column, "label \"New\""));
        assert!(
            text.ends_with("    spacer\n    label \"New\"\n}\n"),
            "{text}"
        );

        let row = find(SOURCE, "row");
        let text = checked(add_child(SOURCE, &row, "label \"New\""));
        assert!(
            text.contains("{ on-click: go }\n        label \"New\"\n    }\n"),
            "{text}"
        );

        let bare = "column {\n    box\n}\n";
        let text = checked(add_child(bare, &find(bare, "box"), "label \"x\""));
        assert!(
            text.contains("    box {\n        label \"x\"\n    }\n"),
            "{text}"
        );
        let spacer = find(SOURCE, "spacer");

        let label = find(SOURCE, "label");
        let text = checked(remove_element(SOURCE, &label));
        assert!(text.starts_with("column {\n    padding: 12\n    row {"));
        let text = checked(add_after(SOURCE, &label, "label \"Next\""));
        assert!(text.contains("    label.title \"Hi\"\n    label \"Next\"\n    row"));

        let text = checked(swap(SOURCE, &spacer, &label));
        assert!(text.contains("    spacer\n    row {"), "{text}");
        assert!(text.ends_with("    label.title \"Hi\"\n}\n"), "{text}");

        // Nothing need stand between a quote and the next element.
        let joined = "column {label \"Hi\"spacer}";
        let (label, spacer) = (find(joined, "label"), find(joined, "spacer"));
        let text = checked(swap(joined, &label, &spacer));
        assert_eq!(text, "column {spacer label \"Hi\"}");
    }
}
