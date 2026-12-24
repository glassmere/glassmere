//! The app-owned docking model: a tree of splits and tab groups, in-window
//! floating groups and detached windows, with a small text format.
//!
//! ```text
//! dock v1
//! main {
//!     split horizontal 0.25 {
//!         tabs 0 "files" "search"
//!         split vertical 0.7 {
//!             tabs 1 "editor" "preview"
//!             tabs 0 "output"
//!         }
//!     }
//! }
//! float 120 80 320 240 { tabs 0 "inspector" }
//! window 1 640 480 { tabs 0 "console" }
//! ```
use crate::Axis;
use crate::controls::DockAction;
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt::Write as _;

/// Identifies a detached window within a [`DockLayout`]. When a panel is moved
/// to a new window ([`DockTarget::Window`]) the layout gives the window an id
/// one more than the largest id among its windows, or 1 when it has none. The
/// id is the number after `window` in the text form.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DockWindowId(pub u64);

/// Which part of a target group, or which edge of a dock area, a panel is
/// dropped on. A floating group is never split: dropping on any zone of one
/// adds the panel to its tabs.
///
/// A zone is a side of the layout, not of the screen: `Left` and `Top` are the
/// first side of a split and `Right` and `Bottom` the second, as
/// [`DockLayout::move_panel`] uses them. A drag onto a drop indicator does the
/// mapping: the indicator and preview on the left of the screen make a `Right`
/// move in a right-to-left layout, so the panel lands where they showed it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DockZone {
    /// The panel becomes the first side of a new horizontal split with the
    /// group. The first side is on the left in a left-to-right layout and on
    /// the right in a right-to-left one.
    Left,
    /// The panel becomes the second side of a new horizontal split with the
    /// group: on the right in a left-to-right layout, on the left in a
    /// right-to-left one.
    Right,
    /// The panel becomes the first side of a new vertical split with the group,
    /// above it.
    Top,
    /// The panel becomes the second side of a new vertical split with the
    /// group, below it.
    Bottom,
    /// The panel joins the group's tabs, as the last tab, instead of splitting
    /// it.
    Center,
}

impl DockZone {
    /// The zone that puts a panel on the side of the screen this one names, in
    /// a window that reads right to left when `rtl`: `Left` and `Right` trade
    /// places there, the other zones stay.
    pub(crate) fn for_layout(self, rtl: bool) -> Self {
        match self {
            Self::Left if rtl => Self::Right,
            Self::Right if rtl => Self::Left,
            other => other,
        }
    }
}

/// One dock surface: the main window's dock or a detached window's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DockArea {
    /// The dock of the main window: the layout's root tree and its floating
    /// groups.
    Main,
    /// The dock of one detached window, by id.
    Window(DockWindowId),
}

/// Where a panel currently lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DockPlace {
    /// In the main window's root tree.
    Main,
    /// In a floating group of the main window; the number is the group's index
    /// in [`DockLayout::floating`], back to front.
    Float(usize),
    /// In the tree of a detached window.
    Window(DockWindowId),
}

/// Where [`DockLayout::move_panel`] puts a panel.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum DockTarget {
    /// Beside (or, for `Center`, into) the group that contains `anchor`.
    Group {
        /// Id of a panel in the target group. When it is the moved panel
        /// itself, another panel of its group stands in for it.
        anchor: String,
        /// Which side of that group the panel goes on, or `Center` to join its
        /// tabs.
        zone: DockZone,
    },
    /// Into the group that contains `anchor`, at tab position `index`.
    Tab {
        /// Id of a panel in the target group. When it is the moved panel
        /// itself, another panel of its group stands in for it.
        anchor: String,
        /// Position in the group's list of panels ([`DockTabs::panels`]),
        /// counted from zero; a value past the end appends. When the panel is
        /// already in the group, the position is counted in the list as it is
        /// before the move, with the panel still in it. A drag onto a tab strip
        /// reports the position right after the panel whose tab it was
        /// dropped after (0 when dropped before the first tab), so panels the
        /// app does not declare, which have no tab, do not change where the
        /// panel lands among the others.
        index: usize,
    },
    /// Along a whole edge of an area; `Center` joins its first group.
    Edge {
        /// The dock surface whose edge is used.
        area: DockArea,
        /// The edge to dock along. The new panel takes a quarter of the area on
        /// that side; `Center` instead adds it as the last tab of the first
        /// group of the area's tree. When the main area has no tree, the panel
        /// becomes its only group, whatever the zone.
        zone: DockZone,
    },
    /// A floating group inside the main window, relative to the dock.
    Float {
        /// Left edge of the group, in logical pixels from the dock's top-left
        /// corner.
        x: f32,
        /// Top edge of the group, in logical pixels from the dock's top-left
        /// corner.
        y: f32,
        /// Width of the group in logical pixels.
        width: f32,
        /// Height of the group in logical pixels.
        height: f32,
    },
    /// A new detached window of this size.
    Window {
        /// Width of the new window, stored as [`DockWindow::width`].
        width: f32,
        /// Height of the new window, stored as [`DockWindow::height`].
        height: f32,
    },
}

