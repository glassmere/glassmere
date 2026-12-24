//! A window that shows a markup file as it is edited, and edits it.
//!
//! `glassmere-designer view.glass` previews the file with the values of its
//! `data` block. Saving the file in any editor updates the preview. In the
//! window, an element is selected in the outline or by picking it in the
//! preview; its text, class and properties are edited on the right, and
//! every change is written back to the file.
#![warn(missing_docs)]
pub mod edit;

use glassmere::UiWidgets;
use glassmere::markup::{
    Element, Markup, MarkupError, MarkupEvent, Node, ShowOptions, Value, Values,
};
use glassmere::{
    App, AreaBuilder, Button, Color, ComboBox, Effects, EventArea, Label, Length, NumberOptions,
    Point, PointerButton, Style, TextInput, Theme, Ui, UiEvent, suggest,
};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What a new file starts as.
pub const STARTER: &str = "data { name: \"world\" }\n\ncolumn { padding: 24; gap: 12\n    label \"Hello, {name}\" { font-size: 24 }\n    input \"Name\" { bind: name }\n}\n";

/// How many lines of the event log are kept.
const LOG_LINES: usize = 200;

const SIZES: [(&str, Option<(f32, f32)>); 5] = [
    ("Fill the window", None),
    ("320 x 240", Some((320.0, 240.0))),
    ("480 x 320", Some((480.0, 320.0))),
    ("800 x 480", Some((800.0, 480.0))),
    ("390 x 844", Some((390.0, 844.0))),
];

const PALETTE: [(&str, &str); 12] = [
    ("Label", "label \"Text\""),
    ("Button", "button \"Button\" { on-click: clicked }"),
    ("Text input", "input \"Name\""),
    ("Number input", "number \"Amount\""),
    ("Checkbox", "checkbox \"Option\""),
    ("Switch", "switch \"Option\""),
    ("Slider", "slider \"Value\""),
    ("Progress", "progress \"Progress\" { value: 0.5 }"),
    ("Row", "row { gap: 8 }"),
    ("Column", "column { gap: 8 }"),
    ("Box", "box { padding: 12 }"),
    ("Spacer", "spacer"),
];

/// Offered while a property's name is typed.
const PROPERTIES: [&str; 41] = [
    "width",
    "height",
    "min-width",
    "max-width",
    "min-height",
    "max-height",
    "padding",
    "gap",
    "grow",
    "shrink",
    "radius",
    "background",
    "foreground",
    "accent-color",
    "font-size",
    "font-weight",
    "font-family",
    "italic",
    "wrap",
    "opacity",
    "align-items",
    "align-self",
    "justify-content",
    "columns",
    "rows",
    "area",
    "aspect-ratio",
    "shadow",
    "hover.background",
    "pressed.background",
    "enabled",
    "tooltip",
    "key",
    "bind",
    "on-click",
    "on-change",
    "on-toggle",
    "value",
    "checked",
    "placeholder",
    "selectable",
];

/// A message of the designer's window.
///
/// The edit messages (`Text`, `Class`, `Property`, `RemoveProperty`,
/// `AddProperty`, `Delete`, `Move` and `Add`) change the selected element. Each
/// leaves the file as it is when nothing is selected, when the file does not
/// parse, or when the change would leave a file that does not parse.
#[derive(Clone, Debug)]
pub enum Msg {
    /// From a widget of the previewed view. A `bind` is stored in the preview's
    /// values; any other event that has a name is added to the log.
    View(MarkupEvent),
    /// Pick mode is turned on or off. While it is on, the next press in the
    /// preview selects the element under the pointer.
    TogglePick,
    /// A press at this point of the preview, which selects the element under it,
    /// or clears the selection when none is, and ends pick mode. Ignored unless
    /// pick mode is on.
    PickAt(Point),
    /// Select the element with this [`Element::id`].
    Select(usize),
    /// The selected element's text, written to the file between quotes exactly
    /// as it is given. It is the text as it stands in the file, which is what
    /// the window's text field shows and sends: a quote in it is written `\"`, a
    /// backslash `\\` and a newline `\n`, and `{name}` is a value. A quote with no
    /// backslash before it is not written: the field keeps the text and says so.
    Text(String),
    /// The selected element's class, which is written to the file. Empty removes
    /// it.
    Class(String),
    /// Set the property of the selected element with this name to this value,
    /// which is written to the file. The element gets the property if it has none.
    Property(String, String),
    /// Remove the property with this name from the selected element.
    RemoveProperty(String),
    /// The text of the name field for a new property.
    NewName(String),
    /// The text of the value field for a new property.
    NewValue(String),
    /// Add the property from the name and value fields, trimmed, to the selected
    /// element; if it has a property of that name already, that one gets the
    /// value. If either field is empty nothing is added and the window says so.
    AddProperty,
    /// Delete the selected element from the file.
    Delete,
    /// Swap the selected element with the element written before it (`true`) or
    /// after it (`false`) in the same list. Nothing happens at either end, or when
    /// the neighbour is a condition or a loop, or the element is inside a
    /// component. The selection stays on the element.
    Move(bool),
    /// Choose the entry of the palette of new elements, by index, from 0 to 11.
    /// A larger index chooses the last entry.
    Palette(usize),
    /// Add the chosen palette element inside the selected element as its last
    /// child (`true`), or after it as its next sibling (`false`).
    Add(bool),
    /// Choose the size of the preview, by index, from 0 to 4. Zero fills the
    /// window. A larger index chooses the last size.
    Size(usize),
    /// Set the preview's values back to those of the `data` block of the last
    /// version of the file that parsed.
    ResetData,
    /// Set the preview value at this path (see [`Values::set`]), as when a field
    /// of the data panel is edited.
    Data(String, Value),
    /// Clear the log of the events that the previewed view has sent and no `bind`
    /// stored.
    ClearLog,
}

