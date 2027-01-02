//! A small text format for named style classes and theme tokens, described on
//! [`StyleSheet`].
use crate::animation::{Easing, Effect, Transform, Transition};
use crate::collections::HashMap;
// Needed where `core` lacks the method (the MSRV); unused where `core` has it.
#[cfg(not(feature = "std"))]
#[allow(
    unused_imports,
    reason = "newer compilers have these float methods in `core`; older ones, down to the MSRV, need the trait"
)]
use crate::float::FloatExt as _;
use crate::style::template_areas;
use crate::{
    Align, AutoFlow, CoreError, GridArea, Justify, Length, Paint, Style, TextDecoration,
    TextOverflow, Theme, Track, TrackSize,
};
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::time::Duration;
use glassmere_scene::{Color, Corners, FontFamily, TextAlign, TextWrap};

/// A parsed stylesheet: named style classes, an optional base theme and
/// theme token overrides. [`StyleSheet::parse`] reads the text format below,
/// and `StyleSheet::default()` is an empty sheet.
///
/// # Format
///
/// ```text
/// // comments start with //
/// theme dark            // optional base; tokens overlay whichever theme is active
/// token accent #1a9c8f
///
/// class primary {
///     background: #1a9c8f
///     foreground: #ffffff
///     padding: 12
///     radius: 8
///     font-size: 16
///     font-weight: 700
///     hover.background: #22b0a0
///     pressed.background: #157d72
/// }
/// class danger extends primary { background: #c0392b }
/// ```
///
/// `--name: value` declares a variable that any later value can use as
/// `var(--name)` or `var(--name, fallback)`; a variable may use the ones above
/// it. A class may nest `&:hover`, `&:pressed`, `&:focused` and `&:disabled`
/// blocks, which set that state's properties, and `&.name` blocks, which are
/// the class `card.name` extending the class they are in:
///
/// ```text
/// --brand: #1a9c8f
/// class card {
///     background: var(--brand)
///     &:hover { background: #22b0a0 }
///     &.selected { foreground: #ffffff }   // the class `card.selected`
/// }
/// ```
///
/// `theme` is `dark` or `light`. A `token` line names one of
/// [`TOKENS`](crate::TOKENS). `extends` starts a class from one defined above
/// it. `//` starts a comment. One property per line, or several separated by
/// `;`.
///
/// # Properties
///
/// | Group | Properties |
/// | --- | --- |
/// | Size | `width`, `height`, `min-width`, `max-width`, `min-height`, `max-height` (`auto`, `50%`, `120`), `aspect-ratio` (`auto` for none), `grow`, `shrink`, `basis`, `flex` |
/// | Spacing | `padding`, `padding-top`, `padding-right`, `padding-bottom`, `padding-left`, `margin`, `margin-top`, `margin-right`, `margin-bottom`, `margin-left`, `gap`, `row-gap`, `column-gap` (`gap` sets both) |
/// | Border and shape | `border`, `border-width`, `border-color`, `border-top-width`, `border-right-width`, `border-bottom-width`, `border-left-width`, `radius` (one to four numbers, as CSS's `border-radius` reads them), `radius-top-left`, `radius-top-right`, `radius-bottom-right`, `radius-bottom-left`, `shadow`, `gradient` |
/// | Alignment | `align-items`, `align-self`, `justify-self` (`start`, `center`, `end`, `stretch`, `baseline`; the two `-self` ones also `auto`), `align-content`, `justify-content` (`start`, `center`, `end`, `stretch`, `space-between`, `space-around`, `space-evenly`) |
/// | Flow | `wrap-items`, `reverse`, `blocks-pointer`, `overflow` (`visible`, `hidden`), `visibility` (`visible`, `hidden`), `z-index`, `scroll-fade` (`40 #222222`, `none`), `direction` (`ltr`, `rtl`) |
/// | Grid | `columns`, `rows`, `auto-columns`, `auto-rows` (`120 50% 1fr auto minmax(100, 1fr) repeat(3, 1fr) repeat(auto-fill, minmax(120, 1fr))`), `auto-flow` (`row`, `column`, `row dense`, `column dense`), `areas` (`"header header" "nav main"`, `.` for an empty cell), `area` (`column row [colspan rowspan]`, `auto` for a line left to auto-flow, or the name of an area) |
/// | Colour | `background`, `foreground` (`#rrggbb` or `#rrggbbaa`), `accent-color` (a colour as those, or `auto` for the theme's `accent`) |
/// | Image | `background-image` (`url(panel.png)`, relative to the sheet's file once the host has called `rebase`, or `none`), `background-fit` (`cover`, `contain`, `fill`, `none`), `background-slice` (nine-slice insets in image pixels: one number, `vertical horizontal`, or `top right bottom left`; `none`), `background-tint` (`foreground`, a colour, `none`) |
/// | Text | `font-size`, `font-weight`, `font-family` (`sans`, `serif`, `monospace`, `"Name"`), `italic`, `line-height`, `letter-spacing`, `text-align` (`start`, `center`, `end`, `justify`), `text-decoration` (`none`, `underline`, `line-through`), `text-overflow` (`clip`, `ellipsis`), `wrap` (`word`, `none`) |
/// | Motion | `opacity`, `translate` (`x y`), `scale` (`factor` or `x y`), `rotate` (clockwise degrees), `transition` and `layout-transition` (`150ms ease-out [delay]`; easings `linear`, `ease-in`, `ease-out`, `ease-in-out`, `cubic-bezier(x1, y1, x2, y2)`), and `opacity`, `translate`, `scale`, `rotate` and `transition` with the prefix `enter-` or `exit-` |
/// | States | `hover.`, `pressed.`, `focused.` and `disabled.` before `background`, `foreground`, `radius`, `opacity`, `translate`, `scale` or `rotate` |
///
/// [`Style::set_property`] takes the same names and values as a line of a
/// class. `docs/styling.md` in the repository describes the values of each.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StyleSheet {
    /// Base theme declared by the sheet, applied when the sheet is installed.
    pub theme: Option<Theme>,
    /// Token overrides applied on top of whichever theme is active.
    pub tokens: Vec<(String, Color)>,
    classes: HashMap<String, Style>,
}

/// Why [`StyleSheet::parse`] rejected a sheet: the first problem found, with
/// the line it is on.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct StyleSheetError {
    /// Line of the sheet the problem is on, counting from 1. A class that is
    /// never closed is reported on the last line of the sheet.
    pub line: usize,
    /// What is wrong, in a sentence; [`Display`](core::fmt::Display) puts the
    /// line in front of it.
    pub message: String,
}

impl core::fmt::Display for StyleSheetError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}
impl core::error::Error for StyleSheetError {}

impl StyleSheet {
    /// The style of the class called `name`, or `None` when the sheet has no
    /// such class. A nested block `&.selected` in `card` is the class
    /// `card.selected`.
    #[must_use]
    pub fn class(&self, name: &str) -> Option<&Style> {
        self.classes.get(name)
    }

    /// Adds `style` as the class `name`, replacing a class of that name.
    pub fn insert(&mut self, name: impl Into<String>, style: Style) {
        self.classes.insert(name.into(), style);
    }

    /// Resolves relative `background-image` files against `directory`, the
    /// folder of the sheet's own file. Hosts call this after parsing.
    #[cfg(feature = "std")]
    pub fn rebase(&mut self, directory: &std::path::Path) {
        for style in self.classes.values_mut() {
            if let Some(background) = &mut style.background_image
                && let crate::ImageSource::File(path) = &mut background.source
                && path.is_relative()
            {
                *path = directory.join(&*path);
            }
        }
    }

    /// Every class in the sheet with its name, in no particular order.
    pub fn classes(&self) -> impl Iterator<Item = (&str, &Style)> {
        self.classes
            .iter()
            .map(|(name, style)| (name.as_str(), style))
    }

