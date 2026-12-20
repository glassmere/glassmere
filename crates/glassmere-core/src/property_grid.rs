//! The public types of the property grid: the messages it sends, the state
//! the application keeps for it, its options, and the trait that lets an enum
//! be edited as a drop-down. The grid itself is declared by `Ui::property_grid`.
use crate::Style;
use crate::collections::HashSet;
use alloc::string::String;

/// What a property grid sends when the user does something to it. A value
/// names its row by path, such as `Layout/Width`; the grid's own state (the
/// filter, a collapsed group, the name column's share) is applied with
/// [`PropertyGridState::apply`].
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum PropertyMsg {
    /// The filter box changed to this text.
    Filter(String),
    /// A group was opened or collapsed.
    Group {
        /// Path of the group: the names of the enclosing groups and of the group
        /// itself, joined with `/`, such as `Layout/Margins`.
        path: String,
        /// Whether the group is now collapsed: true when it was collapsed, false
        /// when it was opened.
        collapsed: bool,
    },
    /// The divider between the name and value columns moved: the name
    /// column's new share, between 0.0 and 1.0, of the header's width less the
    /// divider's own 6 logical pixels. The divider keeps the name column at
    /// least 80 and the value column at least 230 logical pixels wide, which
    /// is room for the widest editor, when the grid is wide enough for both.
    NameShare(f32),
    /// A number row was edited.
    Number {
        /// Path of the row, such as `Layout/Width`.
        path: String,
        /// The new value.
        value: f64,
    },
    /// A checkbox row was toggled.
    Bool {
        /// Path of the row.
        path: String,
        /// The new value.
        value: bool,
    },
    /// A text row was edited.
    Text {
        /// Path of the row.
        path: String,
        /// The new text.
        value: String,
    },
    /// A drop-down row had an entry chosen.
    Choice {
        /// Path of the row.
        path: String,
        /// Index of the chosen entry in the row's list of choices, counted from
        /// zero.
        value: usize,
    },
    /// A colour row was edited.
    Color {
        /// Path of the row.
        path: String,
        /// The new colour.
        value: glassmere_scene::Color,
    },
}

/// A fieldless enum that a property grid edits as a drop-down of its
/// variants. `#[derive(PropertyChoice)]` implements it, and
/// `#[derive(Properties)]` edits a field of such a type through it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no property editor",
    label = "no editor for a field of this type",
    note = "derive `PropertyChoice` for an enum, or mark the field `#[property(skip)]`, \
            `#[property(readonly)]`, `#[property(flatten)]` or `#[property(with = function)]`"
)]
pub trait PropertyChoice: Sized {
    /// What the drop-down lists, one name per variant in declaration order.
    const NAMES: &'static [&'static str];

    /// The position of this variant in `NAMES`.
    fn index(&self) -> usize;

    /// The variant at `index` in `NAMES`, and the last one past the end.
    fn from_index(index: usize) -> Self;
}

/// What a property grid remembers between frames. The app owns it, so it can
/// be saved with the rest of a workspace.
#[derive(Clone, Debug, PartialEq)]
pub struct PropertyGridState {
    /// Text of the filter box. Rows whose name, or the name of a group they
    /// are in, contains it show; case and surrounding whitespace are ignored.
    pub filter: String,
    /// Paths of collapsed groups, such as `Layout` or `Layout/Margins`.
    pub collapsed: HashSet<String>,
    /// The name column's share of the width, moved by the header's divider;
    /// 0.4 by default. [`PropertyGridState::apply`] stores a
    /// [`PropertyMsg::NameShare`] here clamped to 0.0..=1.0, and ignores one
    /// that is not finite. A share that would leave a column narrower than
    /// [`PropertyMsg::NameShare`] says, such as one saved for a wider window,
    /// is held to those limits where the grid is drawn; what is stored here
    /// stays as it was. A grid too narrow for both columns' minimums gives
    /// each the same part of its own.
    pub name_share: f32,
}

impl Default for PropertyGridState {
    fn default() -> Self {
        Self {
            filter: String::new(),
            collapsed: HashSet::new(),
            name_share: 0.4,
        }
    }
}

impl PropertyGridState {
    /// Applies the grid's own changes. Value changes are the application's to
    /// store, so they change nothing here.
    pub fn apply(&mut self, message: &PropertyMsg) {
        match message {
            PropertyMsg::Filter(text) => self.filter.clone_from(text),
            PropertyMsg::Group { path, collapsed } => {
                if *collapsed {
                    self.collapsed.insert(path.clone());
                } else {
                    self.collapsed.remove(path);
                }
            }
            PropertyMsg::NameShare(share) if share.is_finite() => {
                self.name_share = share.clamp(0.0, 1.0);
            }
            _ => {}
        }
    }
}

/// Options of `Ui::property_grid`: its accessible name, whether it has a
/// filter box, whether its rows scroll, and its style.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct PropertyGridOptions {
    /// Names the grid in the accessible name of the filter box, which the
    /// default messages make `Filter` followed by this label. Empty (the
    /// default) is the built-in name, `Properties` in English. Unused while
    /// `filter` is false.
    pub label: String,
    /// Whether the filter box shows.
    pub filter: bool,
    /// Rows scroll inside this height, in logical pixels, and only the ones in
    /// view and a few beyond are declared; `None` lets the grid grow and
    /// declares every row.
    pub height: Option<f32>,
    /// Style of the whole grid; full width unless it sets a width. Its `gap`
    /// is replaced by 4.
    pub style: Style,
}

impl Default for PropertyGridOptions {
    fn default() -> Self {
        Self {
            label: String::new(),
            filter: true,
            height: None,
            style: Style::default(),
        }
    }
}

impl PropertyGridOptions {
    /// Options with `label` as the accessible name and the defaults otherwise:
    /// the filter box shows and the grid grows to hold every row.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            ..Self::default()
        }
    }

    /// Sets whether the filter box shows.
    pub fn filter(mut self, filter: bool) -> Self {
        self.filter = filter;
        self
    }

    /// Makes the rows scroll inside `height`, in logical pixels, and declares
    /// only the rows in view and a few beyond. Without it the grid grows and
    /// declares every row.
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    /// Sets the style of the whole grid. It is full width unless the style
    /// sets a width, and its `gap` is replaced by 4.
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }
}