struct Document {
    source: String,
    /// The last version that parsed. When `error` is set its spans belong to
    /// an older text, and nothing may be edited by them.
    markup: Option<Markup>,
    error: Option<MarkupError>,
    values: Values,
    /// The text the file watcher last handed over.
    delivered: Option<Arc<str>>,
    /// The file's text as it was last read or written here.
    on_disk: String,
    /// Why the file lacks what the window shows: the last write failed. Kept
    /// until a write succeeds or the file is read again.
    unsaved: Option<String>,
}

impl Document {
    /// Takes `text`, which another program saved, as the file's text. Returns
    /// `selected` if it still names the element it did: a change to the file
    /// renumbers the elements, so it is kept only where the same element is.
    fn load(&mut self, text: &str, selected: Option<usize>) -> Option<usize> {
        #[expect(
            clippy::assigning_clones,
            reason = "a new string gives back the room the old text had"
        )]
        {
            self.source = text.to_owned();
            self.on_disk = text.to_owned();
        }
        self.unsaved = None;
        match Markup::parse(text) {
            Ok(markup) => {
                let old = self.markup.as_ref();
                let kept = selected.filter(|&id| {
                    match (old.and_then(|old| old.element(id)), markup.element(id)) {
                        (Some(old), Some(new)) => same_element(old, new),
                        _ => false,
                    }
                });
                self.values.fill_from(markup.defaults());
                self.markup = Some(markup);
                self.error = None;
                kept
            }
            Err(error) => {
                self.error = Some(error);
                selected
            }
        }
    }
}

/// Whether two elements are alike in what the outline tells them apart by:
/// their kind, class and text. Not their line or their number, which an edit
/// elsewhere in the file changes.
fn same_element(a: &Element, b: &Element) -> bool {
    a.kind == b.kind
        && a.class == b.class
        && a.text.as_ref().map(|text| &text.raw) == b.text.as_ref().map(|text| &text.raw)
}

/// Writes `text` to a file beside `path` and renames it over `path`, so that
/// no reader finds the file empty or half written. A link is written through,
/// and a read-only file is refused, as writing it in place would be.
fn write_atomically(path: &Path, text: &str) -> std::io::Result<()> {
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let permissions = std::fs::metadata(&path).ok().map(|file| file.permissions());
    if permissions
        .as_ref()
        .is_some_and(std::fs::Permissions::readonly)
    {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    let mut temporary = path.clone().into_os_string();
    temporary.push(format!(".{}.tmp", std::process::id()));
    let temporary = PathBuf::from(temporary);
    let written = std::fs::write(&temporary, text)
        .and_then(|()| match permissions {
            Some(permissions) => std::fs::set_permissions(&temporary, permissions),
            None => Ok(()),
        })
        .and_then(|()| std::fs::rename(&temporary, &path));
    if written.is_err() {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "the save already failed and that error is returned; this is cleanup"
        )]
        let _ = std::fs::remove_file(&temporary);
    }
    written
}