/// A group of panels shown as tabs, one visible at a time.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DockTabs {
    /// Panel ids in tab order. The first tab is at the start side of the strip:
    /// the left in a left-to-right layout.
    pub panels: Vec<String>,
    /// Index into `panels` of the selected tab. [`DockLayout::normalize`]
    /// clamps it to the last tab.
    pub active: usize,
}

/// A node of a dock tree: a tab group or a split of two nodes.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum DockNode {
    /// A leaf: one group of tabbed panels.
    Tabs(DockTabs),
    /// `Axis::Horizontal` places `first` before `second` side by side (`first`
    /// is on the left in a left-to-right layout); `fraction` is the first
    /// side's share.
    Split {
        /// Whether the two sides sit side by side ([`Axis::Horizontal`]) or one
        /// above the other.
        axis: Axis,
        /// The first side's share of the split's length.
        /// [`DockLayout::normalize`] keeps it between 0.05 and 0.95, and makes
        /// it 0.5 when it is not finite.
        fraction: f32,
        /// The first side: the upper one of a vertical split, and the left one
        /// of a horizontal split in a left-to-right layout (the right one in a
        /// right-to-left layout).
        first: Box<DockNode>,
        /// The second side: the lower one of a vertical split, and the right
        /// one of a horizontal split in a left-to-right layout (the left one in
        /// a right-to-left layout).
        second: Box<DockNode>,
    },
}

/// A floating tab group inside the main window.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DockFloat {
    /// Left edge, in logical pixels from the dock's top-left corner.
    pub x: f32,
    /// Top edge, in logical pixels from the dock's top-left corner.
    pub y: f32,
    /// Width in logical pixels. [`DockLayout::normalize`] makes it at least
    /// 160.
    pub width: f32,
    /// Height in logical pixels. [`DockLayout::normalize`] makes it at least
    /// 100.
    pub height: f32,
    /// The panels in the group. The group is identified in dock actions by its
    /// first panel.
    pub tabs: DockTabs,
}

/// A detached window's part of the layout. The layout only describes it: the
/// application opens an operating-system window for each one (see
/// [`Effects::open_window`](crate::Effects::open_window)) and declares its dock
/// with `Ui::dock_window`.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DockWindow {
    /// The id the layout and [`DockArea::Window`] refer to the window by.
    pub id: DockWindowId,
    /// Width of the window. The layout only stores it; an app passes it on as
    /// the size of the window it opens ([`WindowRequest::size`] is in logical
    /// pixels). [`DockLayout::normalize`] makes it at least 200.
    ///
    /// [`WindowRequest::size`]: crate::WindowRequest::size
    pub width: f32,
    /// Height of the window, used like `width`. [`DockLayout::normalize`] makes
    /// it at least 150.
    pub height: f32,
    /// The window's tree of splits and tab groups.
    pub root: DockNode,
}

/// Panels are identified by app-chosen strings. Ids the app no longer declares
/// are skipped when rendering, so old saved layouts keep loading.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DockLayout {
    /// The tree of the main window's dock, or `None` when it holds nothing.
    pub root: Option<DockNode>,
    /// Back to front.
    pub floating: Vec<DockFloat>,
    /// The detached windows.
    pub windows: Vec<DockWindow>,
}

/// Why [`DockLayout::parse`] rejected a text.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct DockLayoutError {
    /// The line the error is reported on, counted from 1: the line of the
    /// offending token; the line of the `split` or `float` word for an error
    /// about that whole block; or the last line of the text when it ends too
    /// early.
    pub line: usize,
    /// What is wrong, in plain words.
    pub message: String,
}
impl core::fmt::Display for DockLayoutError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "dock layout line {}: {}", self.line, self.message)
    }
}
impl core::error::Error for DockLayoutError {}

impl DockTabs {
    fn of(panel: &str) -> Self {
        Self {
            panels: vec![panel.to_owned()],
            active: 0,
        }
    }

    /// Removes the panels `keep` rejects, leaving the selected one selected; a
    /// removed selection passes to the tab that followed it.
    fn retain(&mut self, mut keep: impl FnMut(&String) -> bool) {
        let (mut index, mut before) = (0, 0);
        self.panels.retain(|id| {
            let kept = keep(id);
            before += usize::from(!kept && index < self.active);
            index += 1;
            kept
        });
        self.active -= before;
    }
}

impl DockNode {
    /// A tab group of the given panel ids in the given order, with the first
    /// tab selected.
    pub fn tabs<S: Into<String>>(panels: impl IntoIterator<Item = S>) -> Self {
        Self::Tabs(DockTabs {
            panels: panels.into_iter().map(Into::into).collect(),
            active: 0,
        })
    }
    /// A horizontal split: `first` before `second`, which is `first` left of
    /// `second` in a left-to-right layout.
    #[must_use]
    pub fn row(fraction: f32, first: Self, second: Self) -> Self {
        Self::Split {
            axis: Axis::Horizontal,
            fraction,
            first: Box::new(first),
            second: Box::new(second),
        }
    }
    /// A vertical split: `first` above `second`.
    #[must_use]
    pub fn column(fraction: f32, first: Self, second: Self) -> Self {
        Self::Split {
            axis: Axis::Vertical,
            fraction,
            first: Box::new(first),
            second: Box::new(second),
        }
    }

