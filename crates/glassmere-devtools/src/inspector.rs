//! The inspector itself: its retained state, the messages its window sends,
//! the frame around the tabs, and the overlay drawn on the inspected window.
//! What each tab shows is in the child modules.

use crate::model::{InspectorModel, Tab};
use glassmere_core::Label;
use glassmere_core::kernel::lerp_color;
use glassmere_core::{
    FontFamily, GridMsg, ItemId, Length, ListState, NodeId, Style, TextWrap, Theme, Ui,
};
use glassmere_scene::{Color, Primitive, Rect};
use glassmere_widgets::UiWidgets;
use std::collections::HashSet;
use tabs::{counted, diagnostics_tab, gpu_tab, scene_tab, state_tab};

/// Requests the inspector makes of the inspected window.
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct InspectorResponse {
    /// Write [`Recorder::csv`](crate::Recorder::csv) to a file and report the result in
    /// [`InspectorModel::export`].
    pub export_csv: bool,
    /// A node of the inspected window to give keyboard focus.
    pub focus: Option<NodeId>,
}

/// What the inspector's own window sends. A host runs it as an application
/// whose message this is: `update` calls [`Inspector::update`], `view` calls
/// [`Inspector::view`], and the host calls [`Inspector::sync`] after it
/// replaces the model.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum InspectorMsg {
    /// Show another tab.
    Tab(Tab),
    /// Turn on or off the overlay that marks the damage regions of the last
    /// declaration.
    Damage(bool),
    /// Turn on or off the overlay that outlines the nodes repainted by the last
    /// declaration.
    Repaints(bool),
    /// A message from the node list of the Tree and Accessibility tabs. Opening
    /// or closing a node that has children, selecting a node and deselecting are
    /// applied; any other message is ignored.
    Tree(GridMsg),
    /// A message from the Events list. Selecting a row and deselecting are
    /// applied; any other message is ignored.
    Events(GridMsg),
    /// A message from the Frames list. Selecting a row and deselecting are
    /// applied; any other message is ignored.
    Frames(GridMsg),
    /// The Export CSV button was pressed; see [`InspectorResponse::export_csv`].
    ExportCsv,
    /// Ask for a node of the inspected window to be given keyboard focus, through
    /// [`InspectorResponse::focus`].
    Focus(NodeId),
    /// A diagnostic's node: select it in the tree, opening the nodes above it,
    /// and show the tree.
    ShowNode(NodeId),
}

/// Retained inspector UI state: what the inspector's view shows, changed by
/// [`Inspector::update`] and [`Inspector::sync`].
pub struct Inspector {
    /// The tab being shown.
    pub tab: Tab,
    /// Whether [`Inspector::overlay`] marks the damage regions of the last
    /// declaration.
    pub show_damage: bool,
    /// Whether [`Inspector::overlay`] outlines the nodes repainted by the last
    /// declaration.
    pub show_repaints: bool,
    collapsed: HashSet<NodeId>,
    tree: ListState,
    events: ListState,
    frames: ListState,
    /// The sequence number of the newest event at the last `sync`.
    seen_events: Option<u64>,
    seen_frames: u64,
}

impl Default for Inspector {
    fn default() -> Self {
        Self {
            tab: Tab::Tree,
            show_damage: false,
            show_repaints: false,
            collapsed: HashSet::new(),
            tree: ListState::default(),
            events: ListState::default(),
            frames: ListState::default(),
            seen_events: None,
            seen_frames: 0,
        }
    }
}

mod details;
mod rows;
mod tabs;

/// The tabs in the order of the strip.
const TABS: [Tab; 8] = [
    Tab::Tree,
    Tab::Accessibility,
    Tab::Events,
    Tab::Frames,
    Tab::Gpu,
    Tab::Scene,
    Tab::State,
    Tab::Diagnostics,
];

/// What the tab panel takes from the width of its content: its padding.
const PANEL_WIDTH_INSET: f32 = 32.0;

/// What it takes from the height of a list: its padding, and 18 px that the
/// lists' own 132 px of chrome fell short by.
const PANEL_HEIGHT_INSET: f32 = 50.0;

/// The most the style warnings take from it: two lines. More of them scroll.
const WARNINGS_HEIGHT: f32 = 37.0;

/// The text of the strip's tab for `tab`.
fn tab_label(tab: Tab, model: &InspectorModel) -> String {
    match tab {
        Tab::Tree => "Tree".to_owned(),
        Tab::Accessibility => "Accessibility".to_owned(),
        Tab::Events => "Events".to_owned(),
        Tab::Frames => "Frames".to_owned(),
        Tab::Gpu => "GPU".to_owned(),
        Tab::Scene => format!("Scene ({})", model.layers.len()),
        Tab::State => format!("State ({})", model.state.len()),
        Tab::Diagnostics => format!("Diagnostics ({})", model.diagnostics.len()),
    }
}