/// The designer, an [`App`] that previews one markup file and edits it.
/// [`Designer::open`] makes it; every accepted change is written to the file
/// at once, through a temporary file renamed over it, and a change made to the
/// file elsewhere is read again. When the file cannot be written the window
/// says so until a write succeeds, and keeps the change. After the file is
/// read again the selection is kept only if the element with its number is
/// still the same, as the outline names it.
pub struct Designer {
    path: PathBuf,
    document: RefCell<Document>,
    selected: Cell<Option<usize>>,
    pick: bool,
    /// A press in the preview, resolved to an element by the next view.
    picked_at: Cell<Option<Point>>,
    /// What a field holds while its text does not make a file that parses.
    drafts: HashMap<String, String>,
    problem: Option<String>,
    new_name: String,
    new_value: String,
    log: Vec<String>,
    size: usize,
    palette: usize,
}

impl Designer {
    /// Opens `path`, which must exist.
    ///
    /// # Errors
    ///
    /// Returns the I/O error, with the file's name in its message, when the
    /// file cannot be read.
    pub fn open(path: impl Into<PathBuf>) -> std::io::Result<Self> {
        let path = path.into();
        let mut document = Document {
            source: String::new(),
            markup: None,
            error: None,
            values: Values::new(),
            delivered: None,
            on_disk: String::new(),
            unsaved: None,
        };
        let source = std::fs::read_to_string(&path).map_err(|error| {
            std::io::Error::new(error.kind(), format!("{}: {error}", path.display()))
        })?;
        document.load(&source, None);
        Ok(Self {
            path,
            document: RefCell::new(document),
            selected: Cell::new(None),
            pick: false,
            picked_at: Cell::new(None),
            drafts: HashMap::new(),
            problem: None,
            new_name: String::new(),
            new_value: String::new(),
            log: Vec::new(),
            size: 0,
            palette: 0,
        })
    }

    /// The file being edited.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The file's text as the designer has it.
    pub fn source(&self) -> String {
        self.document.borrow().source.clone()
    }

    /// The [`Element::id`] of the selected element, if any.
    pub fn selected(&self) -> Option<usize> {
        self.selected.get()
    }

    /// Changes the text through `change`, given the selected element, and
    /// keeps the result if it parses. Otherwise `draft` stays in `field`.
    fn edit(
        &mut self,
        field: &str,
        draft: String,
        change: impl FnOnce(&str, &Markup, &Element) -> Option<String>,
    ) -> bool {
        if self.changed_underneath() {
            return false;
        }
        let mut document = self.document.borrow_mut();
        if document.error.is_some() {
            return false;
        }
        let Some(markup) = &document.markup else {
            return false;
        };
        let Some(element) = self.selected.get().and_then(|id| markup.element(id)) else {
            return false;
        };
        let Some(text) = change(&document.source, markup, element) else {
            return false;
        };
        match Markup::parse(&text) {
            Ok(markup) => {
                self.problem = None;
                document.unsaved = write_atomically(&self.path, &text)
                    .err()
                    .map(|error| format!("{}: {error}", self.path.display()));
                if document.unsaved.is_none() {
                    document.on_disk.clone_from(&text);
                }
                document.values.fill_from(markup.defaults());
                document.markup = Some(markup);
                document.source = text;
                self.drafts.remove(field);
                true
            }
            Err(error) => {
                if !field.is_empty() {
                    self.drafts.insert(field.to_owned(), draft);
                }
                self.problem = Some(error.to_string());
                false
            }
        }
    }

    /// Whether another program saved the file and the watcher has not handed
    /// it over yet. The file is then read again instead of being written over.
    fn changed_underneath(&mut self) -> bool {
        // A file that cannot be read is left to the write to report.
        let Ok(disk) = std::fs::read(&self.path) else {
            return false;
        };
        let document = self.document.get_mut();
        if disk == document.on_disk.as_bytes() {
            return false;
        }
        let why = match String::from_utf8(disk) {
            Ok(text) => {
                let kept = document.load(&text, self.selected.get());
                self.selected.set(kept);
                self.drafts.clear();
                "the file was changed by another program and has been read again"
            }
            Err(_) => "the file was changed by another program and is not UTF-8 text",
        };
        self.problem = Some(format!("{why}; nothing was written"));
        true
    }

    /// As `edit`, for what was typed: it is written only if the element then
    /// holds it, as `kept` tells. A value that holds more than itself, such
    /// as a `}`, would change the file around it.
    fn edit_typed(
        &mut self,
        field: &str,
        typed: &str,
        change: impl FnOnce(&str, &Element) -> String,
        kept: impl Fn(&Element) -> bool,
    ) -> bool {
        let mut altered = false;
        let done = self.edit(field, typed.to_owned(), |source, _, element| {
            let changed = change(source, element);
            // A file that does not parse is refused with its error by `edit`.
            let Ok(markup) = Markup::parse(&changed) else {
                return Some(changed);
            };
            altered = !markup.element(element.id).is_some_and(&kept);
            (!altered).then_some(changed)
        });
        if altered {
            if !field.is_empty() {
                self.drafts.insert(field.to_owned(), typed.to_owned());
            }
            self.problem =
                Some("the text would not be read back as it is: write a quote as \\\"".to_owned());
        }
        done
    }