    fn groups<'a>(&'a self, out: &mut Vec<&'a DockTabs>) {
        match self {
            Self::Tabs(tabs) => out.push(tabs),
            Self::Split { first, second, .. } => {
                first.groups(out);
                second.groups(out);
            }
        }
    }

    fn groups_mut<'a>(&'a mut self, out: &mut Vec<&'a mut DockTabs>) {
        match self {
            Self::Tabs(tabs) => out.push(tabs),
            Self::Split { first, second, .. } => {
                first.groups_mut(out);
                second.groups_mut(out);
            }
        }
    }

    /// The first tab group in reading order; every node has one.
    fn first_group_mut(&mut self) -> &mut DockTabs {
        match self {
            Self::Tabs(tabs) => tabs,
            Self::Split { first, .. } => first.first_group_mut(),
        }
    }

    /// The tab-group node that contains `panel`.
    fn group_node_mut(&mut self, panel: &str) -> Option<&mut DockNode> {
        match self {
            Self::Tabs(tabs) => tabs.panels.iter().any(|id| id == panel).then_some(self),
            Self::Split { first, second, .. } => first
                .group_node_mut(panel)
                .or_else(|| second.group_node_mut(panel)),
        }
    }

    /// Drops empty groups, collapses one-sided splits and repairs numbers.
    fn normalized(self) -> Option<Self> {
        match self {
            Self::Tabs(mut tabs) => {
                if tabs.panels.is_empty() {
                    return None;
                }
                tabs.active = tabs.active.min(tabs.panels.len() - 1);
                Some(Self::Tabs(tabs))
            }
            Self::Split {
                axis,
                fraction,
                first,
                second,
            } => match (first.normalized(), second.normalized()) {
                (Some(first), Some(second)) => Some(Self::Split {
                    axis,
                    fraction: if fraction.is_finite() {
                        fraction.clamp(SHARE_MIN, SHARE_MAX)
                    } else {
                        0.5
                    },
                    first: Box::new(first),
                    second: Box::new(second),
                }),
                (one, other) => one.or(other),
            },
        }
    }

    /// How many splits are nested in this node, itself included.
    fn depth(&self) -> usize {
        match self {
            Self::Tabs(_) => 0,
            Self::Split { first, second, .. } => 1 + first.depth().max(second.depth()),
        }
    }

    fn wrap(&mut self, zone: DockZone, panel: &str) {
        let fresh = Self::Tabs(DockTabs::of(panel));
        let old = core::mem::replace(self, Self::Tabs(DockTabs::default()));
        *self = match zone {
            DockZone::Left => Self::row(0.5, fresh, old),
            DockZone::Right => Self::row(0.5, old, fresh),
            DockZone::Top => Self::column(0.5, fresh, old),
            DockZone::Bottom | DockZone::Center => Self::column(0.5, old, fresh),
        };
    }

    #[expect(
        clippy::let_underscore_must_use,
        reason = "writing to a String cannot fail"
    )]
    fn write(&self, out: &mut String, depth: usize) {
        let indent = "    ".repeat(depth);
        match self {
            Self::Tabs(tabs) => {
                let _ = write!(out, "{indent}tabs {}", tabs.active);
                for panel in &tabs.panels {
                    let _ = write!(out, " {}", quote(panel));
                }
                out.push('\n');
            }
            Self::Split {
                axis,
                fraction,
                first,
                second,
            } => {
                let axis = match axis {
                    Axis::Horizontal => "horizontal",
                    Axis::Vertical => "vertical",
                };
                let _ = writeln!(out, "{indent}split {axis} {fraction} {{");
                first.write(out, depth + 1);
                second.write(out, depth + 1);
                let _ = writeln!(out, "{indent}}}");
            }
        }
    }
}

fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

impl DockLayout {
    /// A layout whose main dock holds `root`, with no floating groups and no
    /// detached windows.
    #[must_use]
    pub fn new(root: DockNode) -> Self {
        Self {
            root: Some(root),
            ..Self::default()
        }
    }

    /// Does what a dock change asks of the layout: the change a message from
    /// `Ui::dock` carries. The view only declares; `update` calls this.
    /// Returns whether the layout changed, so an application can save it only
    /// then. It is false when the action names a panel, float or split the
    /// layout does not have, and when the action leaves the layout as it was:
    /// [`DockAction::Raise`] of the frontmost float, and
    /// [`DockAction::FloatRect`] of the frontmost float with the rectangle it
    /// already has once [`DockLayout::normalize`] has repaired the numbers
    /// given (a width under 160 becomes 160, a height under 100 becomes 100),
    /// and [`DockAction::Ratio`] of the share the split already has once it is
    /// kept between 0.05 and 0.95, are no change.
    pub fn apply(&mut self, action: DockAction) -> bool {
        // The two float actions are told apart by what they leave behind.
        let floats = matches!(action, DockAction::Raise(_) | DockAction::FloatRect { .. })
            .then(|| self.floating.clone());
        let changed = match action {
            DockAction::Move { panel, target } => self.move_panel(&panel, target),
            DockAction::FloatRect {
                float,
                x,
                y,
                width,
                height,
            } => {
                // A float being moved or resized is also the frontmost one.
                match self.floating_index(&float) {
                    Some(index) => {
                        let mut target = self.floating.remove(index);
                        (target.x, target.y, target.width, target.height) = (x, y, width, height);
                        self.floating.push(target);
                        true
                    }
                    None => false,
                }
            }
            DockAction::Raise(float) => match self.floating_index(&float) {
                Some(index) => {
                    let raised = self.floating.remove(index);
                    self.floating.push(raised);
                    true
                }
                None => false,
            },
            DockAction::Select(panel) => {
                let mut changed = false;
                for tabs in self.all_groups_mut() {
                    if let Some(index) = tabs.panels.iter().position(|id| *id == panel) {
                        changed = tabs.active != index;
                        tabs.active = index;
                        break;
                    }
                }
                changed
            }
            DockAction::Close(panel) => self.close(&panel),
            DockAction::Ratio {
                area,
                path,
                fraction,
            } => match self.split_fraction_mut(area, &path) {
                Some(share) if fraction.is_finite() => {
                    // What `normalize` keeps, so `changed` is what is stored.
                    let fraction = fraction.clamp(SHARE_MIN, SHARE_MAX);
                    let changed = *share != fraction;
                    *share = fraction;
                    changed
                }
                _ => false,
            },
        };
        self.normalize();
        floats.map_or(changed, |floats| floats != self.floating)
    }