    /// The sheet's base theme, or `current`, with the sheet's tokens applied.
    #[must_use]
    pub fn apply_to(&self, current: &Theme) -> Theme {
        let base = self.theme.as_ref().unwrap_or(current);
        self.apply_tokens_to(base)
    }

    /// `current` with the sheet's tokens applied, whatever base theme the
    /// sheet names.
    pub(crate) fn apply_tokens_to(&self, current: &Theme) -> Theme {
        let mut theme = current.clone();
        for (name, color) in &self.tokens {
            theme.set_token(name, *color);
        }
        theme
    }

    /// Parses a sheet from its text.
    ///
    /// # Errors
    ///
    /// Returns the first error, with its line, and no partial sheet: an
    /// unknown property or state, a value that does not parse, an unclosed
    /// block, a variable used before it is declared, a value of more than
    /// 65,536 bytes once its `var()` calls are replaced, variables that hold
    /// more than 1 MiB together, or rules or `var()` fallbacks nested more
    /// than 16 levels deep.
    ///
    /// # Panics
    ///
    /// Panics only through a bug in this crate: it closes a block it has just
    /// seen open.
    pub fn parse(text: &str) -> Result<Self, StyleSheetError> {
        // An editor may save a UTF-8 byte order mark that is not part of the text.
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut sheet = Self::default();
        let mut current: Option<Open> = None;
        let mut variables = Variables::default();
        let fail = |line: usize, message: String| Err(StyleSheetError { line, message });
        for (index, raw) in text.lines().enumerate() {
            let line = index + 1;
            let content = without_comment(raw).trim();
            if content.is_empty() {
                continue;
            }
            if let Some(open) = current.as_mut() {
                // Only a line with a brace of a nested rule, or inside one,
                // needs more than `properties` and a closing `}`.
                let closed = if open.scopes.is_empty() && !braces(content).any(|(_, b)| b == '{') {
                    let body = content.strip_suffix('}');
                    open.properties(body.unwrap_or(content), line, &variables)?;
                    body.is_some()
                } else {
                    read_nested(open, content, line, &variables)?
                };
                if closed {
                    current.take().unwrap().finish(&mut sheet.classes)?;
                }
                continue;
            }
            if content.starts_with("--") {
                declare(content, line, &mut variables)?;
                continue;
            }
            let mut words = content.split_whitespace();
            match words.next() {
                Some("theme") => {
                    sheet.theme = Some(match words.next() {
                        Some("dark") => Theme::dark(),
                        Some("light") => Theme::light(),
                        other => {
                            return fail(
                                line,
                                format!("unknown theme {other:?}; use dark or light"),
                            );
                        }
                    });
                }
                Some("token") => {
                    let resolved = substitute(&content["token".len()..], &variables, None)
                        .map_err(|message| StyleSheetError { line, message })?;
                    let mut words = resolved.split_whitespace();
                    let (Some(name), Some(value)) = (words.next(), words.next()) else {
                        return fail(line, "expected `token name #rrggbb`".into());
                    };
                    let color =
                        color(value).map_err(|message| StyleSheetError { line, message })?;
                    if !crate::TOKENS.contains(&name) {
                        return fail(line, format!("unknown token `{name}`"));
                    }
                    sheet.tokens.push((name.to_owned(), color));
                }
                Some("class") => {
                    let header = &content["class".len()..];
                    open_class(header, line, &mut sheet.classes, &variables, &mut current)?;
                }
                Some(other) => {
                    return fail(line, format!("unknown directive `{other}`"));
                }
                None => {}
            }
        }
        if let Some(open) = current {
            return fail(
                text.lines().count(),
                format!("class `{}` is missing `}}`", open.name),
            );
        }
        Ok(sheet)
    }
}

/// `line` up to its `//` comment. A `//` between quotes or parentheses, as in
/// `url(art//panel.png)`, is part of the value. One that is never closed
/// protects nothing: such a line loaded with its comment cut off.
fn without_comment(line: &str) -> &str {
    let (mut quoted, mut depth) = (false, 0usize);
    let mut before = ' ';
    // Found once: looking ahead from every `//` takes quadratic time.
    let (last_quote, last_paren) = (line.rfind('"'), line.rfind(')'));
    for (at, ch) in line.char_indices() {
        match ch {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth = depth.saturating_sub(1),
            '/' if before == '/' => {
                let inside = quoted && last_quote > Some(at) || depth > 0 && last_paren > Some(at);
                if !inside {
                    return &line[..at - 1];
                }
            }
            _ => {}
        }
        before = ch;
    }
    line
}

/// Opens the class a line of the sheet names: `text` is what follows `class`
/// on it. A class that is complete on the line is added to `classes`, one that
/// is not becomes the `current` one.
fn open_class(
    text: &str,
    line: usize,
    classes: &mut HashMap<String, Style>,
    variables: &Variables,
    current: &mut Option<Open>,
) -> Result<(), StyleSheetError> {
    read_header(text, true, line, classes, variables, current).or_else(|error| {
        // A sheet may hold `a{x: y }` whose body does not read: it loads as a
        // class with all of `a{x:` for its name, as it did in 0.2.1.
        read_header(text, false, line, classes, variables, current).map_err(|_| error)
    })
}

/// `open_class`, where a brace ends the header only if `brace_ends` says so.
fn read_header(
    text: &str,
    brace_ends: bool,
    line: usize,
    classes: &mut HashMap<String, Style>,
    variables: &Variables,
    current: &mut Option<Open>,
) -> Result<(), StyleSheetError> {
    let fail = |message: String| StyleSheetError { line, message };
    // A brace after `name` or `name extends base` ends the header, with a space
    // before it or without. Any other header may do without one.
    let (header, body) = match text.split_once('{') {
        Some((header, body))
            if brace_ends
                && matches!(
                    header.split_whitespace().collect::<Vec<_>>()[..],
                    [_] | [_, "extends", _]
                ) =>
        {
            (header, Some(body.trim().trim_start_matches('{').trim()))
        }
        _ => (text, None),
    };
    let mut words = header.split_whitespace();
    let name = words
        .next()
        .ok_or_else(|| fail("expected a class name".into()))?;
    let name = name.trim_end_matches('{').to_owned();
    let mut style = Style::default();
    let mut rest: Vec<&str> = words.collect();
    if rest.first() == Some(&"extends") {
        let Some(base) = rest.get(1) else {
            return Err(fail("expected a base class after `extends`".into()));
        };
        let base = base.trim_end_matches('{');
        style = classes
            .get(base)
            .cloned()
            .ok_or_else(|| fail(format!("unknown base class `{base}`")))?;
        rest.drain(..2);
    }
    let joined = rest.join(" ");
    let inline = body.unwrap_or_else(|| {
        let joined = joined.trim();
        joined.strip_prefix('{').unwrap_or(joined).trim()
    });
    let mut open = Open::new(name, style);
    if braces(inline).any(|(_, b)| b == '{') {
        if read_nested(&mut open, inline, line, variables)? {
            open.finish(classes)?;
        } else {
            *current = Some(open);
        }
    } else if let Some(body) = inline.strip_suffix('}') {
        open.properties(body, line, variables)?;
        open.finish(classes)?;
    } else if body.is_some() || inline.is_empty() {
        open.properties(inline, line, variables)?;
        *current = Some(open);
    } else {
        return Err(fail("class bodies start with `{` on the same line".into()));
    }
    Ok(())
}

impl Style {
    /// Sets one property the way a line of a stylesheet class does:
    /// `set_property("padding", "12")`, `set_property("hover.background",
    /// "#22b0a0")`.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::Property`], whose text says what was wrong with the
    /// name or the value; the style is as it was then.
    pub fn set_property(&mut self, name: &str, value: &str) -> Result<(), CoreError> {
        // On a copy, as some properties start to change the style before they
        // read the value.
        let mut changed = self.clone();
        apply(&mut changed, name.trim(), value.trim()).map_err(CoreError::Property)?;
        *self = changed;
        Ok(())
    }