    /// Writes `text` as the text of the selected element.
    fn edit_text(&mut self, text: String) {
        self.edit_typed(
            "text",
            &text,
            |source, element| edit::set_text(source, element, &text),
            |element| element.text.as_ref().is_some_and(|kept| kept.raw == text),
        );
    }

    /// Keeps a field as it was typed when the file, which takes the value
    /// without the blanks around it, would show it shorter: a space could
    /// not be typed otherwise.
    fn keep_blanks(&mut self, field: String, typed: &str) {
        if typed != typed.trim() {
            self.drafts.insert(field, typed.to_owned());
        }
    }

    fn edit_class(&mut self, class: &str) {
        let written = class.trim().trim_start_matches('.');
        if self.edit_typed(
            "class",
            class,
            |source, element| edit::set_class(source, element, class),
            |element| element.class.as_deref().unwrap_or_default() == written,
        ) {
            self.keep_blanks("class".to_owned(), class);
        }
    }

    fn edit_property(&mut self, field: &str, name: &str, value: &str) -> bool {
        self.edit_typed(
            field,
            value,
            |source, element| edit::set_property(source, element, name, value),
            |element| {
                element
                    .properties
                    .iter()
                    .rev()
                    .find(|property| property.name == name)
                    .is_some_and(|property| property.value == value.trim())
            },
        )
    }

    /// Adds the property that was typed in the new-property fields.
    fn add_property(&mut self) {
        let (name, value) = (
            self.new_name.trim().to_owned(),
            self.new_value.trim().to_owned(),
        );
        if name.is_empty() || value.is_empty() {
            self.problem = Some("a property needs a name and a value".into());
            return;
        }
        if self.edit_property("", &name, &value) {
            self.new_name.clear();
            self.new_value.clear();
        }
    }

    /// Swaps the selected element with its neighbour above or below it.
    fn move_selected(&mut self, up: bool) {
        let mut moved = None;
        let done = self.edit("", String::new(), |source, markup, element| {
            let (list, index) = siblings(markup.nodes(), element.id)?;
            let other = if up { index.checked_sub(1)? } else { index + 1 };
            let Node::Element(neighbour) = list.get(other)? else {
                return None;
            };
            // Numbers follow the order of writing, so the moved
            // element takes its neighbour's or passes its subtree.
            // Components written between the two keep theirs.
            moved = Some(if up {
                neighbour.id
            } else {
                neighbour.id + weight(&list[other]) - weight(&list[index])
            });
            Some(edit::swap(source, element, neighbour))
        });
        if let Some(id) = moved
            && done
        {
            self.selected.set(Some(id));
        }
    }
}