    fn floating_index(&self, float: &str) -> Option<usize> {
        self.floating
            .iter()
            .position(|candidate| candidate.tabs.panels.first().map(String::as_str) == Some(float))
    }

    /// The share of the split at `path` from the area's root, if there is one.
    fn split_fraction_mut(&mut self, area: DockArea, path: &[usize]) -> Option<&mut f32> {
        let mut node = match area {
            DockArea::Main => self.root.as_mut()?,
            DockArea::Window(id) => {
                &mut self.windows.iter_mut().find(|window| window.id == id)?.root
            }
        };
        for &step in path {
            let DockNode::Split { first, second, .. } = node else {
                return None;
            };
            node = match step {
                0 => &mut **first,
                1 => &mut **second,
                _ => return None,
            };
        }
        match node {
            DockNode::Split { fraction, .. } => Some(fraction),
            DockNode::Tabs(_) => None,
        }
    }

    fn all_groups(&self) -> Vec<&DockTabs> {
        let mut groups = Vec::new();
        if let Some(root) = &self.root {
            root.groups(&mut groups);
        }
        groups.extend(self.floating.iter().map(|float| &float.tabs));
        for window in &self.windows {
            window.root.groups(&mut groups);
        }
        groups
    }

    fn all_groups_mut(&mut self) -> Vec<&mut DockTabs> {
        let mut groups = Vec::new();
        if let Some(root) = &mut self.root {
            root.groups_mut(&mut groups);
        }
        groups.extend(self.floating.iter_mut().map(|float| &mut float.tabs));
        for window in &mut self.windows {
            window.root.groups_mut(&mut groups);
        }
        groups
    }

    /// Every panel id, main area first.
    #[must_use]
    pub fn panels(&self) -> Vec<&str> {
        self.all_groups()
            .into_iter()
            .flat_map(|tabs| tabs.panels.iter().map(String::as_str))
            .collect()
    }

    /// Whether the panel is anywhere in the layout: the main tree, a floating
    /// group or a detached window.
    #[must_use]
    pub fn contains(&self, panel: &str) -> bool {
        self.panels().contains(&panel)
    }

    /// The ids sharing a tab group with `panel`, itself included.
    #[must_use]
    pub fn group_of(&self, panel: &str) -> Option<&[String]> {
        self.all_groups()
            .into_iter()
            .find(|tabs| tabs.panels.iter().any(|id| id == panel))
            .map(|tabs| tabs.panels.as_slice())
    }

    /// Where the panel currently is, or `None` when it is not in the layout.
    #[must_use]
    pub fn place_of(&self, panel: &str) -> Option<DockPlace> {
        let has = |tabs: &DockTabs| tabs.panels.iter().any(|id| id == panel);
        let in_node = |node: &DockNode| {
            let mut groups = Vec::new();
            node.groups(&mut groups);
            groups.into_iter().any(has)
        };
        if self.root.as_ref().is_some_and(in_node) {
            return Some(DockPlace::Main);
        }
        if let Some(index) = self.floating.iter().position(|float| has(&float.tabs)) {
            return Some(DockPlace::Float(index));
        }
        self.windows
            .iter()
            .find(|window| in_node(&window.root))
            .map(|window| DockPlace::Window(window.id))
    }

    /// The tab groups of one area in tab order; the main area's floating
    /// groups follow its tree.
    #[must_use]
    pub fn groups_in(&self, area: DockArea) -> Vec<&[String]> {
        let mut groups = Vec::new();
        match area {
            DockArea::Main => {
                if let Some(root) = &self.root {
                    root.groups(&mut groups);
                }
                groups.extend(self.floating.iter().map(|float| &float.tabs));
            }
            DockArea::Window(id) => {
                if let Some(window) = self.window(id) {
                    window.root.groups(&mut groups);
                }
            }
        }
        groups
            .into_iter()
            .map(|tabs| tabs.panels.as_slice())
            .collect()
    }

