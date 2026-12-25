//! Localized text. The context holds a `Messages` source that apps install
//! (the `glassmere-fluent` crate provides one for Fluent catalogs); `Ui::tr`
//! looks a key up in it, then in the framework's built-in English, and shows
//! the key itself when neither has it.
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::string::{String, ToString as _};
use alloc::vec::Vec;
use core::fmt::Write as _;

/// A value substituted into a message.
#[derive(Clone, Debug, PartialEq)]
pub enum MessageArg {
    /// Text. The built-in English texts insert it unchanged.
    Text(String),
    /// A number. The built-in English texts write it as Rust's `Display` for
    /// `f64` does (`3` for `3.0`); `glassmere-fluent` passes it to Fluent,
    /// whose selectors choose a plural form by it. An integer past 2^53 is
    /// not held exactly.
    Number(f64),
}

impl From<&str> for MessageArg {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<String> for MessageArg {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<&String> for MessageArg {
    fn from(text: &String) -> Self {
        Self::Text(text.clone())
    }
}

macro_rules! number_arg {
    ($($type:ty),*) => {$(
        impl From<$type> for MessageArg {
            #[allow(clippy::cast_lossless, reason = "not every type here has a `From` for `f64`")]
            fn from(number: $type) -> Self {
                Self::Number(number as f64)
            }
        }
    )*};
}
number_arg!(f64, i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);

impl From<f32> for MessageArg {
    /// Through the `f32`'s shortest decimal form, so that `0.1` stays `0.1`
    /// and does not become `0.10000000149011612`.
    fn from(number: f32) -> Self {
        Self::Number(
            number
                .to_string()
                .parse()
                .unwrap_or_else(|_| f64::from(number)),
        )
    }
}

/// A source of localized text for one locale with its fallbacks.
pub trait Messages {
    /// BCP 47 tag of the locale the texts are in, such as `cs-CZ`.
    fn locale(&self) -> &str;
    /// The text for `key` with `args` substituted; `None` when no catalog has
    /// the key, which makes the caller fall back.
    fn text(&self, key: &str, args: &[(&str, MessageArg)]) -> Option<String>;
}

/// The framework's own texts in English, by key. Every key starts with
/// `glassmere-`; a catalog that defines one overrides it. Arguments are written
/// `{ $name }`, as in Fluent, and a count agrees its noun with a plural
/// selector, `{ $count -> [one] .. *[other] .. }`.
pub const BUILTIN_MESSAGES: &[(&str, &str)] = &[
    ("glassmere-toast-dismiss", "Dismiss"),
    ("glassmere-palette", "Commands"),
    ("glassmere-palette-query", "Search commands"),
    ("glassmere-palette-empty", "No command matches."),
    ("glassmere-number-decrease", "Decrease"),
    ("glassmere-number-increase", "Increase"),
    ("glassmere-number-invalid", "Enter a number."),
    ("glassmere-password-show", "Show"),
    ("glassmere-password-hide", "Hide"),
    ("glassmere-password-show-name", "Show password"),
    ("glassmere-password-hide-name", "Hide password"),
    ("glassmere-grid-move-left", "Move left"),
    ("glassmere-grid-move-right", "Move right"),
    ("glassmere-grid-wider", "Wider"),
    ("glassmere-grid-narrower", "Narrower"),
    ("glassmere-grid-hide", "Hide { $name }"),
    ("glassmere-grid-show-all", "Show all columns"),
    ("glassmere-grid-reset", "Reset columns"),
    ("glassmere-grid-freeze", "Freeze up to { $name }"),
    ("glassmere-grid-unfreeze", "Unfreeze columns"),
    ("glassmere-grid-resize", "Resize { $name }"),
    ("glassmere-grid-filter", "Filter { $name }"),
    ("glassmere-filter-placeholder", "Filter"),
    ("glassmere-property-column", "Property"),
    ("glassmere-value-column", "Value"),
    ("glassmere-property-expand", "Expand { $name }"),
    ("glassmere-property-collapse", "Collapse { $name }"),
    ("glassmere-property-reset", "Reset { $name }"),
    ("glassmere-property-mixed", "Mixed"),
    ("glassmere-property-set", "Set { $name }"),
    ("glassmere-splitter", "Splitter"),
    ("glassmere-dock-floating", "Floating panel"),
    ("glassmere-dock-move", "Move floating panel"),
    ("glassmere-dock-resize", "Resize floating panel"),
    ("glassmere-tab-close", "Close { $name }"),
    ("glassmere-tab-scroll-start", "Show earlier tabs"),
    ("glassmere-tab-scroll-end", "Show later tabs"),
    ("glassmere-find-close", "Close the find bar"),
    ("glassmere-find", "Find"),
    ("glassmere-find-previous", "Previous"),
    ("glassmere-find-next", "Next"),
    ("glassmere-find-match-case", "Match case"),
    ("glassmere-find-whole-word", "Whole word"),
    ("glassmere-find-regex", "Regular expression"),
    ("glassmere-find-none", "No results"),
    ("glassmere-find-position", "{ $index } of { $total }"),
    (
        "glassmere-find-total",
        "{ $total -> [one] { $total } result *[other] { $total } results }",
    ),
    ("glassmere-replace-with", "Replace with"),
    ("glassmere-replace", "Replace"),
    ("glassmere-replace-all", "Replace all"),
    ("glassmere-editor", "Editor"),
    ("glassmere-rich-editor", "Rich text"),
    ("glassmere-rich-bold", "Bold ({ $shortcut })"),
    ("glassmere-rich-italic", "Italic ({ $shortcut })"),
    ("glassmere-rich-underline", "Underline ({ $shortcut })"),
    (
        "glassmere-rich-strikethrough",
        "Strikethrough ({ $shortcut })",
    ),
    ("glassmere-rich-code", "Inline code ({ $shortcut })"),
    ("glassmere-rich-heading-1", "Heading 1"),
    ("glassmere-rich-heading-2", "Heading 2"),
    ("glassmere-rich-heading-3", "Heading 3"),
    ("glassmere-rich-bulleted-list", "Bulleted list"),
    ("glassmere-rich-numbered-list", "Numbered list"),
    ("glassmere-rich-quote", "Quote"),
    ("glassmere-rich-code-block", "Code block"),
    ("glassmere-list-items", "Items"),
    ("glassmere-properties", "Properties"),
    ("glassmere-dock-options", "Panel options"),
    ("glassmere-dock-float", "Float"),
    ("glassmere-dock-new-window", "Move to new window"),
    ("glassmere-dock-main-window", "Move to main window"),
    ("glassmere-dock-left", "Dock left"),
    ("glassmere-dock-right", "Dock right"),
    ("glassmere-dock-top", "Dock top"),
    ("glassmere-dock-bottom", "Dock bottom"),
    ("glassmere-dock-next-group", "Move to next group"),
    ("glassmere-drag-pick-up", "Pick up"),
    ("glassmere-drag-drop-here", "Drop here"),
    ("glassmere-minimize", "Minimize"),
    ("glassmere-maximize", "Maximize"),
    ("glassmere-restore", "Restore"),
    ("glassmere-close", "Close"),
    ("glassmere-range-minimum", "{ $name } minimum"),
    ("glassmere-range-maximum", "{ $name } maximum"),
    ("glassmere-color-hue", "Hue"),
    ("glassmere-color-saturation", "Saturation"),
    ("glassmere-color-brightness", "Brightness"),
    ("glassmere-color-opacity", "Opacity"),
    ("glassmere-color-hex", "Hex code"),
    ("glassmere-date-calendar", "Calendar"),
    ("glassmere-date-invalid", "Enter a valid date."),
    (
        "glassmere-date-out-of-range",
        "Enter a date within the allowed range.",
    ),
    ("glassmere-time-invalid", "Enter a valid time."),
    ("glassmere-calendar-title", "{ $month } { $year }"),
    ("glassmere-calendar-previous", "Previous month"),
    ("glassmere-calendar-next", "Next month"),
    ("glassmere-calendar-today", "Today"),
    ("glassmere-calendar-range-start", "{ $date }, range start"),
    ("glassmere-calendar-range-end", "{ $date }, range end"),
    (
        "glassmere-calendar-range-day",
        "{ $date }, range start and end",
    ),
    ("glassmere-calendar-range-between", "{ $date }, in range"),
    (
        "glassmere-calendar-range-pending",
        "Range from { $date }, pick the last day",
    ),
    ("glassmere-calendar-range-value", "{ $start } to { $end }"),
    ("glassmere-month-1", "January"),
    ("glassmere-month-2", "February"),
    ("glassmere-month-3", "March"),
    ("glassmere-month-4", "April"),
    ("glassmere-month-5", "May"),
    ("glassmere-month-6", "June"),
    ("glassmere-month-7", "July"),
    ("glassmere-month-8", "August"),
    ("glassmere-month-9", "September"),
    ("glassmere-month-10", "October"),
    ("glassmere-month-11", "November"),
    ("glassmere-month-12", "December"),
    ("glassmere-weekday-1", "Monday"),
    ("glassmere-weekday-2", "Tuesday"),
    ("glassmere-weekday-3", "Wednesday"),
    ("glassmere-weekday-4", "Thursday"),
    ("glassmere-weekday-5", "Friday"),
    ("glassmere-weekday-6", "Saturday"),
    ("glassmere-weekday-7", "Sunday"),
    ("glassmere-weekday-short-1", "Mo"),
    ("glassmere-weekday-short-2", "Tu"),
    ("glassmere-weekday-short-3", "We"),
    ("glassmere-weekday-short-4", "Th"),
    ("glassmere-weekday-short-5", "Fr"),
    ("glassmere-weekday-short-6", "Sa"),
    ("glassmere-weekday-short-7", "Su"),
];

/// Substitutes `{ $name }` placeholders and plural selectors, the subset of
/// Fluent the built-in texts use. `{ $count -> [one] a *[other] b }` writes
/// the variant for the English plural category of a number argument (`one`
/// for 1, `other` for any other number), else the `*` one; the variants are
/// on one line and their text has no `[`. Unknown names stay as written,
/// which shows the mistake.
pub(crate) fn substitute(pattern: &str, args: &[(&str, MessageArg)]) -> String {
    let find = |name: &str| {
        name.trim()
            .strip_prefix('$')
            .and_then(|name| args.iter().find(|(known, _)| *known == name.trim()))
            .map(|(_, value)| value)
    };
    let mut text = String::with_capacity(pattern.len());
    let mut rest = pattern;
    while let Some(open) = rest.find('{') {
        text.push_str(&rest[..open]);
        let Some(close) = closing_brace(&rest[open..]) else {
            rest = &rest[open..];
            break;
        };
        let inside = rest[open + 1..open + close].trim();
        let variant = inside
            .split_once("->")
            .and_then(|(name, variants)| match find(name)? {
                MessageArg::Number(number) => select(variants, *number),
                MessageArg::Text(_) => None,
            });
        match (variant, find(inside)) {
            (Some(variant), _) => text.push_str(&substitute(variant, args)),
            (None, Some(MessageArg::Text(value))) => text.push_str(value),
            (None, Some(MessageArg::Number(value))) => {
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "writing to a String cannot fail"
                )]
                let _ = write!(text, "{value}");
            }
            (None, None) => text.push_str(&rest[open..=open + close]),
        }
        rest = &rest[open + close + 1..];
    }
    text.push_str(rest);
    text
}

