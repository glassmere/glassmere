# Text, editing and localization

## Fields

`Ui::text_input(label, &value, |text| Msg::Name(text))` is a single-line field. The application owns the string; the field keeps the caret, selection, IME composition and a bounded undo history. `Ui::number_input(label, value, NumberOptions, |n| ..)` commits a parsed `f64` on Enter, on leaving the field, on a stepper click and on Up, Down, PageUp and PageDown (one step, and ten). `NumberOptions` has `range`, `step`, `decimals` and `suffix`; Escape does not revert a draft. Values beyond 2^53 lose precision. `.password()` on a text input shows bullets instead of the text and turns off copy and cut. `.password_with_reveal()` adds a button beside the field that shows the text and hides it again; whether it is shown is the field's own state, and while it is shown the field copies and is read like a plain one; see [limitations](limitations.md#text) for what it lacks.

`Autocomplete` and `suggest` back a field with a list of candidates; `ComboBox` and `Ui::menu` take indices rather than values.

## Documents

Multi-line editors work on a document the application owns and the view only reads. Each edit arrives as one operation in the order it happened, and `update` applies it:

```rust
Msg::Edit(op) => self.document.apply_with(op, effects),
// view:
ui.code_editor(&self.document, CodeEditorOptions::default(), Msg::Edit);
```

| Document | Operation | Widget | Notes |
| --- | --- | --- | --- |
| `TextDocument` | `TextOp` | `Ui::text_area`, `Ui::code_editor` | Rope-backed plain text with multiple cursors, undo, indent and outdent, and bracket matching. `TextDocument::new`, `from_text`, `text`. |
| `RichDocument` | `RichOp` | `Ui::rich_editor` | Blocks (paragraphs, headings, lists, quotes, code) with bold, italic, underline, strikethrough, inline code and links. Loaded and saved with `from_markdown` and `to_markdown`. |

`apply_with` takes `Effects` because a copy or cut goes to the clipboard in the same batch. `TextDocument::apply` and `RichDocument::apply` do the same without a clipboard: a cut removes the text and a copy does nothing, so an editor wired to `apply` cannot copy.

`CodeEditorOptions` carries `label`, `style`, `font_size`, `line_numbers`, `read_only`, `auto_close`, `match_brackets`, `highlighter`, `diagnostics` and `find`. `text_area` is the same editor without the frame, and has no find bar. With a highlighter that implements `Highlighter::strings_and_comments`, as `SyntectHighlighter` does, `match_brackets` pairs a bracket in code only with one in code, and one in a string or comment only within it; `TextDocument::matching_bracket_in` is the same search for your own use.

- **Find and replace.** Give `CodeEditorOptions::find` a `FindState` the application owns and apply every `TextOp` with `FindState::apply` instead. Ctrl+F opens the bar and Ctrl+H adds replace (Cmd instead of Ctrl on macOS, here and below). `FindState::matches` and `error` are read by the view. A match can cross line breaks: a plain query that holds a newline (only the application can set one, the field is a single line) or, with the `regex` feature, a pattern such as `a\nb`; `^` and `$` match at the edges of lines. Without the feature a search that asks for a regular expression finds nothing, and `FindState::error` says that the feature is off.
- **Highlighting.** With the `syntax` feature, `glassmere::syntax::SyntectHighlighter::new("rs", dark)` implements `Highlighter`. The grammars and themes load, once per process, when the first `SyntectHighlighter` is made.
- **Diagnostics.** `CodeEditorOptions::diagnostics` takes `Diagnostic`s the application computed; the severity colours are fixed.
- **Keys.** Tab indents, Shift+Tab outdents, and Escape followed by Tab leaves the editor. Ctrl+D selects the next occurrence, Alt+click adds a cursor, Ctrl+Alt+Up and Down add cursors by line, F3 finds the next match.

Rich editors shape every block when they first appear and when the width, font size or direction changes, and after that only the blocks an edit changed, though each change still compares every block. All blocks are shaped, not only the visible ones, so the cost of opening or resizing a document grows with its number of blocks. Paste is plain text, and links can be set from code but there is no link dialog.

## Cutting text you paint

A label cuts itself to its box ([Styling](styling.md) says how, and `Label::cut` picks which end gives way). Text painted with `Primitive::StyledText` is cut with `Ui::cut_text`:

```rust,ignore
let shown = ui.cut_text(path, &style, 240.0, TextCut::Start);
```