/// The list `id` is in, and its place there.
fn siblings(nodes: &[Node], id: usize) -> Option<(&[Node], usize)> {
    for (index, node) in nodes.iter().enumerate() {
        let found = match node {
            Node::Element(element) if element.id == id => return Some((nodes, index)),
            Node::Element(element) => siblings(&element.children, id),
            Node::If(node) => siblings(&node.then, id).or_else(|| siblings(&node.otherwise, id)),
            Node::For(node) => siblings(&node.body, id),
            _ => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

/// How many numbered things a subtree holds, itself included.
fn weight(node: &Node) -> usize {
    let (inner, other): (&[Node], &[Node]) = match node {
        Node::Element(element) => (&element.children, &[]),
        Node::If(node) => (&node.then, &node.otherwise),
        Node::For(node) => (&node.body, &[]),
        _ => (&[], &[]),
    };
    1 + inner.iter().chain(other).map(weight).sum::<usize>()
}

impl App for Designer {
    type Message = Msg;

    fn update(&mut self, message: Msg, _effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::View(event) => {
                if !self.document.borrow_mut().values.apply(&event) && !event.name.is_empty() {
                    let args: Vec<String> = event.args.iter().map(Value::to_string).collect();
                    let value = match &event.value {
                        Value::None => String::new(),
                        value => format!(" = {value}"),
                    };
                    self.log
                        .push(format!("{}({}){value}", event.name, args.join(", ")));
                    // The oldest lines go, so that a view that sends events
                    // all day does not fill the memory.
                    let excess = self.log.len().saturating_sub(LOG_LINES);
                    self.log.drain(..excess);
                }
            }
            Msg::TogglePick => self.pick = !self.pick,
            Msg::PickAt(point) => {
                if self.pick {
                    self.picked_at.set(Some(point));
                    self.pick = false;
                    self.drafts.clear();
                    self.problem = None;
                }
            }
            Msg::Select(id) => {
                self.selected.set(Some(id));
                self.drafts.clear();
                self.problem = None;
            }
            Msg::Text(text) => self.edit_text(text),
            Msg::Class(class) => self.edit_class(&class),
            Msg::Property(name, value) => {
                let field = format!("property {name}");
                if self.edit_property(&field, &name, &value) {
                    self.keep_blanks(field, &value);
                }
            }
            Msg::RemoveProperty(name) => {
                self.drafts.remove(&format!("property {name}"));
                self.edit("", String::new(), |source, _, element| {
                    Some(edit::remove_property(source, element, &name))
                });
            }
            Msg::NewName(name) => self.new_name = name,
            Msg::NewValue(value) => self.new_value = value,
            Msg::AddProperty => self.add_property(),
            Msg::Delete => {
                if self.edit("", String::new(), |source, _, element| {
                    Some(edit::remove_element(source, element))
                }) {
                    self.selected.set(None);
                }
            }
            Msg::Move(up) => self.move_selected(up),
            Msg::Palette(index) => self.palette = index.min(PALETTE.len() - 1),
            Msg::Add(inside) => {
                let snippet = PALETTE[self.palette].1;
                self.edit("", String::new(), |source, _, element| {
                    Some(if inside {
                        edit::add_child(source, element, snippet)
                    } else {
                        edit::add_after(source, element, snippet)
                    })
                });
            }
            Msg::Size(index) => self.size = index.min(SIZES.len() - 1),
            Msg::ResetData => {
                let mut document = self.document.borrow_mut();
                document.values = document
                    .markup
                    .as_ref()
                    .map(|markup| markup.defaults().clone())
                    .unwrap_or_default();
            }
            Msg::Data(name, value) => {
                self.document.borrow_mut().values.set(&name, value);
            }
            Msg::ClearLog => self.log.clear(),
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        // The file as an editor saved it, when that is not what is here.
        if let Some(text) = ui.watched_text(&self.path) {
            let mut document = self.document.borrow_mut();
            if !document
                .delivered
                .as_ref()
                .is_some_and(|known| Arc::ptr_eq(known, &text))
            {
                // What was last read or written is no change, also while
                // the window holds one that could not be written.
                if *text != *document.on_disk {
                    // What was typed for the old element is not shown for
                    // another: with none selected there is nothing to show it
                    // in, and selecting one clears the drafts.
                    let kept = document.load(&text, self.selected.get());
                    self.selected.set(kept);
                }
                document.delivered = Some(text);
            }
        }
        if let Some(point) = self.picked_at.take() {
            self.selected.set(Markup::pick(ui.context(), point));
        }
        let document = self.document.borrow();
        let theme = ui.theme().clone();
        let fill = Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Percent(1.0));
        ui.column(fill.clone(), |ui| {
            self.toolbar(ui, &document, &theme);
            ui.row(fill.clone().grow(1.0).shrink(1.0), |ui| {
                self.outline(ui, &document, &theme);
                self.preview(ui, &document, &theme);
                self.inspector(ui, &document, &theme);
            });
        });
    }
}

fn heading(theme: &Theme) -> Style {
    Style::default()
        .font_size(12.0)
        .font_weight(700)
        .foreground(theme.text_muted)
}

/// The stock field, sized by its container.
fn field() -> Style {
    Style {
        height: Length::Px(38.0),
        padding: 8.0,
        ..Style::button()
    }
    .font_size(14.0)
}

fn panel(theme: &Theme, width: f32) -> Style {
    Style::default()
        .width(Length::Px(width))
        .height(Length::Percent(1.0))
        .background(theme.surface)
}

impl Designer {
    fn toolbar(&self, ui: &mut Ui<'_, Msg>, document: &Document, theme: &Theme) {
        let bar = Style::default()
            .width(Length::Percent(1.0))
            .padding(8.0)
            .gap(8.0)
            .background(theme.surface)
            .align_items(glassmere::Align::Center);
        ui.row(bar, |ui| {
            let name = self.path.file_name().unwrap_or_default().to_string_lossy();
            ui.label(Label::new(name).style(Style::default().font_weight(700)));
            let mut pick = Button::new(if self.pick {
                "Click an element..."
            } else {
                "Pick element"
            })
            .on_click(Msg::TogglePick);
            if self.pick {
                pick = pick.style(
                    Style::button()
                        .background(theme.accent)
                        .foreground(theme.window),
                );
            }
            ui.button(pick);
            ui.tooltip("Select an element by clicking it in the preview");
            let sizes: Vec<&str> = SIZES.iter().map(|(name, _)| *name).collect();
            ui.combo_box(ComboBox::new("Preview size"), self.size, &sizes, Msg::Size);
            ui.button(Button::new("Reset data").on_click(Msg::ResetData));
            ui.tooltip("Back to the values of the file's data block");
            ui.container(Style::default().grow(1.0), |_| {});
            match &document.error {
                Some(error) => ui.label(
                    Label::new(error.to_string())
                        .style(Style::default().foreground(Color::rgb(248, 113, 113))),
                ),
                None => ui.label(Label::new("Saved changes show at once").style(heading(theme))),
            }
        });
    }

    fn outline(&self, ui: &mut Ui<'_, Msg>, document: &Document, theme: &Theme) {
        fn rows(nodes: &[Node], depth: usize, out: &mut Vec<(usize, String, Option<usize>)>) {
            for node in nodes {
                match node {
                    Node::Element(element) => {
                        let mut name = element.kind.clone();
                        if let Some(class) = &element.class {
                            name = format!("{name}.{class}");
                        }
                        if let Some(text) = &element.text {
                            let short: String = text.raw.chars().take(24).collect();
                            name = format!("{name}  \"{short}\"");
                        }
                        out.push((depth, name, Some(element.id)));
                        rows(&element.children, depth + 1, out);
                    }
                    Node::If(node) => {
                        out.push((depth, format!("if {}", node.condition), None));
                        rows(&node.then, depth + 1, out);
                        if !node.otherwise.is_empty() {
                            out.push((depth, "else".into(), None));
                            rows(&node.otherwise, depth + 1, out);
                        }
                    }
                    Node::For(node) => {
                        out.push((depth, format!("for {} in {}", node.item, node.list), None));
                        rows(&node.body, depth + 1, out);
                    }
                    _ => {}
                }
            }
        }
        let mut list = Vec::new();
        if let Some(markup) = &document.markup {
            rows(markup.nodes(), 0, &mut list);
        }
        ui.column(panel(theme, 250.0).padding(8.0).gap(6.0), |ui| {
            ui.label(Label::new("OUTLINE").style(heading(theme)));
            ui.scroll(
                Style::default()
                    .width(Length::Percent(1.0))
                    .grow(1.0)
                    .shrink(1.0),
                |ui| {
                    ui.column(
                        Style::default().width(Length::Percent(1.0)).gap(1.0),
                        |ui| {
                            for (index, (depth, name, id)) in list.into_iter().enumerate() {
                                ui.keyed(index.to_string(), |ui| {
                                    ui.row(Style::default().width(Length::Percent(1.0)), |ui| {
                                        ui.container(
                                            Style::default().width(Length::Px(depth as f32 * 14.0)),
                                            |_| {},
                                        );
                                        let Some(id) = id else {
                                            ui.label(
                                                Label::new(name).style(heading(theme).padding(5.0)),
                                            );
                                            return;
                                        };
                                        let chosen = self.selected.get() == Some(id);
                                        let style = Style::button()
                                            .padding(5.0)
                                            .radius(4.0)
                                            .grow(1.0)
                                            .font_size(13.0)
                                            .justify_content(glassmere::Justify::Start)
                                            .background(if chosen {
                                                theme.selection
                                            } else {
                                                theme.surface
                                            });
                                        ui.button(
                                            Button::new(name)
                                                .style(style)
                                                .on_click(Msg::Select(id)),
                                        );
                                    });
                                });
                            }
                        },
                    );
                },
            );
        });
    }

    fn preview(&self, ui: &mut Ui<'_, Msg>, document: &Document, theme: &Theme) {
        let stage = Style::default()
            .grow(1.0)
            .shrink(1.0)
            .height(Length::Percent(1.0))
            .padding(if SIZES[self.size].1.is_some() {
                24.0
            } else {
                0.0
            })
            .background(theme.window);
        ui.scroll(stage, |ui| {
            let frame = match SIZES[self.size].1 {
                Some((width, height)) => Style::default()
                    .width(Length::Px(width))
                    .height(Length::Px(height))
                    .background(theme.surface),
                None => Style::default()
                    .width(Length::Percent(1.0))
                    .height(Length::Percent(1.0)),
            };
            let mut area = EventArea::pointer().capturing();
            if self.pick {
                area = area.consuming();
            }
            let pick = self.pick;
            let watch = AreaBuilder::new(area).on_event(move |event| match event {
                UiEvent::PointerDown {
                    position: point,
                    button: PointerButton::Primary,
                    ..
                } if pick => Some(Msg::PickAt(point)),
                _ => None,
            });
            ui.event_area(frame, watch, |ui| {
                let Some(markup) = &document.markup else {
                    ui.label("Nothing to show until the file parses.");
                    return;
                };
                let mut options = ShowOptions::default().selected(self.selected.get());
                if let Some(folder) = self.path.parent() {
                    options = options.base_dir(folder);
                }
                markup.show_with(ui, &document.values, &options, Msg::View);
            });
        });
    }

    fn inspector(&self, ui: &mut Ui<'_, Msg>, document: &Document, theme: &Theme) {
        let wide = Style::default().width(Length::Percent(1.0));
        ui.scroll(panel(theme, 320.0), |ui| {
            ui.column(wide.clone().padding(10.0).gap(8.0), |ui| {
                ui.label(Label::new("ELEMENT").style(heading(theme)));
                let element = match (&document.markup, &document.error) {
                    (Some(markup), None) => self.selected.get().and_then(|id| markup.element(id)),
                    _ => None,
                };
                match element {
                    Some(element) => self.element(ui, element, theme),
                    None if document.error.is_some() => {
                        ui.label(
                            "The file has an error. It can be edited here again once it parses.",
                        );
                    }
                    None => ui.label(
                        Label::new("Select an element in the outline, or pick one in the preview.")
                            .style(wide.clone().wrap(glassmere::TextWrap::Word)),
                    ),
                }
                for (index, problem) in self.problem.iter().chain(&document.unsaved).enumerate() {
                    ui.keyed(format!("problem {index}"), |ui| {
                        ui.label(
                            Label::new(problem.as_str()).style(
                                wide.clone()
                                    .wrap(glassmere::TextWrap::Word)
                                    .foreground(Color::rgb(248, 113, 113)),
                            ),
                        );
                    });
                }

                ui.label(Label::new("DATA").style(heading(theme)));
                let names = document
                    .markup
                    .as_ref()
                    .map(Markup::references)
                    .unwrap_or_default();
                for name in names {
                    ui.keyed(format!("data {name}"), |ui| {
                        let to = name.clone();
                        if !matches!(
                            document.values.get(&name),
                            Some(Value::Bool(_) | Value::List(_) | Value::Record(_))
                        ) {
                            ui.label(
                                Label::new(name.as_str()).style(Style::default().font_size(12.0)),
                            );
                        }
                        match document.values.get(&name) {
                            Some(Value::Bool(value)) => {
                                ui.checkbox(name.as_str(), *value, move |value| {
                                    Msg::Data(to.clone(), value.into())
                                });
                            }
                            Some(Value::Number(value)) => {
                                ui.number_input(
                                    name.as_str(),
                                    *value,
                                    NumberOptions::default(),
                                    move |value| Msg::Data(to.clone(), value.into()),
                                );
                            }
                            Some(value @ (Value::List(_) | Value::Record(_))) => {
                                ui.label(Label::new(format!("{name}: {value}")).style(
                                    wide.clone().wrap(glassmere::TextWrap::Word).font_size(13.0),
                                ));
                            }
                            other => {
                                let text = other.map(Value::to_string).unwrap_or_default();
                                ui.text_input(
                                    TextInput::new(name.as_str())
                                        .style(field().width(Length::Percent(1.0))),
                                    &text,
                                    move |text| Msg::Data(to.clone(), text.into()),
                                );
                            }
                        }
                    });
                }

                ui.row(
                    wide.clone().gap(8.0).align_items(glassmere::Align::Center),
                    |ui| {
                        ui.label(Label::new("EVENTS").style(heading(theme).grow(1.0)));
                        ui.button(
                            Button::new("Clear")
                                .enabled(!self.log.is_empty())
                                .on_click(Msg::ClearLog),
                        );
                    },
                );
                let from = self.log.len().saturating_sub(8);
                for (index, line) in self.log.iter().enumerate().skip(from) {
                    ui.keyed(format!("event {index}"), |ui| {
                        ui.label(Label::new(line.as_str()).style(Style::default().font_size(13.0)));
                    });
                }
            });
        });
    }

    fn element(&self, ui: &mut Ui<'_, Msg>, element: &Element, theme: &Theme) {
        let wide = Style::default().width(Length::Percent(1.0));
        let draft = |field: &str, saved: &str| {
            self.drafts
                .get(field)
                .cloned()
                .unwrap_or_else(|| saved.to_owned())
        };
        ui.label(format!("{}, line {}", element.kind, element.line));
        let text = draft(
            "text",
            element.text.as_ref().map_or("", |text| text.raw.as_str()),
        );
        let caption = Style::default().font_size(12.0);
        ui.label(Label::new("Text").style(caption.clone()));
        ui.text_input(
            TextInput::new("Text").style(field().width(Length::Percent(1.0))),
            &text,
            Msg::Text,
        );
        let class = draft("class", element.class.as_deref().unwrap_or(""));
        ui.label(Label::new("Class").style(caption.clone()));
        ui.text_input(
            TextInput::new("Class").style(field().width(Length::Percent(1.0))),
            &class,
            Msg::Class,
        );

        // Of a property written twice only the last counts, and has a row.
        let properties = &element.properties;
        for (_, property) in properties.iter().enumerate().filter(|(index, property)| {
            !properties[index + 1..]
                .iter()
                .any(|later| later.name == property.name)
        }) {
            ui.keyed(format!("property {}", property.name), |ui| {
                ui.row(
                    wide.clone().gap(6.0).align_items(glassmere::Align::Center),
                    |ui| {
                        let name = property.name.clone();
                        let value = draft(&format!("property {name}"), &property.value);
                        ui.label(
                            Label::new(name.as_str())
                                .style(caption.clone().width(Length::Px(96.0))),
                        );
                        ui.text_input(
                            TextInput::new(name.as_str())
                                .style(field().width(Length::Px(60.0)).grow(1.0).shrink(1.0)),
                            &value,
                            move |value| Msg::Property(name.clone(), value),
                        );
                        ui.button(
                            Button::new("Remove")
                                .style(Style::button().padding(6.0).font_size(12.0))
                                .on_click(Msg::RemoveProperty(property.name.clone())),
                        );
                    },
                );
            });
        }

        ui.label(Label::new("ADD A PROPERTY").style(heading(theme)));
        ui.autocomplete(
            "Property name",
            &self.new_name,
            &suggest(&self.new_name, &PROPERTIES, 8),
            Msg::NewName,
        );
        ui.row(wide.clone().gap(6.0), |ui| {
            ui.text_input(
                TextInput::new("Property value")
                    .style(field().width(Length::Px(60.0)).grow(1.0).shrink(1.0))
                    .on_submit(Msg::AddProperty),
                &self.new_value,
                Msg::NewValue,
            );
            ui.button(Button::new("Add").on_click(Msg::AddProperty));
        });

        ui.label(Label::new("ARRANGE").style(heading(theme)));
        ui.row(wide.clone().gap(6.0), |ui| {
            ui.button(Button::new("Move up").on_click(Msg::Move(true)));
            ui.button(Button::new("Move down").on_click(Msg::Move(false)));
            ui.button(Button::new("Delete").on_click(Msg::Delete));
        });
        let kinds: Vec<&str> = PALETTE.iter().map(|(name, _)| *name).collect();
        ui.combo_box(
            ComboBox::new("New element"),
            self.palette,
            &kinds,
            Msg::Palette,
        );
        ui.row(wide.gap(6.0), |ui| {
            ui.button(Button::new("Add inside").on_click(Msg::Add(true)));
            ui.button(Button::new("Add after").on_click(Msg::Add(false)));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Designer, LOG_LINES, Msg, STARTER};
    use glassmere::Size;
    use glassmere::markup::MarkupEvent;
    use glassmere_testing::Harness;

    /// A view that sends events for as long as the designer is open leaves the
    /// newest lines in the log, not all of them.
    #[test]
    fn the_event_log_keeps_the_newest_lines() {
        let path = std::env::temp_dir().join(format!(
            "glassmere-designer-log-{}.glass",
            std::process::id()
        ));
        std::fs::write(&path, STARTER).unwrap();
        let mut harness = Harness::app(Size::new(1280.0, 800.0), Designer::open(&path).unwrap());
        for index in 0..LOG_LINES + 50 {
            harness.send(Msg::View(MarkupEvent {
                name: format!("go{index}"),
                ..MarkupEvent::default()
            }));
        }
        std::fs::remove_file(&path).unwrap();
        let log = &harness.state().log;
        assert_eq!(log.len(), LOG_LINES);
        assert_eq!(log.last().unwrap(), &format!("go{}()", LOG_LINES + 49));
        assert_eq!(log[0], "go50()");
    }
}