/// The outline of the selected node on the inspected window.
const ACCENT: Color = Color::rgb(103, 232, 206);

/// The theme's warning colour, as far toward its text colour as it takes to be
/// read as text: on the light theme the colour itself is 3:1.
fn orange(theme: &Theme) -> Color {
    lerp_color(theme.warning, theme.text, 1.0 / 3.0)
}

impl Inspector {
    /// An inspector that opens on `tab`.
    #[must_use]
    pub fn showing(tab: Tab) -> Self {
        Self {
            tab,
            ..Self::default()
        }
    }

    /// The node selected in the Tree and Accessibility tabs, if any.
    #[must_use]
    pub fn selected(&self) -> Option<NodeId> {
        self.tree.selected().map(|id| NodeId(id.0))
    }

    /// Applies what the inspector's window sent. The returned requests are
    /// for the inspected window.
    pub fn update(&mut self, message: InspectorMsg, model: &InspectorModel) -> InspectorResponse {
        let mut response = InspectorResponse::default();
        let select = |list: &mut ListState, message: GridMsg| match message {
            GridMsg::Select(id) => list.select(Some(id)),
            GridMsg::Deselect => list.select(None),
            _ => {}
        };
        match message {
            InspectorMsg::Tab(tab) => self.tab = tab,
            InspectorMsg::Damage(on) => self.show_damage = on,
            InspectorMsg::Repaints(on) => self.show_repaints = on,
            InspectorMsg::Tree(GridMsg::Expand { row, open }) => {
                let id = NodeId(row.0);
                if model
                    .node(id)
                    .is_some_and(|node| !node.snapshot.children.is_empty())
                {
                    if open {
                        self.collapsed.remove(&id);
                    } else {
                        self.collapsed.insert(id);
                    }
                }
            }
            InspectorMsg::Tree(message) => select(&mut self.tree, message),
            InspectorMsg::Events(message) => select(&mut self.events, message),
            InspectorMsg::Frames(message) => select(&mut self.frames, message),
            InspectorMsg::ExportCsv => response.export_csv = true,
            InspectorMsg::Focus(id) => response.focus = Some(id),
            InspectorMsg::ShowNode(id) => {
                // A collapsed ancestor hides the row, so each is opened.
                let mut above = model.node(id).and_then(|node| node.snapshot.parent);
                while let Some(parent) = above {
                    self.collapsed.remove(&parent);
                    above = model.node(parent).and_then(|node| node.snapshot.parent);
                }
                self.tree.select(Some(ItemId(id.0)));
                self.tab = Tab::Tree;
            }
        }
        response
    }

    /// Notes that the host has replaced the model. The Events list scrolls to the
    /// newest event when that event's [`EventRecord::sequence`](crate::EventRecord::sequence) differs from the
    /// last call's, which it does with every event the recorder is given, a full
    /// recorder included; the Frames list scrolls to the newest frame when that
    /// frame's number differs from the last call's.
    pub fn sync(&mut self, model: &InspectorModel) {
        let newest = model.events.last().map(|event| event.sequence);
        if newest != self.seen_events {
            self.seen_events = newest;
            if let Some(sequence) = newest {
                self.events.reveal(ItemId(sequence));
            }
        }
        if let Some(last) = model.frames.last()
            && last.stats.frame != self.seen_frames
        {
            self.seen_frames = last.stats.frame;
            self.frames.reveal(ItemId(last.stats.frame));
        }
    }