It returns the text whole if it fits the width, and else what fits with `…`, cut between grapheme clusters. Text with a line break comes back as it is. A width too narrow for the `…`, including zero, a negative number and NaN, gives `…` alone. Results are kept while each declaration asks again with the same text, style, width and cut, so it can be called for hundreds of texts every time. With `TextCut::Start` and no `TextStyle::base`, the paragraph direction is decided by what is left, which differs from the whole text only where the part cut off held the first strong character.

## Caret and IME

IME preedit is shown inline and committed as one undo step; the host tells the platform where the caret is. The caret has affinity, so one offset can sit on either side of a direction boundary or a wrapped line. `AppOptions::caret_movement` (`CaretMovement::Visual` or `Logical`) chooses whether Left and Right follow the screen or reading order, and `Context::set_caret_movement` changes it at run time. A touch in an editor places the caret; there are no selection handles.

## Clipboard

`Effects::copy(Clip)` and `Effects::paste(|clip| Msg::Pasted(clip))`. A `Clip` holds text, an image, or a private format added with `Clip::custom(format, bytes)`. The private format is kept beside the text it was copied with and comes back only while that text is still on the clipboard. Text and an image cannot be copied together: when the clip has an image with pixels and the `images` feature (on by default) is on, only the image is put on the system clipboard; without the feature only the text is.

## Localization

Texts come from a `Messages` source the application installs with `Effects::set_messages(Some(Box::new(..)))`; installing `None` goes back to the built-in English. Lookup order for `ui.tr(key)` and `ui.tr_args(key, &[("count", 3.into())])` is the installed messages, then the framework's own English, then the key itself, which `Context::missing_messages` then lists.

The framework's own texts are the keys of `BUILTIN_MESSAGES`, all starting with `glassmere-`, with their English: the names and tooltips of its controls (such as the find bar and the rich editor's toolbar, the dock's panel menu, the data grid, the property grid, the calendar and the colour picker), the window buttons, and what a screen reader says about dragging. `glassmere::fluent::FRAMEWORK_CATALOGS` translates every one into Czech and German. A text with a count, such as the find bar's "2 results", agrees its noun with a plural selector (`{ $total -> [one] { $total } result *[other] { $total } results }`), so a catalog for another language gives the forms that language needs. The accessible name of a list or an editor is its `label`, and a property grid's `label` is the name its filter box carries. The options' `Default` leaves the label empty, which is the built-in name (`Items`, `Editor`, `Rich text`, `Properties` in English).

With the `fluent` feature, `glassmere::fluent::FluentMessages` reads Fluent catalogs:

```rust
let mut messages = FluentMessages::new("cs", "en")?; // locale, fallback
messages.load_dir("locales")?;                         // en.ftl, cs.ftl, ...
effects.set_messages(Some(Box::new(messages)));
```

`add(locale, source)` adds one catalog from a string, for a locale in the chain `new` made, and `isolating(true)` puts the direction marks Fluent can put around arguments (off in a new `FluentMessages`). Catalogs are read when `load_dir` or `add` is called; nothing reloads them when a file changes. Numbers passed as arguments select plural forms and are formatted plainly by Fluent.

`tr!(ui, "files", count = n)` is `tr_args` checked at compile time. Name the default catalog in the crate's manifest:

```toml
[package.metadata.glassmere]
messages = "locales/en.ftl"
```

An unknown key, an argument the message does not use and a variable the call does not pass are build errors. Only the default catalog is checked, keys starting with `glassmere-` are accepted unchecked, and without the manifest entry the macro checks nothing.

### Numbers, dates and times

`Effects::set_format(Some(Box::new(format)))` installs a `LocaleFormat`; `ui.format_number`, `format_date` and `format_time` use it, and so do `number_input` and the editors of the grid's number cells. Without one, numbers are plain, a decimal comma is accepted when typing, dates read `2026-09-21` and times `14:05`. A model's own cell text is the application's, so a grid shows numbers the way the model wrote them.

With the `icu` feature, `glassmere::icu::IcuFormat::new("cs-CZ")` answers from CLDR data: grouping and native digits, dates in `DateStyle::Short`, `Medium` and `Long`, and times in the locale's 12 or 24 hour convention. Locale tags may carry extensions such as `th-u-nu-thai`. It adds about a megabyte and 45 crates to the dependency tree. A `Date` is Gregorian, and the text is written in the calendar the locale uses: `th` writes the year 2569 for 2026 and `fa-IR` the Persian calendar. There are no relative times, lists, currencies, units or time zones.

Installing messages or a format takes effect from the next declaration, and everything repaints.