    /// Whether `name` is a property that [`Style::set_property`] knows, such
    /// as `padding` or `hover.background`, whatever the value.
    pub fn is_property(name: &str) -> bool {
        let name = name.trim();
        if let Some((state, property)) = name.split_once('.') {
            return STATES.contains(&state) && STATE_PROPERTIES.contains(&property);
        }
        // A group answers `Ok(false)` for a key that is not its own before it
        // reads the value.
        let mut style = Style::default();
        GROUPS
            .iter()
            .any(|group| !matches!(group(&mut style, name, ""), Ok(false)))
    }
}

/// Variables by name, with `--`, and their values with every `var()` resolved.
#[derive(Default)]
struct Variables {
    values: HashMap<String, String>,
    /// The bytes of all the values.
    bytes: usize,
}

/// How deep nested rules, and the fallbacks of `var()`, may go.
const MAX_DEPTH: usize = 16;

/// The longest a value may be once its `var()` calls are replaced. A variable
/// that uses another twice doubles it, so a short sheet could ask for gigabytes.
const MAX_VALUE: usize = 64 * 1024;

/// The most all the variables may hold together. Without it, a line that
/// copies a 64 KiB variable stores another 64 KiB.
const MAX_VARIABLES: usize = 1024 * 1024;

/// The states a nested `&:state` block can set, as in `hover.background`.
const STATES: [&str; 4] = ["hover", "pressed", "focused", "disabled"];

/// What a state can set, as in `hover.background`. Keep in step with
/// `apply_state`.
const STATE_PROPERTIES: [&str; 7] = [
    "background",
    "foreground",
    "radius",
    "opacity",
    "translate",
    "scale",
    "rotate",
];

/// A class being read. Its own properties apply as they are read; the
/// `&.name` rules nested in it are kept as text and applied once it is
/// complete, because each is the finished class with its own lines on top.
struct Open {
    name: String,
    style: Style,
    variants: Vec<Variant>,
    /// The nested rules open at this point, innermost last.
    scopes: Vec<Scope>,
}

enum Scope {
    State(String),
    Variant(Variant),
}

/// A nested `&.suffix` rule: the properties set in it, and the rules nested in it.
#[derive(Default)]
struct Variant {
    suffix: String,
    ops: Vec<Op>,
    children: Vec<Variant>,
}

struct Op {
    line: usize,
    key: String,
    value: String,
}

impl Open {
    fn new(name: String, style: Style) -> Self {
        Self {
            name,
            style,
            variants: Vec::new(),
            scopes: Vec::new(),
        }
    }

    /// Applies the `;`-separated `property: value` pairs of a body.
    fn properties(
        &mut self,
        body: &str,
        line: usize,
        variables: &Variables,
    ) -> Result<(), StyleSheetError> {
        let fail = |message: String| StyleSheetError { line, message };
        for property in body.split(';') {
            let property = property.trim();
            if property.is_empty() {
                continue;
            }
            let Some((key, value)) = property.split_once(':') else {
                return Err(fail(format!(
                    "expected `property: value` in class `{}`",
                    self.name
                )));
            };
            let key = key.trim();
            if key.starts_with("--") {
                return Err(fail(format!(
                    "variables are declared at the top level of the sheet, not inside class `{}`",
                    self.name
                )));
            }
            let value = substitute(value.trim(), variables, None).map_err(fail)?;
            self.set(line, key, value)?;
        }
        Ok(())
    }

    /// Sets a property in the innermost open rule: on the class itself, or
    /// recorded in the variant that is open. Inside `&:state` it is that
    /// state's property.
    fn set(&mut self, line: usize, key: &str, value: String) -> Result<(), StyleSheetError> {
        let key = match self.scopes.last() {
            Some(Scope::State(state)) => format!("{state}.{key}"),
            _ => key.to_owned(),
        };
        let variant = self.scopes.iter_mut().rev().find_map(|scope| match scope {
            Scope::Variant(variant) => Some(variant),
            Scope::State(_) => None,
        });
        match variant {
            Some(variant) => variant.ops.push(Op { line, key, value }),
            None => apply(&mut self.style, &key, &value)
                .map_err(|message| StyleSheetError { line, message })?,
        }
        Ok(())
    }

    /// Opens the nested rule `&:state` or `&.name`.
    fn enter(&mut self, header: &str, line: usize) -> Result<(), StyleSheetError> {
        let fail = |message: String| Err(StyleSheetError { line, message });
        if let Some(Scope::State(state)) = self.scopes.last() {
            return fail(format!("`&:{state}` cannot contain nested rules"));
        }
        if self.scopes.len() >= MAX_DEPTH {
            return fail(format!(
                "rules are nested more than {MAX_DEPTH} levels deep"
            ));
        }
        let scope = if let Some(state) = header.strip_prefix("&:") {
            if !STATES.contains(&state) {
                return fail(format!("unknown state `{state}`"));
            }
            Scope::State(state.to_owned())
        } else if let Some(suffix) = header.strip_prefix("&.").filter(|suffix| {
            !suffix.is_empty()
                && suffix
                    .chars()
                    .all(|ch| ch.is_alphanumeric() || ch == '-' || ch == '_')
        }) {
            Scope::Variant(Variant {
                suffix: suffix.to_owned(),
                ..Variant::default()
            })
        } else {
            return fail(format!(
                "nested rule `{header}` is not supported: use `&:state` or `&.name`; \
                 there are no descendant selectors"
            ));
        };
        self.scopes.push(scope);
        Ok(())
    }

    /// Closes the innermost open rule; true when that was the class itself.
    fn leave(&mut self) -> bool {
        match self.scopes.pop() {
            None => true,
            Some(Scope::State(_)) => false,
            Some(Scope::Variant(variant)) => {
                match self.scopes.last_mut() {
                    Some(Scope::Variant(parent)) => parent.children.push(variant),
                    _ => self.variants.push(variant),
                }
                false
            }
        }
    }

    /// Stores the class, and the classes nested in it.
    fn finish(self, classes: &mut HashMap<String, Style>) -> Result<(), StyleSheetError> {
        flatten(&self.name, &self.style, self.variants, classes)?;
        classes.insert(self.name, self.style);
        Ok(())
    }
}

/// Stores each variant as the class `parent.suffix`: a copy of the finished
/// parent with the variant's own properties on top, and then its children.
fn flatten(
    parent: &str,
    base: &Style,
    variants: Vec<Variant>,
    classes: &mut HashMap<String, Style>,
) -> Result<(), StyleSheetError> {
    for variant in variants {
        let mut style = base.clone();
        for Op { line, key, value } in variant.ops {
            apply(&mut style, &key, &value).map_err(|message| StyleSheetError { line, message })?;
        }
        let name = format!("{parent}.{}", variant.suffix);
        flatten(&name, &style, variant.children, classes)?;
        classes.insert(name, style);
    }
    Ok(())
}

/// Reads a line of a class body that has the braces of nested rules in it:
/// `&:hover {`, `padding: 1 }` or a whole rule. True once the class itself
/// has closed.
fn read_nested(
    open: &mut Open,
    text: &str,
    line: usize,
    variables: &Variables,
) -> Result<bool, StyleSheetError> {
    let mut start = 0;
    for (at, brace) in braces(text) {
        let segment = &text[start..at];
        start = at + 1;
        if brace == '{' {
            // What follows the last `;` is the rule's selector.
            let (body, header) = segment.rsplit_once(';').unwrap_or(("", segment));
            open.properties(body, line, variables)?;
            open.enter(header.trim(), line)?;
        } else {
            open.properties(segment, line, variables)?;
            if open.leave() {
                if !text[start..].trim().is_empty() {
                    return Err(StyleSheetError {
                        line,
                        message: "unexpected text after `}`".into(),
                    });
                }
                return Ok(true);
            }
        }
    }
    open.properties(&text[start..], line, variables)?;
    Ok(false)
}