    /// The detached window with this id, if the layout has it.
    #[must_use]
    pub fn window(&self, id: DockWindowId) -> Option<&DockWindow> {
        self.windows.iter().find(|window| window.id == id)
    }

    /// Selects the panel's tab. False when the panel is not in the layout.
    pub fn activate(&mut self, panel: &str) -> bool {
        for tabs in self.all_groups_mut() {
            if let Some(index) = tabs.panels.iter().position(|id| id == panel) {
                tabs.active = index;
                return true;
            }
        }
        false
    }

    /// Brings a panel into view: selects it, or adds it to the main area's
    /// first group when it is not in the layout.
    pub fn show(&mut self, panel: &str) {
        if !self.activate(panel) {
            self.insert(
                panel,
                &DockTarget::Edge {
                    area: DockArea::Main,
                    zone: DockZone::Center,
                },
            );
        }
    }

    /// Removes the panel from the layout, wherever it is, and drops any group
    /// or window left empty. Returns whether the panel was there.
    /// [`DockLayout::show`] adds it again, to the main tree's first group.
    pub fn close(&mut self, panel: &str) -> bool {
        let removed = self.take(panel);
        self.normalize();
        removed
    }

    /// Removes every panel the predicate rejects, for example ids a newer
    /// version of the app no longer has.
    pub fn retain_panels(&mut self, mut keep: impl FnMut(&str) -> bool) {
        for tabs in self.all_groups_mut() {
            tabs.retain(|id| keep(id));
        }
        self.normalize();
    }

    /// Moves a detached window's panels into the main area, as tabs of its
    /// first group (see [`DockLayout::show`]), and forgets the window. False
    /// when there is no such window.
    pub fn redock(&mut self, id: DockWindowId) -> bool {
        let Some(index) = self.windows.iter().position(|window| window.id == id) else {
            return false;
        };
        let window = self.windows.remove(index);
        let mut groups = Vec::new();
        window.root.groups(&mut groups);
        for panel in groups.into_iter().flat_map(|tabs| &tabs.panels) {
            self.show(panel);
        }
        true
    }

    /// Forgets a detached window and returns the panels it held.
    pub fn remove_window(&mut self, id: DockWindowId) -> Vec<String> {
        let Some(index) = self.windows.iter().position(|window| window.id == id) else {
            return Vec::new();
        };
        let mut groups = Vec::new();
        let window = self.windows.remove(index);
        window.root.groups(&mut groups);
        groups
            .into_iter()
            .flat_map(|tabs| tabs.panels.clone())
            .collect()
    }

    /// Moves a panel. False (and no change) when the panel is not in the
    /// layout, the target names an anchor panel or a detached window the layout
    /// does not have, a new window would need an id past `u64::MAX`, the move
    /// would nest splits deeper than [`DockLayout::parse`] reads (64 levels),
    /// or it would change nothing. The only panel of a detached window is not
    /// moved to a new one. The zones of the target are sides of the layout,
    /// not of the screen: see [`DockZone`].
    pub fn move_panel(&mut self, panel: &str, target: DockTarget) -> bool {
        if !self.contains(panel) {
            return false;
        }
        // An anchor must survive the panel's removal: use a group mate instead.
        let mate = |layout: &Self| {
            layout
                .group_of(panel)
                .and_then(|group| group.iter().find(|id| *id != panel).cloned())
        };
        let target = match target {
            DockTarget::Group { anchor, zone } if anchor == panel => match mate(self) {
                Some(anchor) if zone != DockZone::Center => DockTarget::Group { anchor, zone },
                _ => return false,
            },
            DockTarget::Tab { anchor, index } if anchor == panel => match mate(self) {
                Some(anchor) => DockTarget::Tab { anchor, index },
                None => return false,
            },
            other => other,
        };
        match &target {
            DockTarget::Group { anchor, zone } => {
                let same_group = self
                    .group_of(anchor)
                    .is_some_and(|group| group.iter().any(|id| id == panel));
                if !self.contains(anchor) || (*zone == DockZone::Center && same_group) {
                    return false;
                }
            }
            DockTarget::Tab { anchor, .. } if !self.contains(anchor) => return false,
            DockTarget::Edge {
                area: DockArea::Window(id),
                ..
            } if self.window(*id).is_none() => return false,
            DockTarget::Window { .. } if self.alone_in_window(panel) => return false,
            _ => {}
        }
        let target = match target {
            // Tab positions are given in the strip the user sees, which still
            // holds the dragged tab when it is reordered within its own group.
            DockTarget::Tab { anchor, index } => {
                let before = self
                    .group_of(&anchor)
                    .and_then(|group| group.iter().position(|id| id == panel))
                    .is_some_and(|position| position < index);
                DockTarget::Tab {
                    anchor,
                    index: index - usize::from(before),
                }
            }
            other => other,
        };
        let before = self.clone();
        self.take(panel);
        if !self.insert(panel, &target) {
            *self = before;
            return false;
        }
        self.normalize();
        // A deeper tree could be saved but not loaded again.
        if self.depth() > MAX_DEPTH.max(before.depth()) {
            *self = before;
            return false;
        }
        *self != before
    }

    fn alone_in_window(&self, panel: &str) -> bool {
        self.windows
            .iter()
            .any(|window| matches!(&window.root, DockNode::Tabs(tabs) if tabs.panels == [panel]))
    }