/// Index of the `}` that closes the `{` `text` starts with.
fn closing_brace(text: &str) -> Option<usize> {
    let mut depth = 0_usize;
    for (at, byte) in text.bytes().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
    }
    None
}

/// The text of the variant of `[one] a *[other] b` that fits `number`.
fn select(variants: &str, number: f64) -> Option<&str> {
    let category = if number.to_bits() == 1.0_f64.to_bits() {
        "one"
    } else {
        "other"
    };
    let starts: Vec<usize> = variants.match_indices('[').map(|(at, _)| at).collect();
    let mut default = None;
    for (index, &start) in starts.iter().enumerate() {
        let end = starts.get(index + 1).copied().unwrap_or(variants.len());
        let (key, text) = variants[start + 1..end].split_once(']')?;
        let text = text.trim_end();
        let text = text.strip_suffix('*').unwrap_or(text).trim();
        if key.trim() == category {
            return Some(text);
        }
        if variants[..start].ends_with('*') {
            default = Some(text);
        }
    }
    default
}

impl crate::Context {
    /// Installs the source of localized text, or removes it with `None`. The
    /// next declaration shows the new texts, so this is also how the language
    /// changes while the app runs.
    pub fn set_messages(&mut self, messages: Option<Box<dyn Messages>>) {
        self.config.messages = messages;
        self.config.missing_messages.borrow_mut().clear();
        self.repaint_all();
    }