/// The `{` and `}` in `text` that are not inside quotes or parentheses, with
/// their positions.
fn braces(text: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    let (mut quoted, mut depth) = (false, 0usize);
    text.char_indices().filter(move |&(_, ch)| {
        match ch {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth = depth.saturating_sub(1),
            '{' | '}' if !quoted && depth == 0 => return true,
            _ => {}
        }
        false
    })
}

/// `--name: value`, `;`-separated. A variable is read in order: its value may
/// use the variables declared above it, and a later declaration of the same
/// name replaces it for the lines below.
fn declare(content: &str, line: usize, variables: &mut Variables) -> Result<(), StyleSheetError> {
    let fail = |message: String| StyleSheetError { line, message };
    for declaration in content.split(';') {
        let declaration = declaration.trim();
        if declaration.is_empty() {
            continue;
        }
        let (name, value) = declaration
            .split_once(':')
            .map(|(name, value)| (name.trim(), value.trim()))
            .filter(|(name, _)| is_variable(name))
            .ok_or_else(|| fail("expected `--name: value`".into()))?;
        if value.is_empty() {
            return Err(fail(format!("variable `{name}` needs a value")));
        }
        let value = substitute(value, variables, Some(name)).map_err(fail)?;
        let replaced = variables.values.get(name).map_or(0, String::len);
        let bytes = variables.bytes - replaced + value.len();
        if bytes > MAX_VARIABLES {
            return Err(fail(format!(
                "the variables hold more than {MAX_VARIABLES} bytes once var() is replaced"
            )));
        }
        variables.bytes = bytes;
        variables.values.insert(name.to_owned(), value);
    }
    Ok(())
}

fn is_variable(name: &str) -> bool {
    name.strip_prefix("--").is_some_and(|rest| {
        !rest.is_empty()
            && rest
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    })
}

/// Replaces each `var(--name)` and `var(--name, fallback)` outside quotes with
/// the variable's value; the fallback is read only when the variable is not
/// declared. `declaring` is the variable whose own value this is, which cannot
/// use itself.
fn substitute(
    value: &str,
    variables: &Variables,
    declaring: Option<&str>,
) -> Result<String, String> {
    expand(value, variables, declaring, 0)
}

/// [`substitute`] for a fallback that is `depth` fallbacks deep.
fn expand(
    value: &str,
    variables: &Variables,
    declaring: Option<&str>,
    depth: usize,
) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = value;
    while let Some(at) = var_call(rest) {
        out.push_str(&rest[..at]);
        let inside = &rest[at + "var(".len()..];
        let end = closing_paren(inside).ok_or_else(|| format!("unclosed `var(` in `{value}`"))?;
        let (name, fallback) = match inside[..end].split_once(',') {
            Some((name, fallback)) => (name.trim(), Some(fallback.trim())),
            None => (inside[..end].trim(), None),
        };
        if !is_variable(name) {
            return Err(format!(
                "var() needs a variable name like `--accent`, got `{name}`"
            ));
        }
        if declaring == Some(name) {
            return Err(format!("variable `{name}` refers to itself"));
        }
        match (variables.values.get(name), fallback) {
            (Some(found), _) => out.push_str(found),
            (None, Some(_)) if depth >= MAX_DEPTH => {
                return Err(format!(
                    "var() fallbacks are nested more than {MAX_DEPTH} levels deep"
                ));
            }
            (None, Some(fallback)) => {
                out.push_str(&expand(fallback, variables, declaring, depth + 1)?);
            }
            (None, None) => {
                return Err(format!(
                    "unknown variable `{name}`; variables must be declared before use"
                ));
            }
        }
        too_long(&out)?;
        rest = &inside[end + 1..];
    }
    out.push_str(rest);
    too_long(&out)?;
    Ok(out)
}

fn too_long(value: &str) -> Result<(), String> {
    if value.len() > MAX_VALUE {
        return Err(format!(
            "a value is longer than {MAX_VALUE} bytes once var() is replaced"
        ));
    }
    Ok(())
}

/// Where the first `var(` outside quotes starts.
fn var_call(text: &str) -> Option<usize> {
    let mut quoted = false;
    text.char_indices()
        .find(|&(at, ch)| {
            if ch == '"' {
                quoted = !quoted;
            }
            !quoted && text[at..].starts_with("var(")
        })
        .map(|(at, _)| at)
}