    /// Declares the inspector in a window whose message is [`InspectorMsg`].
    #[track_caller]
    pub fn view(&self, ui: &mut Ui<'_, InspectorMsg>, model: &InspectorModel) {
        let warnings = if model.warnings.is_empty() {
            0.0
        } else {
            WARNINGS_HEIGHT + 8.0
        };
        let list_height =
            (model.viewport.height - 132.0 - PANEL_HEIGHT_INSET - warnings).max(120.0);
        let width = (model.viewport.width - 36.0 - PANEL_WIDTH_INSET).max(300.0);
        let mono = Style {
            font_size: Some(12.0),
            font_family: Some(FontFamily::Monospace),
            padding: 3.0,
            width: Length::Percent(1.0),
            ..Style::default()
        };
        let page = Style {
            width: Length::Percent(1.0),
            height: Length::Percent(1.0),
            padding: 12.0,
            gap: 8.0,
            ..Style::default()
        };
        ui.keyed("inspector", |ui| {
            ui.column(page, |ui| {
                let title = format!(
                    "{}  ·  {:.0} × {:.0}  ·  {}  ·  frame {}",
                    model.title,
                    model.size.width,
                    model.size.height,
                    counted(model.nodes().len(), "node"),
                    model.frames.last().map_or(0, |frame| frame.stats.frame)
                );
                ui.keyed("title", |ui| {
                    ui.label(Label::new(title).style(Style {
                        font_size: Some(14.0),
                        font_weight: Some(700),
                        ..Style::default()
                    }));
                });
                if !model.warnings.is_empty() {
                    let warnings = format!("Style warnings: {}", model.warnings.join("; "));
                    let lines = Style::default()
                        .width(Length::Percent(1.0))
                        .max_height(Length::Px(WARNINGS_HEIGHT));
                    ui.keyed("warnings", |ui| {
                        ui.scroll(lines, |ui| {
                            ui.label(Label::new(warnings).style(Style {
                                font_size: Some(13.0),
                                foreground: Some(orange(ui.theme())),
                                width: Length::Percent(1.0),
                                wrap: TextWrap::Word,
                                ..Style::default()
                            }));
                        });
                    });
                }
                // The strip scrolls when the tabs do not fit the window.
                let tabs = TABS.map(|tab| glassmere_core::Tab::new(tab_label(tab, model)));
                let selected = TABS.iter().position(|tab| *tab == self.tab).unwrap_or(0);
                ui.keyed("tabs", |ui| {
                    ui.tabs(
                        selected,
                        &tabs,
                        |index| InspectorMsg::Tab(TABS[index]),
                        |ui, _| {
                            ui.keyed("overlays", |ui| {
                                ui.row(Style::default().gap(12.0), |ui| {
                                    ui.keyed("damage", |ui| {
                                        ui.checkbox(
                                            "Damage",
                                            self.show_damage,
                                            InspectorMsg::Damage,
                                        )
                                    });
                                    ui.keyed("repaints", |ui| {
                                        ui.checkbox(
                                            "Repaints",
                                            self.show_repaints,
                                            InspectorMsg::Repaints,
                                        )
                                    });
                                });
                            });
                            match self.tab {
                                Tab::Tree | Tab::Accessibility => {
                                    self.nodes_tab(ui, model, width, list_height);
                                }
                                Tab::Events => self.events_tab(ui, model, &mono, list_height),
                                Tab::Diagnostics => diagnostics_tab(ui, model, &mono, list_height),
                                Tab::Gpu => gpu_tab(ui, model, &mono, list_height),
                                Tab::Scene => scene_tab(ui, model, &mono, list_height),
                                Tab::State => state_tab(ui, model, &mono, list_height),
                                Tab::Frames => self.frames_tab(ui, model, &mono, list_height),
                            }
                        },
                    );
                });
            });
        });
    }

    /// Logical-coordinate primitives for the inspected window to paint after its
    /// scene: the damage regions and repainted nodes the toggles ask for, and an
    /// outline 2 logical pixels thick around the selected node whether or not
    /// they are on.
    #[must_use]
    pub fn overlay(&self, model: &InspectorModel) -> Vec<Primitive> {
        let mut out = Vec::new();
        if self.show_damage {
            for rect in &model.damage {
                out.push(Primitive::Quad {
                    rect: *rect,
                    color: Color(255, 80, 80, 60),
                    radius: 0.0,
                });
                outline(&mut out, *rect, 1.0, Color(255, 80, 80, 220));
            }
        }
        if self.show_repaints {
            for node in model.nodes() {
                if node.details.painted && node.snapshot.id != model.root {
                    outline(
                        &mut out,
                        node.snapshot.bounds,
                        1.0,
                        Color(90, 220, 130, 200),
                    );
                }
            }
        }
        if let Some(node) = self.selected().and_then(|id| model.node(id)) {
            outline(&mut out, node.snapshot.bounds, 2.0, ACCENT);
        }
        out
    }
}

fn outline(out: &mut Vec<Primitive>, rect: Rect, thickness: f32, color: Color) {
    let quad = |x, y, width, height| Primitive::Quad {
        rect: Rect {
            x,
            y,
            width,
            height,
        },
        color,
        radius: 0.0,
    };
    out.push(quad(rect.x, rect.y, rect.width, thickness));
    out.push(quad(
        rect.x,
        rect.y + rect.height - thickness,
        rect.width,
        thickness,
    ));
    out.push(quad(rect.x, rect.y, thickness, rect.height));
    out.push(quad(
        rect.x + rect.width - thickness,
        rect.y,
        thickness,
        rect.height,
    ));
}