    /// Locale of the installed messages; `en` for the built-in texts alone.
    pub fn locale(&self) -> &str {
        self.config
            .messages
            .as_ref()
            .map_or("en", |messages| messages.locale())
    }

    /// The text for `key`: from the installed messages, else the framework's
    /// built-in English, else the key itself, which is then also listed by
    /// `missing_messages`.
    pub fn tr(&self, key: &str, args: &[(&str, MessageArg)]) -> String {
        if let Some(text) = self
            .config
            .messages
            .as_ref()
            .and_then(|messages| messages.text(key, args))
        {
            return text;
        }
        if let Some(pattern) = builtin(key) {
            return substitute(pattern, args);
        }
        let mut missing = self.config.missing_messages.borrow_mut();
        // A linear scan of at most 256 keys; a set if apps miss more.
        if missing.len() < 256 && !missing.iter().any(|known| known == key) {
            missing.push(key.to_owned());
        }
        key.to_owned()
    }

    /// Keys that were asked for and had no text anywhere, in the order they
    /// were first missed, since the messages were last installed.
    pub fn missing_messages(&self) -> Vec<String> {
        self.config.missing_messages.borrow().clone()
    }
}

impl<M: 'static> crate::Ui<'_, M> {
    /// Locale of the installed messages; `en` without any.
    #[must_use]
    pub fn locale(&self) -> &str {
        self.context.locale()
    }