    /// The deepest nesting of splits in any tree of the layout.
    fn depth(&self) -> usize {
        self.root
            .iter()
            .chain(self.windows.iter().map(|window| &window.root))
            .map(DockNode::depth)
            .max()
            .unwrap_or(0)
    }

    /// Removes the id without normalizing, so containers survive until
    /// insertion.
    fn take(&mut self, panel: &str) -> bool {
        let mut removed = false;
        for tabs in self.all_groups_mut() {
            if let Some(index) = tabs.panels.iter().position(|id| id == panel) {
                tabs.panels.remove(index);
                if index < tabs.active || tabs.active >= tabs.panels.len() {
                    tabs.active = tabs.active.saturating_sub(1);
                }
                removed = true;
            }
        }
        removed
    }

    /// An id above every window's, or `None` when `u64::MAX` is in use.
    fn next_window_id(&self) -> Option<DockWindowId> {
        let top = self.windows.iter().map(|window| window.id.0).max();
        top.map_or(Some(1), |top| top.checked_add(1))
            .map(DockWindowId)
    }

    fn insert(&mut self, panel: &str, target: &DockTarget) -> bool {
        match target {
            DockTarget::Tab { anchor, index } => {
                let Some(tabs) = self
                    .all_groups_mut()
                    .into_iter()
                    .find(|tabs| tabs.panels.iter().any(|id| id == anchor))
                else {
                    return false;
                };
                let index = (*index).min(tabs.panels.len());
                tabs.panels.insert(index, panel.to_owned());
                tabs.active = index;
                true
            }
            DockTarget::Group { anchor, zone } => {
                let floating = self
                    .floating
                    .iter()
                    .any(|float| float.tabs.panels.iter().any(|id| id == anchor));
                // Floating groups do not split.
                if *zone == DockZone::Center || floating {
                    return self.insert(
                        panel,
                        &DockTarget::Tab {
                            anchor: anchor.clone(),
                            index: usize::MAX,
                        },
                    );
                }
                let node = self
                    .root
                    .iter_mut()
                    .chain(self.windows.iter_mut().map(|window| &mut window.root))
                    .find_map(|root| root.group_node_mut(anchor));
                node.map(|node| node.wrap(*zone, panel)).is_some()
            }
            DockTarget::Edge { area, zone } => {
                let root = match area {
                    DockArea::Main => match &mut self.root {
                        Some(root) => root,
                        None => {
                            self.root = Some(DockNode::Tabs(DockTabs::of(panel)));
                            return true;
                        }
                    },
                    DockArea::Window(id) => {
                        match self.windows.iter_mut().find(|window| window.id == *id) {
                            Some(window) => &mut window.root,
                            None => return false,
                        }
                    }
                };
                if *zone == DockZone::Center {
                    let tabs = root.first_group_mut();
                    tabs.panels.push(panel.to_owned());
                    tabs.active = tabs.panels.len() - 1;
                    return true;
                }
                root.wrap(*zone, panel);
                // A whole-edge dock starts as a quarter, not a half.
                if let DockNode::Split { fraction, .. } = root {
                    *fraction = match zone {
                        DockZone::Left | DockZone::Top => 0.25,
                        _ => 0.75,
                    };
                }
                true
            }
            DockTarget::Float {
                x,
                y,
                width,
                height,
            } => {
                self.floating.push(DockFloat {
                    x: *x,
                    y: *y,
                    width: *width,
                    height: *height,
                    tabs: DockTabs::of(panel),
                });
                true
            }
            DockTarget::Window { width, height } => {
                let Some(id) = self.next_window_id() else {
                    return false;
                };
                self.windows.push(DockWindow {
                    id,
                    width: *width,
                    height: *height,
                    root: DockNode::Tabs(DockTabs::of(panel)),
                });
                true
            }
        }
    }

    /// Drops empty groups, floats and windows, collapses one-sided splits,
    /// removes duplicate panel ids (the first one in [`DockLayout::panels`]
    /// order stays) and windows with an id already used, and repairs
    /// out-of-range numbers. [`DockLayout::apply`], [`DockLayout::close`],
    /// [`DockLayout::retain_panels`], [`DockLayout::move_panel`] and
    /// [`DockLayout::parse`] call it. `Ui::dock` only reads the layout, so call
    /// this on a layout that was built by hand or deserialized.
    pub fn normalize(&mut self) {
        let mut seen = crate::collections::HashSet::new();
        for tabs in self.all_groups_mut() {
            tabs.retain(|id| seen.insert(id.clone()));
        }
        self.root = self.root.take().and_then(DockNode::normalized);
        self.floating.retain_mut(|float| {
            float.tabs.active = float
                .tabs
                .active
                .min(float.tabs.panels.len().saturating_sub(1));
            for value in [&mut float.x, &mut float.y] {
                if !value.is_finite() {
                    *value = 0.0;
                }
            }
            float.width = finite_or(float.width, 320.0).max(160.0);
            float.height = finite_or(float.height, 240.0).max(100.0);
            !float.tabs.panels.is_empty()
        });
        let mut ids = crate::collections::HashSet::new();
        self.windows = core::mem::take(&mut self.windows)
            .into_iter()
            .filter_map(|window| {
                Some(DockWindow {
                    width: finite_or(window.width, 640.0).max(200.0),
                    height: finite_or(window.height, 480.0).max(150.0),
                    root: window.root.normalized()?,
                    id: window.id,
                })
            })
            .filter(|window| ids.insert(window.id))
            .collect();
    }