/// Where the `)` that closes an already opened `(` is.
fn closing_paren(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (at, ch) in text.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' if depth == 0 => return Some(at),
            ')' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Sets the properties of one group if `key` is one of them, and says whether
/// it was.
type PropertyGroup = fn(&mut Style, &str, &str) -> Result<bool, String>;

const GROUPS: [PropertyGroup; 7] = [
    apply_size,
    apply_grid,
    apply_motion,
    apply_box,
    apply_radius,
    apply_paint,
    apply_text,
];

/// Sets one property of a style from a stylesheet line. Each group of
/// properties has a function of its own; the first that knows `key` sets it.
fn apply(style: &mut Style, key: &str, value: &str) -> Result<(), String> {
    if let Some((state, property)) = key.split_once('.') {
        return apply_state(style, state, property, value);
    }
    for group in GROUPS {
        if group(style, key, value)? {
            return Ok(());
        }
    }
    Err(format!("unknown property `{key}`"))
}

/// A `state.property` line such as `hover.background`: the paint of one
/// interaction state.
fn apply_state(style: &mut Style, state: &str, property: &str, value: &str) -> Result<(), String> {
    let states = style.states.get_or_insert_with(Default::default);
    let paint: &mut Paint = match state {
        "hover" => &mut states.hover,
        "pressed" => &mut states.pressed,
        "focused" => &mut states.focused,
        "disabled" => &mut states.disabled,
        _ => return Err(format!("unknown state `{state}`")),
    };
    match property {
        "background" => paint.background = Some(color(value)?),
        "foreground" => paint.foreground = Some(color(value)?),
        "radius" => paint.radius = Some(number(value)?),
        "opacity" => paint.opacity = Some(number(value)?),
        "translate" | "scale" | "rotate" => {
            transform(paint.transform.get_or_insert_default(), property, value)?;
        }
        _ => return Err(format!("state `{state}` cannot set `{property}`")),
    }
    Ok(())
}

/// Sizes, flex factors and alignment. Returns whether `key` is one of them.
fn apply_size(style: &mut Style, key: &str, value: &str) -> Result<bool, String> {
    match key {
        "width" => style.width = length(value)?,
        "height" => style.height = length(value)?,
        "min-width" => style.min_width = length(value)?,
        "max-width" => style.max_width = length(value)?,
        "min-height" => style.min_height = length(value)?,
        "max-height" => style.max_height = length(value)?,
        "aspect-ratio" => {
            style.aspect_ratio = (value != "auto").then(|| number(value)).transpose()?;
        }
        "shrink" => style.shrink = number(value)?,
        "align-items" => style.align_items = align(value)?,
        "align-self" => {
            style.align_self = (value != "auto").then(|| align(value)).transpose()?;
        }
        "justify-self" => {
            style.justify_self = (value != "auto").then(|| align(value)).transpose()?;
        }
        "justify-content" => {
            style.justify_content = match value {
                "start" => Justify::Start,
                "center" => Justify::Center,
                "end" => Justify::End,
                "stretch" => Justify::Stretch,
                "space-between" => Justify::SpaceBetween,
                "space-around" => Justify::SpaceAround,
                "space-evenly" => Justify::SpaceEvenly,
                _ => return Err(format!("unknown justify-content `{value}`")),
            }
        }
        "align-content" => {
            style.align_content = Some(match value {
                "start" => Justify::Start,
                "center" => Justify::Center,
                "end" => Justify::End,
                "stretch" => Justify::Stretch,
                "space-between" => Justify::SpaceBetween,
                "space-around" => Justify::SpaceAround,
                "space-evenly" => Justify::SpaceEvenly,
                _ => return Err(format!("unknown align-content `{value}`")),
            });
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Grid tracks and placement, and the writing direction. Returns whether `key` is one of them.
fn apply_grid(style: &mut Style, key: &str, value: &str) -> Result<bool, String> {
    match key {
        "columns" => style.columns = tracks(value)?,
        "rows" => style.rows = tracks(value)?,
        "auto-columns" => style.auto_columns = tracks(value)?,
        "auto-rows" => style.auto_rows = tracks(value)?,
        "auto-flow" => {
            let words = value.split_whitespace().collect::<Vec<_>>().join(" ");
            style.auto_flow = match words.as_str() {
                "row" => AutoFlow::Row,
                "column" => AutoFlow::Column,
                "row dense" | "dense row" => AutoFlow::RowDense,
                "column dense" | "dense column" => AutoFlow::ColumnDense,
                "dense" => AutoFlow::RowDense,
                _ => {
                    return Err(format!(
                        "auto-flow is `row`, `column`, `row dense` or `column dense`, got `{value}`"
                    ));
                }
            };
        }
        // `areas: "header header" "nav main"`, one quoted string per row.
        "areas" => {
            let rows = quoted_rows(value)?;
            template_areas(&rows)?;
            style.areas = rows;
        }
        // A name picks one of the parent's `areas`; numbers place by line.
        "area"
            if value.split_whitespace().count() == 1
                && value.starts_with(char::is_alphabetic)
                && value != "auto" =>
        {
            style.area = None;
            style.area_name = Some(value.to_owned());
        }
        "area" => {
            style.area_name = None;
            let numbers: Vec<u16> = value
                .split_whitespace()
                .map(|part| match part {
                    "auto" => Ok(0),
                    part => part
                        .parse::<u16>()
                        .map_err(|_| format!("invalid area `{value}`")),
                })
                .collect::<Result<_, _>>()?;
            style.area = Some(match numbers[..] {
                [column, row] => GridArea::cell(column, row),
                [column, row, column_span, row_span] => {
                    GridArea::span(column, row, column_span, row_span)
                }
                _ => {
                    return Err(format!(
                        "area needs `column row` or `column row colspan rowspan`, got `{value}`"
                    ));
                }
            });
        }
        "direction" => {
            style.direction = Some(match value {
                "ltr" => crate::Direction::Ltr,
                "rtl" => crate::Direction::Rtl,
                _ => return Err(format!("direction is `ltr` or `rtl`, got `{value}`")),
            });
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Opacity, transforms, transitions, enter and exit effects, and stacking. Returns whether `key` is one of them.
fn apply_motion(style: &mut Style, key: &str, value: &str) -> Result<bool, String> {
    match key {
        "opacity" => style.opacity = number(value)?,
        "translate" | "scale" | "rotate" => transform(&mut style.transform, key, value)?,
        "transition" => {
            style.transition = (value != "none")
                .then(|| transition(value).map(Box::new))
                .transpose()?;
        }
        "layout-transition" => style.layout_transition = Some(Box::new(transition(value)?)),
        "enter-opacity" | "enter-translate" | "enter-scale" | "enter-rotate"
        | "enter-transition" => {
            effect(&mut style.enter, &key[6..], value)?;
        }
        "exit-opacity" | "exit-translate" | "exit-scale" | "exit-rotate" | "exit-transition" => {
            effect(&mut style.exit, &key[5..], value)?;
        }
        "scroll-fade" => style.scroll_fade = scroll_fade(value)?,
        "z-index" => {
            style.z_index = value
                .trim()
                .parse::<i32>()
                .map_err(|_| format!("z-index is a whole number, got `{value}`"))?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Padding, margins, borders, gaps and flex layout. Returns whether `key` is one of them.
fn apply_box(style: &mut Style, key: &str, value: &str) -> Result<bool, String> {
    match key {
        "padding" => {
            let sides = edges(value)?;
            if value.split_whitespace().count() == 1 {
                style.padding = sides.top;
                style.padding_sides = None;
            } else {
                style.padding_sides = Some(sides);
            }
        }
        "padding-top" => padding_side(style, value, |sides| &mut sides.top)?,
        "padding-right" => padding_side(style, value, |sides| &mut sides.right)?,
        "padding-bottom" => padding_side(style, value, |sides| &mut sides.bottom)?,
        "padding-left" => padding_side(style, value, |sides| &mut sides.left)?,
        // One to four numbers, in the order CSS gives them: all sides;
        // vertical and horizontal; top, horizontal and bottom; top, right,
        // bottom and left.
        // Numbers, or `auto` for the room left over: `margin: 0 auto`.
        "margin" => margin_sides(style, value)?,
        "margin-top" => margin_side(style, value, |s| {
            (&mut s.margin.top, &mut s.margin_auto.top)
        })?,
        "margin-right" => margin_side(style, value, |s| {
            (&mut s.margin.right, &mut s.margin_auto.right)
        })?,
        "margin-bottom" => margin_side(style, value, |s| {
            (&mut s.margin.bottom, &mut s.margin_auto.bottom)
        })?,
        "margin-left" => margin_side(style, value, |s| {
            (&mut s.margin.left, &mut s.margin_auto.left)
        })?,
        // `border: 2 #475a7a` is a width and, optionally, a colour.
        "border" => {
            let mut parts = value.split_whitespace();
            style.border = number(parts.next().unwrap_or(""))?;
            if let Some(colour) = parts.next() {
                style.border_color = Some(color(colour)?);
            }
            if parts.next().is_some() {
                return Err(format!("border is a width and a colour, got `{value}`"));
            }
        }
        "border-width" => style.border = number(value)?,
        "border-color" => style.border_color = Some(color(value)?),
        "border-top-width" => border_side(style, value, |sides| &mut sides.top)?,
        "border-right-width" => border_side(style, value, |sides| &mut sides.right)?,
        "border-bottom-width" => border_side(style, value, |sides| &mut sides.bottom)?,
        "border-left-width" => border_side(style, value, |sides| &mut sides.left)?,
        "gap" => {
            style.gap = number(value)?;
            style.row_gap = None;
            style.column_gap = None;
        }
        "row-gap" => style.row_gap = Some(number(value)?),
        "column-gap" => style.column_gap = Some(number(value)?),
        "grow" => style.grow = number(value)?,
        "wrap-items" => {
            style.wrap_items = match value {
                "true" | "wrap" => true,
                "false" | "nowrap" => false,
                _ => return Err(format!("wrap-items is `true` or `false`, got `{value}`")),
            };
        }
        "reverse" => {
            style.reverse = match value {
                "true" => true,
                "false" => false,
                _ => return Err(format!("reverse is `true` or `false`, got `{value}`")),
            };
        }
        "blocks-pointer" => {
            style.blocks_pointer = match value {
                "true" => true,
                "false" => false,
                _ => {
                    return Err(format!(
                        "blocks-pointer is `true` or `false`, got `{value}`"
                    ));
                }
            };
        }
        "basis" => style.basis = length(value)?,
        // `flex: 1`: grow by that factor, shrink, and start from nothing.
        "flex" => {
            let factor = number(value)?;
            style.grow = factor;
            style.shrink = 1.0;
            style.basis = Length::Px(0.0);
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// The radius, as one number or a corner at a time. Returns whether `key` is one of them.
fn apply_radius(style: &mut Style, key: &str, value: &str) -> Result<bool, String> {
    match key {
        // One to four numbers, in the order CSS's `border-radius` gives them:
        // all corners; top left and bottom right, then top right and bottom
        // left; top left, top right and bottom left, then bottom right; top
        // left, top right, bottom right and bottom left.
        "radius" => {
            let corners = corners(value)?;
            if value.split_whitespace().count() == 1 {
                style.radius = corners.top_left;
                style.radius_corners = None;
            } else {
                style.radius_corners = Some(Box::new(corners));
            }
        }
        "radius-top-left" => radius_corner(style, value, |corners| &mut corners.top_left)?,
        "radius-top-right" => radius_corner(style, value, |corners| &mut corners.top_right)?,
        "radius-bottom-right" => {
            radius_corner(style, value, |corners| &mut corners.bottom_right)?;
        }
        "radius-bottom-left" => radius_corner(style, value, |corners| &mut corners.bottom_left)?,
        _ => return Ok(false),
    }
    Ok(true)
}

/// Corners, colours, shadows, gradients and background images. Returns whether `key` is one of them.
fn apply_paint(style: &mut Style, key: &str, value: &str) -> Result<bool, String> {
    match key {
        "background" => style.background = Some(color(value)?),
        "foreground" => style.foreground = Some(color(value)?),
        // `auto` is the theme's accent again, as in CSS.
        "accent-color" => {
            style.accent_color = (value != "auto").then(|| color(value)).transpose()?;
        }
        // `shadow: 0 4 12 #0008` is offset x, offset y, blur and colour,
        // with an optional spread and the word `inset`.
        "shadow" => {
            style.shadow = if value == "none" {
                None
            } else {
                Some(Box::new(shadow(value)?))
            }
        }
        // `gradient: 0 0 1 1 #fff #000`, or `radial 0.5 0.5 1 0.5 ...`.
        "gradient" => {
            style.gradient = if value == "none" {
                None
            } else {
                Some(Box::new(gradient(value)?))
            }
        }
        "background-image" => {
            style.background_image = if value == "none" {
                None
            } else {
                // Image files are paths, which need `std`.
                #[cfg(not(feature = "std"))]
                return Err("background-image needs the `std` feature".to_owned());
                #[cfg(feature = "std")]
                {
                    let path = value
                        .strip_prefix("url(")
                        .and_then(|rest| rest.strip_suffix(')'))
                        .map(|path| {
                            path.trim()
                                .trim_matches(|quote| quote == '"' || quote == '\'')
                        })
                        .filter(|path| !path.is_empty())
                        .ok_or_else(|| {
                            format!("background-image is `url(file)` or none, got `{value}`")
                        })?;
                    // Fit, slice and tint set before the image stay.
                    let mut image = crate::BackgroundImage::file(path);
                    if let Some(old) = &style.background_image {
                        (image.fit, image.slice, image.tint) = (old.fit, old.slice, old.tint);
                    }
                    Some(Box::new(image))
                }
            };
        }
        "background-fit" | "background-slice" | "background-tint" => {
            let image = style
                .background_image
                .as_mut()
                .ok_or_else(|| format!("`{key}` needs a background-image before it"))?;
            match key {
                "background-fit" => {
                    image.fit = match value {
                        "cover" => crate::ImageFit::Cover,
                        "contain" => crate::ImageFit::Contain,
                        "fill" => crate::ImageFit::Fill,
                        "none" => crate::ImageFit::None,
                        _ => return Err(format!("unknown background-fit `{value}`")),
                    }
                }
                "background-slice" => {
                    let insets: Vec<f32> = if value == "none" {
                        Vec::new()
                    } else {
                        value
                            .split_whitespace()
                            .map(number)
                            .collect::<Result<_, _>>()?
                    };
                    image.slice = match insets[..] {
                        [] => None,
                        [all] => Some([all; 4]),
                        [vertical, horizontal] => {
                            Some([vertical, horizontal, vertical, horizontal])
                        }
                        [top, right, bottom, left] => Some([top, right, bottom, left]),
                        _ => {
                            return Err(format!(
                                "background-slice takes 1, 2 or 4 numbers, got `{value}`"
                            ));
                        }
                    };
                }
                _ => {
                    image.tint = match value {
                        "none" => crate::ImageTint::None,
                        "foreground" => crate::ImageTint::Foreground,
                        _ => crate::ImageTint::Color(color(value)?),
                    }
                }
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Fonts, text layout, overflow and visibility. Returns whether `key` is one of them.
fn apply_text(style: &mut Style, key: &str, value: &str) -> Result<bool, String> {
    Ok(apply_font(style, key, value)? || apply_text_layout(style, key, value)?)
}

/// Font size, weight and family, italics, line height and letter spacing.
/// Returns whether `key` is one of them.
fn apply_font(style: &mut Style, key: &str, value: &str) -> Result<bool, String> {
    match key {
        "font-size" => style.font_size = Some(number(value)?),
        "font-weight" => {
            let weight: u16 = value
                .parse()
                .map_err(|_| format!("invalid font weight `{value}`"))?;
            if !(100..=900).contains(&weight) {
                return Err(format!("font weight `{value}` is outside 100..=900"));
            }
            style.font_weight = Some(weight);
        }
        "font-family" => style.font_family = Some(match value {
            "sans" | "sans-serif" => FontFamily::SansSerif,
            "serif" => FontFamily::Serif,
            "monospace" | "mono" => FontFamily::Monospace,
            quoted => FontFamily::Named(
                quoted
                    .strip_prefix('"')
                    .and_then(|name| name.strip_suffix('"'))
                    .ok_or_else(|| {
                        format!(
                            "font family `{value}` must be sans, serif, monospace or a quoted name"
                        )
                    })?
                    .into(),
            ),
        }),
        "italic" => {
            style.italic = Some(match value {
                "true" => true,
                "false" => false,
                _ => return Err(format!("italic must be true or false, got `{value}`")),
            });
        }
        "line-height" => {
            let multiple = number(value)?;
            if !(multiple.is_finite() && multiple > 0.0) {
                return Err(format!("line-height must be above zero, got `{value}`"));
            }
            style.line_height = Some(multiple);
        }
        "letter-spacing" => style.letter_spacing = Some(number(value)?),
        _ => return Ok(false),
    }
    Ok(true)
}

/// Text decoration, overflow, alignment and wrapping, and visibility. Returns
/// whether `key` is one of them.
fn apply_text_layout(style: &mut Style, key: &str, value: &str) -> Result<bool, String> {
    match key {
        "text-decoration" => {
            style.text_decoration = match value {
                "none" => TextDecoration::None,
                "underline" => TextDecoration::Underline,
                "line-through" => TextDecoration::LineThrough,
                _ => {
                    return Err(format!(
                        "text-decoration is `none`, `underline` or `line-through`, got `{value}`"
                    ));
                }
            };
        }
        "text-overflow" => {
            style.text_overflow = match value {
                "clip" => TextOverflow::Clip,
                "ellipsis" => TextOverflow::Ellipsis,
                _ => {
                    return Err(format!(
                        "text-overflow is `clip` or `ellipsis`, got `{value}`"
                    ));
                }
            };
        }
        "text-align" => {
            style.text_align = Some(match value {
                "start" => TextAlign::Start,
                "center" => TextAlign::Center,
                "end" => TextAlign::End,
                "justify" => TextAlign::Justify,
                _ => {
                    return Err(format!(
                        "text-align is `start`, `center`, `end` or `justify`, got `{value}`"
                    ));
                }
            });
        }
        "overflow" => {
            style.unclipped = match value {
                "visible" => true,
                "hidden" => false,
                _ => {
                    return Err(format!("overflow is `visible` or `hidden`, got `{value}`"));
                }
            }
        }
        "visibility" => {
            style.hidden = match value {
                "visible" => false,
                "hidden" => true,
                _ => {
                    return Err(format!(
                        "visibility is `visible` or `hidden`, got `{value}`"
                    ));
                }
            }
        }
        "wrap" => {
            style.wrap = match value {
                "word" => TextWrap::Word,
                "none" => TextWrap::None,
                _ => return Err(format!("wrap must be word or none, got `{value}`")),
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn transform(target: &mut Transform, key: &str, value: &str) -> Result<(), String> {
    let numbers: Vec<f32> = value
        .split_whitespace()
        .map(number)
        .collect::<Result<_, _>>()?;
    match (key, &numbers[..]) {
        ("translate", &[x, y]) => target.translate = (x, y),
        ("scale", &[factor]) => target.scale = (factor, factor),
        ("scale", &[x, y]) => target.scale = (x, y),
        ("rotate", &[degrees]) => target.rotate = degrees,
        _ => return Err(format!("invalid {key} `{value}`")),
    }
    Ok(())
}

fn time(value: &str) -> Result<Duration, String> {
    let (digits, factor) = match value.strip_suffix("ms") {
        Some(digits) => (digits, 1.0),
        None => (
            value
                .strip_suffix('s')
                .ok_or_else(|| format!("time `{value}` needs an `ms` or `s` unit"))?,
            1000.0,
        ),
    };
    let milliseconds = (number(digits)? * factor).round();
    if !(0.0..=3_600_000.0).contains(&milliseconds) {
        return Err(format!("time `{value}` is out of range"));
    }
    // Whole milliseconds keep `150ms` exact instead of 150.000006 ms.
    Ok(Duration::from_millis(milliseconds as u64))
}

/// `<duration> [linear|ease-in|ease-out|ease-in-out|cubic-bezier(x1, y1, x2, y2)] [delay]`
fn transition(value: &str) -> Result<Transition, String> {
    let (value, bezier) = match value.split_once("cubic-bezier(") {
        Some((before, rest)) => {
            let (inside, after) = rest
                .split_once(')')
                .ok_or_else(|| format!("unclosed cubic-bezier in `{value}`"))?;
            let points: Vec<f32> = inside
                .split(',')
                .map(|part| number(part.trim()))
                .collect::<Result<_, _>>()?;
            let [x1, y1, x2, y2] = points[..] else {
                return Err("cubic-bezier needs four numbers".into());
            };
            (
                format!("{before} {after}"),
                Some(Easing::CubicBezier(x1, y1, x2, y2)),
            )
        }
        None => (value.to_owned(), None),
    };
    let mut parts = value.split_whitespace();
    let duration = time(parts.next().ok_or("transition needs a duration")?)?;
    let mut result = Transition {
        duration,
        easing: bezier.unwrap_or(Easing::EaseOut),
        delay: Duration::ZERO,
    };
    for part in parts {
        match part {
            "linear" => result.easing = Easing::Linear,
            "ease-in" => result.easing = Easing::EaseIn,
            "ease-out" => result.easing = Easing::EaseOut,
            "ease-in-out" => result.easing = Easing::EaseInOut,
            delay => result.delay = time(delay)?,
        }
    }
    Ok(result)
}

fn effect(target: &mut Option<Box<Effect>>, property: &str, value: &str) -> Result<(), String> {
    let effect = target.get_or_insert_with(|| {
        Box::new(Effect {
            opacity: 1.0,
            transform: Transform::IDENTITY,
            transition: Transition::new(150),
        })
    });
    match property {
        "opacity" => effect.opacity = number(value)?,
        "transition" => effect.transition = transition(value)?,
        _ => transform(&mut effect.transform, property, value)?,
    }
    Ok(())
}

fn align(value: &str) -> Result<Align, String> {
    Ok(match value {
        "start" => Align::Start,
        "center" => Align::Center,
        "end" => Align::End,
        "stretch" => Align::Stretch,
        "baseline" => Align::Baseline,
        _ => return Err(format!("unknown alignment `{value}`")),
    })
}

/// Splits on whitespace outside parentheses: `repeat(2, 1fr) minmax(100, 1fr) auto`.
fn split_tracks(value: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = None;
    for (index, ch) in value.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ch if ch.is_whitespace() && depth == 0 => {
                if let Some(begin) = start.take() {
                    parts.push(&value[begin..index]);
                }
                continue;
            }
            _ => {}
        }
        if start.is_none() {
            start = Some(index);
        }
    }
    if let Some(begin) = start {
        parts.push(&value[begin..]);
    }
    parts
}

/// The strings of `"header header" "nav main"`.
fn quoted_rows(value: &str) -> Result<Vec<String>, String> {
    let mut rows = Vec::new();
    let mut rest = value.trim();
    while !rest.is_empty() {
        let inner = rest
            .strip_prefix('"')
            .and_then(|after| after.split_once('"'))
            .ok_or_else(|| {
                format!("areas needs quoted rows like `\"a b\" \"c d\"`, got `{value}`")
            })?;
        rows.push(inner.0.to_owned());
        rest = inner.1.trim_start();
    }
    if rows.is_empty() {
        return Err("areas needs at least one quoted row".to_owned());
    }
    Ok(rows)
}

fn track_size(value: &str) -> Result<TrackSize, String> {
    Ok(match value.trim() {
        "auto" => TrackSize::Auto,
        fraction if fraction.ends_with("fr") => {
            TrackSize::Fr(number(&fraction[..fraction.len() - 2])?)
        }
        percent if percent.ends_with('%') => {
            TrackSize::Percent(number(&percent[..percent.len() - 1])? / 100.0)
        }
        pixels => TrackSize::Px(number(pixels)?),
    })
}

fn tracks(value: &str) -> Result<Vec<Track>, String> {
    split_tracks(value)
        .into_iter()
        .map(|part| {
            if let Some(inner) = part
                .strip_prefix("repeat(")
                .and_then(|rest| rest.strip_suffix(')'))
            {
                let (count, rest) = inner
                    .split_once(',')
                    .ok_or_else(|| format!("repeat needs `repeat(count, tracks)`, got `{part}`"))?;
                if rest.contains("repeat(") {
                    return Err(format!("nested repeat is not supported in `{part}`"));
                }
                return Ok(match count.trim() {
                    "auto-fill" => Track::AutoFill(tracks(rest)?),
                    "auto-fit" => Track::AutoFit(tracks(rest)?),
                    count => {
                        let count: u16 = count
                            .parse()
                            .map_err(|_| format!("invalid repeat count in `{part}`"))?;
                        Track::Repeat(count, tracks(rest)?)
                    }
                });
            }
            if let Some(inner) = part
                .strip_prefix("minmax(")
                .and_then(|rest| rest.strip_suffix(')'))
            {
                let (min, max) = inner
                    .split_once(',')
                    .ok_or_else(|| format!("minmax needs `minmax(min, max)`, got `{part}`"))?;
                return Ok(Track::MinMax(track_size(min)?, track_size(max)?));
            }
            Ok(match track_size(part)? {
                TrackSize::Px(value) => Track::Px(value),
                TrackSize::Percent(value) => Track::Percent(value),
                TrackSize::Fr(value) => Track::Fr(value),
                TrackSize::Auto => Track::Auto,
            })
        })
        .collect()
}

fn number(value: &str) -> Result<f32, String> {
    value
        .parse::<f32>()
        .ok()
        .filter(|number| number.is_finite())
        .ok_or_else(|| format!("invalid number `{value}`"))
}

fn length(value: &str) -> Result<Length, String> {
    if value == "auto" {
        return Ok(Length::Auto);
    }
    if let Some(percent) = value.strip_suffix('%') {
        return Ok(Length::Percent(number(percent)? / 100.0));
    }
    Ok(Length::Px(number(value)?))
}

/// `x y blur [spread] #rrggbb[aa] [inset]`.
fn shadow(value: &str) -> Result<crate::Shadow, String> {
    let mut words: Vec<&str> = value.split_whitespace().collect();
    let inset = words.last() == Some(&"inset");
    if inset {
        words.pop();
    }
    let hex = words
        .pop()
        .ok_or_else(|| format!("shadow `{value}` needs a colour"))?;
    if words.len() < 3 || words.len() > 4 {
        return Err(format!(
            "shadow `{value}` is `x y blur [spread] colour [inset]`"
        ));
    }
    Ok(crate::Shadow {
        color: color(hex)?,
        offset: (number(words[0])?, number(words[1])?),
        // As in CSS's `box-shadow`, the blur radius is twice the standard
        // deviation, which is what `Shadow::blur` holds; so a value copied
        // from CSS looks the same.
        blur: number(words[2])? / 2.0,
        spread: words
            .get(3)
            .map(|spread| number(spread))
            .transpose()?
            .unwrap_or(0.0),
        inset,
    })
}

/// `[radial] fromx fromy tox toy colour colour [colour...]`, with the stops
/// spread evenly along the ramp.
fn gradient(value: &str) -> Result<crate::Gradient, String> {
    let mut words: Vec<&str> = value.split_whitespace().collect();
    let radial = words.first() == Some(&"radial");
    if radial {
        words.remove(0);
    }
    if words.len() < 6 {
        return Err(format!(
            "gradient `{value}` is `[radial] fromx fromy tox toy colour colour ...`"
        ));
    }
    let point = |x: &str, y: &str| Ok::<_, String>((number(x)?, number(y)?));
    let colours = &words[4..];
    let last = (colours.len() - 1).max(1) as f32;
    Ok(crate::Gradient {
        from: point(words[0], words[1])?,
        to: point(words[2], words[3])?,
        stops: colours
            .iter()
            .enumerate()
            .map(|(index, hex)| {
                Ok(crate::GradientStop {
                    at: index as f32 / last,
                    color: color(hex)?,
                })
            })
            .collect::<Result<_, String>>()?,
        radial,
    })
}

/// `length colour`, or `none`.
fn scroll_fade(value: &str) -> Result<Option<Box<crate::ScrollFade>>, String> {
    if value == "none" {
        return Ok(None);
    }
    let words: Vec<&str> = value.split_whitespace().collect();
    let [length, hex] = words[..] else {
        return Err(format!("scroll-fade `{value}` is `length colour`"));
    };
    let fade = crate::ScrollFade::new(color(hex)?, number(length)?);
    Ok(Some(Box::new(fade)))
}

/// One side of the padding, the others being what they were.
fn padding_side(
    style: &mut Style,
    value: &str,
    side: impl Fn(&mut crate::Edges) -> &mut f32,
) -> Result<(), String> {
    let mut sides = style
        .padding_sides
        .unwrap_or_else(|| crate::Edges::all(style.padding));
    *side(&mut sides) = number(value)?;
    style.padding_sides = Some(sides);
    Ok(())
}

/// One side of the border, the others being what they were.
fn border_side(
    style: &mut Style,
    value: &str,
    side: impl Fn(&mut crate::Edges) -> &mut f32,
) -> Result<(), String> {
    let mut sides = style
        .border_sides
        .unwrap_or_else(|| crate::Edges::all(style.border));
    *side(&mut sides) = number(value)?;
    style.border_sides = Some(sides);
    Ok(())
}

/// One corner of the radius, the others being what they were.
fn radius_corner(
    style: &mut Style,
    value: &str,
    corner: impl Fn(&mut Corners) -> &mut f32,
) -> Result<(), String> {
    let mut corners = style
        .radius_corners
        .as_deref()
        .copied()
        .unwrap_or_else(|| Corners::all(style.radius));
    *corner(&mut corners) = number(value)?;
    style.radius_corners = Some(Box::new(corners));
    Ok(())
}

/// One to four radii, as CSS's `border-radius` reads them.
fn corners(value: &str) -> Result<Corners, String> {
    let numbers = value
        .split_whitespace()
        .map(number)
        .collect::<Result<Vec<f32>, String>>()?;
    match numbers.as_slice() {
        [all] => Ok(Corners::all(*all)),
        [first, second] => Ok(Corners::new(*first, *second, *first, *second)),
        [top_left, diagonal, bottom_right] => {
            Ok(Corners::new(*top_left, *diagonal, *bottom_right, *diagonal))
        }
        [top_left, top_right, bottom_right, bottom_left] => Ok(Corners::new(
            *top_left,
            *top_right,
            *bottom_right,
            *bottom_left,
        )),
        _ => Err(format!("radius is one to four numbers, got `{value}`")),
    }
}

fn edges(value: &str) -> Result<crate::Edges, String> {
    let numbers = value
        .split_whitespace()
        .map(number)
        .collect::<Result<Vec<f32>, String>>()?;
    match numbers.as_slice() {
        [all] => Ok(crate::Edges::all(*all)),
        [vertical, horizontal] => Ok(crate::Edges::xy(*horizontal, *vertical)),
        [top, horizontal, bottom] => Ok(crate::Edges::new(*top, *horizontal, *bottom, *horizontal)),
        [top, right, bottom, left] => Ok(crate::Edges::new(*top, *right, *bottom, *left)),
        _ => Err(format!(
            "margin and padding are one to four numbers, got `{value}`"
        )),
    }
}

/// One side of the margin: a number, or `auto`.
fn margin_side(
    style: &mut Style,
    value: &str,
    side: impl Fn(&mut Style) -> (&mut f32, &mut bool),
) -> Result<(), String> {
    let (length, auto) = side(style);
    if value.trim() == "auto" {
        *auto = true;
    } else {
        *length = number(value)?;
        *auto = false;
    }
    Ok(())
}

/// The `margin` shorthand: one to four values, each a number or `auto`, in
/// the order CSS gives them.
fn margin_sides(style: &mut Style, value: &str) -> Result<(), String> {
    let words: Vec<&str> = value.split_whitespace().collect();
    let [top, right, bottom, left] = match words.as_slice() {
        [all] => [*all; 4],
        [vertical, horizontal] => [*vertical, *horizontal, *vertical, *horizontal],
        [top, horizontal, bottom] => [*top, *horizontal, *bottom, *horizontal],
        [top, right, bottom, left] => [*top, *right, *bottom, *left],
        _ => {
            return Err(format!(
                "margin is one to four numbers or `auto`, got `{value}`"
            ));
        }
    };
    let side = |word: &str| -> Result<(f32, bool), String> {
        if word == "auto" {
            Ok((0.0, true))
        } else {
            Ok((number(word)?, false))
        }
    };
    let (t, r, b, l) = (side(top)?, side(right)?, side(bottom)?, side(left)?);
    style.margin = crate::Edges::new(t.0, r.0, b.0, l.0);
    style.margin_auto = crate::AutoEdges {
        top: t.1,
        right: r.1,
        bottom: b.1,
        left: l.1,
    };
    Ok(())
}

fn color(value: &str) -> Result<Color, String> {
    let hex = value
        .strip_prefix('#')
        .filter(|hex| matches!(hex.len(), 6 | 8) && hex.is_ascii())
        .ok_or_else(|| format!("color `{value}` must be #rrggbb or #rrggbbaa"))?;
    let channel = |index: usize| {
        u8::from_str_radix(&hex[index..index + 2], 16)
            .map_err(|_| format!("color `{value}` has invalid hex digits"))
    };
    Ok(Color(
        channel(0)?,
        channel(2)?,
        channel(4)?,
        if hex.len() == 8 { channel(6)? } else { 255 },
    ))
}