    /// Localized text for `key`; see `Context::tr`.
    #[must_use]
    pub fn tr(&self, key: &str) -> String {
        self.context.tr(key, &[])
    }

    /// `label`, or the text for `key` when `label` is empty: how an options
    /// struct gives a control its default accessible name.
    pub(crate) fn name_or(&self, label: String, key: &str) -> String {
        if label.is_empty() {
            self.tr(key)
        } else {
            label
        }
    }

    /// Localized text with arguments: `ui.tr_args("files", &[("count", 3.into())])`.
    #[must_use]
    pub fn tr_args(&self, key: &str, args: &[(&str, MessageArg)]) -> String {
        self.context.tr(key, args)
    }
}

pub(crate) fn builtin(key: &str) -> Option<&'static str> {
    BUILTIN_MESSAGES
        .iter()
        .find(|(known, _)| *known == key)
        .map(|(_, text)| *text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_texts_substitute_their_arguments_and_have_unique_prefixed_keys() {
        let name = [("name", MessageArg::from("City"))];
        assert_eq!(
            substitute(builtin("glassmere-grid-hide").unwrap(), &name),
            "Hide City"
        );
        assert_eq!(
            substitute(
                "{$count} of {  $total }",
                &[("count", 3.into()), ("total", 2.5.into())]
            ),
            "3 of 2.5"
        );
        assert_eq!(
            substitute("{ $missing } and { broken", &name),
            "{ $missing } and { broken"
        );
        let mut keys: Vec<&str> = BUILTIN_MESSAGES.iter().map(|(key, _)| *key).collect();
        assert!(keys.iter().all(|key| key.starts_with("glassmere-")));
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), BUILTIN_MESSAGES.len());
    }

    #[test]
    fn a_plural_selector_writes_the_variant_of_the_numbers_category() {
        let pattern = "{ $count -> [one] { $count } file *[other] { $count } files } in { $place }";
        let write = |count: usize| {
            substitute(
                pattern,
                &[("count", count.into()), ("place", "/tmp".into())],
            )
        };
        assert_eq!(write(0), "0 files in /tmp");
        assert_eq!(write(1), "1 file in /tmp");
        assert_eq!(write(2), "2 files in /tmp");
        // A selector without a number, or with a name that is not given, stays as written.
        let selector = "{ $count -> [one] a *[other] b }";
        assert_eq!(substitute(selector, &[]), selector);
        assert_eq!(substitute(selector, &[("count", "1".into())]), selector);
    }

    #[test]
    fn the_built_in_find_count_agrees_its_noun_with_the_number() {
        let text = builtin("glassmere-find-total").unwrap();
        for (total, expected) in [(0, "0 results"), (1, "1 result"), (2, "2 results")] {
            assert_eq!(substitute(text, &[("total", total.into())]), expected);
        }
    }
}