    /// Writes the layout in the text form that [`DockLayout::parse`] reads.
    /// For a normalized layout whose panel ids contain no line break, parsing
    /// the result gives back an equal layout.
    #[must_use]
    #[expect(
        clippy::let_underscore_must_use,
        reason = "writing to a String cannot fail"
    )]
    pub fn to_text(&self) -> String {
        let mut out = String::from("dock v1\n");
        out.push_str("main {\n");
        if let Some(root) = &self.root {
            root.write(&mut out, 1);
        }
        out.push_str("}\n");
        for float in &self.floating {
            let _ = writeln!(
                out,
                "float {} {} {} {} {{",
                float.x, float.y, float.width, float.height
            );
            DockNode::Tabs(float.tabs.clone()).write(&mut out, 1);
            out.push_str("}\n");
        }
        for window in &self.windows {
            let _ = writeln!(
                out,
                "window {} {} {} {{",
                window.id.0, window.width, window.height
            );
            window.root.write(&mut out, 1);
            out.push_str("}\n");
        }
        out
    }

    /// Reads a layout from the text form: a `dock v1` header, then, in any
    /// order, at most one `main { .. }` block and any number of `float` and
    /// `window` blocks. Without a `main` block the layout has no tree. A `//`
    /// starts a comment that runs to the end of the line; a lone `/` is an
    /// error. See the module documentation for an example. The result is
    /// normalized, so duplicate panel ids and out-of-range numbers are
    /// repaired. Splits may nest 64 levels deep. Returns a [`DockLayoutError`]
    /// naming the line of the problem; a problem in the characters (an
    /// unclosed string, a bad escape, a lone `/`) is reported before any
    /// problem in the structure, wherever each is.
    ///
    /// # Errors
    ///
    /// Returns a [`DockLayoutError`] naming the line of the problem when the
    /// text is not a valid layout.
    pub fn parse(text: &str) -> Result<Self, DockLayoutError> {
        let mut parser = Parser {
            tokens: tokenize(text)?,
            position: 0,
            last_line: text.lines().count().max(1),
            depth: 0,
        };
        parser.word("dock")?;
        parser.word("v1")?;
        let mut layout = Self::default();
        let mut main_seen = false;
        while let Some((line, token)) = parser.next() {
            match token {
                Token::Word(word) if word == "main" => {
                    if core::mem::replace(&mut main_seen, true) {
                        return fail(line, "`main` appears twice");
                    }
                    parser.open()?;
                    if !parser.closes() {
                        layout.root = Some(parser.node()?);
                    }
                    parser.close()?;
                }
                Token::Word(word) if word == "float" => {
                    let [x, y, width, height] = [
                        parser.number()?,
                        parser.number()?,
                        parser.number()?,
                        parser.number()?,
                    ];
                    parser.open()?;
                    let DockNode::Tabs(tabs) = parser.node()? else {
                        return fail(line, "a float holds one `tabs` group");
                    };
                    parser.close()?;
                    layout.floating.push(DockFloat {
                        x,
                        y,
                        width,
                        height,
                        tabs,
                    });
                }
                Token::Word(word) if word == "window" => {
                    let id = parser.integer()?;
                    let (width, height) = (parser.number()?, parser.number()?);
                    parser.open()?;
                    let root = parser.node()?;
                    parser.close()?;
                    layout.windows.push(DockWindow {
                        id: DockWindowId(id),
                        width,
                        height,
                        root,
                    });
                }
                other => return fail(line, format!("unexpected {other}")),
            }
        }
        layout.normalize();
        Ok(layout)
    }
}

/// The range [`DockLayout::normalize`] keeps the share of a split in.
const SHARE_MIN: f32 = 0.05;
const SHARE_MAX: f32 = 0.95;

fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

fn fail<T>(line: usize, message: impl Into<String>) -> Result<T, DockLayoutError> {
    Err(DockLayoutError {
        line,
        message: message.into(),
    })
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Open,
    Close,
    Word(String),
    Text(String),
}

impl core::fmt::Display for Token {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Open => f.write_str("`{`"),
            Self::Close => f.write_str("`}`"),
            Self::Word(word) => write!(f, "`{word}`"),
            Self::Text(text) => write!(f, "{}", quote(text)),
        }
    }
}

fn tokenize(text: &str) -> Result<Vec<(usize, Token)>, DockLayoutError> {
    let mut tokens = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        let mut chars = line.chars().peekable();
        while let Some(&next) = chars.peek() {
            match next {
                _ if next.is_whitespace() => {
                    chars.next();
                }
                '/' => {
                    // `//` starts a comment that runs to the end of the line.
                    // A lone `/` is a mistake, not a comment: say so, rather
                    // than dropping the rest of the line without a word.
                    chars.next();
                    if chars.peek() == Some(&'/') {
                        break;
                    }
                    return fail(number, "a comment starts with `//`");
                }
                '{' | '}' => {
                    chars.next();
                    tokens.push((
                        number,
                        if next == '{' {
                            Token::Open
                        } else {
                            Token::Close
                        },
                    ));
                }
                '"' => {
                    chars.next();
                    let mut value = String::new();
                    loop {
                        match chars.next() {
                            Some('"') => break,
                            Some('\\') => match chars.next() {
                                Some(escaped @ ('"' | '\\')) => value.push(escaped),
                                _ => return fail(number, "only \\\" and \\\\ can be escaped"),
                            },
                            Some(other) => value.push(other),
                            None => return fail(number, "unclosed string"),
                        }
                    }
                    tokens.push((number, Token::Text(value)));
                }
                _ => {
                    let mut word = String::new();
                    while let Some(&c) = chars.peek() {
                        let comment = c == '/' && {
                            let mut ahead = chars.clone();
                            ahead.next();
                            ahead.peek() == Some(&'/')
                        };
                        if comment || c.is_whitespace() || matches!(c, '{' | '}' | '"') {
                            break;
                        }
                        word.push(c);
                        chars.next();
                    }
                    tokens.push((number, Token::Word(word)));
                }
            }
        }
    }
    Ok(tokens)
}

/// How many splits the text form may nest. Each level is a recursive call
/// here and in everything that walks the tree afterwards.
const MAX_DEPTH: usize = 64;

struct Parser {
    tokens: Vec<(usize, Token)>,
    position: usize,
    last_line: usize,
    /// The splits being read, outermost first.
    depth: usize,
}

impl Parser {
    fn next(&mut self) -> Option<(usize, Token)> {
        let token = self.tokens.get(self.position).cloned();
        self.position += 1;
        token
    }
    fn expect(&mut self, what: &str) -> Result<(usize, Token), DockLayoutError> {
        match self.next() {
            Some(token) => Ok(token),
            None => fail(self.last_line, format!("expected {what}, found the end")),
        }
    }
    fn word(&mut self, word: &str) -> Result<(), DockLayoutError> {
        match self.expect(&format!("`{word}`"))? {
            (_, Token::Word(found)) if found == word => Ok(()),
            (line, other) => fail(line, format!("expected `{word}`, found {other}")),
        }
    }
    fn open(&mut self) -> Result<(), DockLayoutError> {
        match self.expect("`{`")? {
            (_, Token::Open) => Ok(()),
            (line, other) => fail(line, format!("expected `{{`, found {other}")),
        }
    }
    fn close(&mut self) -> Result<(), DockLayoutError> {
        match self.expect("`}`")? {
            (_, Token::Close) => Ok(()),
            (line, other) => fail(line, format!("expected `}}`, found {other}")),
        }
    }
    fn closes(&self) -> bool {
        matches!(self.tokens.get(self.position), Some((_, Token::Close)))
    }
    fn number(&mut self) -> Result<f32, DockLayoutError> {
        match self.expect("a number")? {
            (line, Token::Word(word)) => match word.parse::<f32>() {
                Ok(value) if value.is_finite() => Ok(value),
                _ => fail(line, format!("invalid number `{word}`")),
            },
            (line, other) => fail(line, format!("expected a number, found {other}")),
        }
    }
    fn integer<T: core::str::FromStr>(&mut self) -> Result<T, DockLayoutError> {
        match self.expect("an integer")? {
            (line, Token::Word(word)) => word
                .parse::<T>()
                .or_else(|_| fail(line, format!("invalid integer `{word}`"))),
            (line, other) => fail(line, format!("expected an integer, found {other}")),
        }
    }
    fn node(&mut self) -> Result<DockNode, DockLayoutError> {
        match self.expect("`tabs` or `split`")? {
            (_, Token::Word(word)) if word == "tabs" => {
                let active = self.integer()?;
                let mut panels = Vec::new();
                while let Some((_, Token::Text(panel))) = self.tokens.get(self.position) {
                    panels.push(panel.clone());
                    self.position += 1;
                }
                Ok(DockNode::Tabs(DockTabs { panels, active }))
            }
            (line, Token::Word(word)) if word == "split" => {
                let axis = match self.expect("an axis")? {
                    (_, Token::Word(axis)) if axis == "horizontal" => Axis::Horizontal,
                    (_, Token::Word(axis)) if axis == "vertical" => Axis::Vertical,
                    (line, other) => {
                        return fail(
                            line,
                            format!("expected `horizontal` or `vertical`, found {other}"),
                        );
                    }
                };
                let fraction = self.number()?;
                if self.depth >= MAX_DEPTH {
                    return fail(
                        line,
                        format!("splits are nested more than {MAX_DEPTH} levels deep"),
                    );
                }
                self.open()?;
                if self.closes() {
                    return fail(line, "a split needs two children");
                }
                self.depth += 1;
                let first = self.node()?;
                if self.closes() {
                    return fail(line, "a split needs two children");
                }
                let second = self.node()?;
                self.depth -= 1;
                self.close()?;
                Ok(DockNode::Split {
                    axis,
                    fraction,
                    first: Box::new(first),
                    second: Box::new(second),
                })
            }
            (line, other) => fail(line, format!("expected `tabs` or `split`, found {other}")),
        }
    }
}
