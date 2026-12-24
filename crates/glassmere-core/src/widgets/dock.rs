//! The dock: declares a `DockLayout` as splits, tab groups and floating
//! groups, with a panel menu on every group. The view only reads the
//! layout; drags, tab picks, closes and menu picks are sent to the
//! application as `DockAction`s for it to apply.

use crate::app::Handler;
use crate::controls::DockAction;
use crate::controls::{Control, ControlUpdate};
use crate::ui::*;
use crate::widget_kind::{InputCx, WidgetFlags, WidgetKind};
use crate::{
    DockArea, DockFloat, DockLayout, DockNode, DockTabs, DockTarget, DockWindowId, DockZone,
    Length, MenuItem, SplitOptions, Tab,
};
use crate::{Key, Style, Theme};
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;
use glassmere_scene::Color;
use glassmere_scene::{Point, Rect};

/// A panel the app can show in a dock. Layout ids without a declared panel are
/// skipped, and declared panels missing from the layout stay hidden until
/// `DockLayout::show`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DockPanel {
    /// The id that layouts refer to the panel by, and that `Ui::dock` passes
    /// back to the content callback.
    pub id: String,
    /// The text on the panel's tab.
    pub title: String,
    /// Whether the tab has a close button and the group's panel menu can
    /// "Close" it. Closing sends a close action; the panel is only removed when
    /// the application applies it to its layout.
    pub closable: bool,
}

impl DockPanel {
    /// A panel with a close button, identified by `id` and labelled `title` on
    /// its tab.
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            closable: true,
        }
    }

    /// A panel without a close button.
    pub fn pinned(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            closable: false,
            ..Self::new(id, title)
        }
    }
}

/// How a dock looks and behaves, as given to `Ui::dock`.
#[derive(Clone, Debug)]
pub struct DockOptions {
    /// Style of the dock's outer container. The default fills its parent in
    /// both directions.
    pub style: Style,
    /// Enables "Move to new window" in the panel menu and detaches panels
    /// dropped outside the window. The layout only records the new window: the
    /// app opens an OS window for each `DockLayout::windows` entry.
    pub native_windows: bool,
    /// Smallest pane extent in logical pixels when dragging dividers.
    pub min_pane: f32,
}

impl Default for DockOptions {
    fn default() -> Self {
        Self {
            style: Style::default()
                .width(Length::Percent(1.0))
                .height(Length::Percent(1.0)),
            native_windows: false,
            min_pane: 80.0,
        }
    }
}

const FLOAT_SIZE: (f32, f32) = (360.0, 260.0);
const WINDOW_SIZE: (f32, f32) = (640.0, 480.0);

/// Where a dock's changes go.
type Sink<M> = Rc<dyn Fn(DockAction) -> M>;

/// What one declaration of a dock carries down its tree of splits and
/// groups.
struct Pass<'a, M: 'static> {
    panels: &'a [DockPanel],
    /// The layout as it is declared; changes are never made here.
    layout: &'a DockLayout,
    content: &'a mut dyn FnMut(&mut Ui<'_, M>, &str),
    sink: Sink<M>,
    native: bool,
    area: DockArea,
    tree_groups: usize,
    groups: usize,
}

fn fill() -> Style {
    Style::default()
        .width(Length::Percent(1.0))
        .grow(1.0)
        .shrink(1.0)
        .gap(0.0)
}

/// Where a float is drawn: its declared origin, kept reachable after the
/// window shrinks.
fn float_origin(float: &DockFloat, bounds: Option<(f32, f32)>) -> (f32, f32) {
    match bounds {
        Some((width, height)) => (
            float.x.clamp(0.0, (width - 60.0).max(0.0)),
            float.y.clamp(0.0, (height - 24.0).max(0.0)),
        ),
        None => (float.x, float.y),
    }
}

fn set_handler_on<M>(
    element: &mut Element,
    base: u32,
    handlers: &mut Vec<Handler<M>>,
    handler: Handler<M>,
) {
    element.handler = Some(base + handlers.len() as u32);
    handlers.push(handler);
}

fn find_by_key<'e>(element: &'e mut Element, key: &WidgetKey) -> Option<&'e mut Element> {
    if element.key == *key {
        return Some(element);
    }
    element
        .children
        .iter_mut()
        .find_map(|child| find_by_key(child, key))
}

impl<M: 'static> Ui<'_, M> {
    /// The main dock: the layout's split tree with tab groups, plus its
    /// floating groups. Tabs drag onto drop indicators, other tab strips or
    /// empty space (floating), and every group has a panel menu that offers
    /// the same moves from the keyboard. The drop indicators and their previews
    /// are on the sides of the screen they show, and the menu's "Dock left" and
    /// "Dock right" dock on the sides they name, in either direction of
    /// writing; the actions they send carry [`DockZone`]s, which are sides of
    /// the layout. A drag follows the direction of the dock (`Style::direction`
    /// included), the menu the direction of the window. `content` declares one
    /// visible panel.
    /// A panel whose tab is not selected is not declared, and keeps its
    /// retained state, such as scroll offsets and editing history, until its
    /// tab is selected again or the layout drops it.
    ///
    /// The view only reads the layout. A drag, tab pick, close, divider move
    /// or panel-menu pick sends `on(action)`; `update` gives the action to
    /// [`DockLayout::apply`].
    #[track_caller]
    pub fn dock(
        &mut self,
        layout: &DockLayout,
        panels: &[DockPanel],
        options: DockOptions,
        on: impl Fn(DockAction) -> M + 'static,
        content: impl FnMut(&mut Ui<'_, M>, &str),
    ) {
        self.dock_message_area(layout, DockArea::Main, panels, options, on, content);
    }

    /// The dock of one detached window, sending what [`Ui::dock`] sends.
    /// Declares nothing once the window has left the layout, which is the
    /// app's cue to close the OS window.
    #[track_caller]
    pub fn dock_window(
        &mut self,
        layout: &DockLayout,
        window: DockWindowId,
        panels: &[DockPanel],
        options: DockOptions,
        on: impl Fn(DockAction) -> M + 'static,
        content: impl FnMut(&mut Ui<'_, M>, &str),
    ) {
        self.dock_message_area(
            layout,
            DockArea::Window(window),
            panels,
            options,
            on,
            content,
        );
    }

    #[track_caller]
    fn dock_message_area(
        &mut self,
        layout: &DockLayout,
        area: DockArea,
        panels: &[DockPanel],
        options: DockOptions,
        on: impl Fn(DockAction) -> M + 'static,
        mut content: impl FnMut(&mut Ui<'_, M>, &str),
    ) {
        let key = self.next_key();
        let floats = area == DockArea::Main && !layout.floating.is_empty();
        let bounds = floats.then(|| self.dock_size(&key)).flatten();
        let sink: Sink<M> = Rc::new(on);
        self.declare_dock(
            key,
            layout,
            area,
            panels,
            options,
            bounds,
            sink,
            &mut content,
        );
    }

    /// The size of the dock declared last time, when it has one, which its
    /// floating groups are kept inside of. Another declaration follows once
    /// layout gives it another size.
    fn dock_size(&mut self, key: &WidgetKey) -> Option<(f32, f32)> {
        let Some(id) = self.context.child(self.parent, key, Kind::Dock) else {
            self.await_layout();
            return None;
        };
        let size = self.context.read_size(id)?;
        (size.width > 0.0).then_some((size.width, size.height))
    }

    /// Declares the dock of `area` as `layout` shows it.
    #[expect(
        clippy::too_many_arguments,
        reason = "every dock area is declared through this one function, with its own part of the layout"
    )]
    fn declare_dock(
        &mut self,
        key: WidgetKey,
        layout: &DockLayout,
        area: DockArea,
        panels: &[DockPanel],
        options: DockOptions,
        bounds: Option<(f32, f32)>,
        sink: Sink<M>,
        content: &mut dyn FnMut(&mut Ui<'_, M>, &str),
    ) {
        let tree_groups = layout.groups_in(area).len()
            - if area == DockArea::Main {
                layout.floating.len()
            } else {
                0
            };
        let pass = RefCell::new(Pass {
            panels,
            layout,
            content,
            sink: sink.clone(),
            native: options.native_windows,
            area,
            tree_groups,
            groups: layout.groups_in(area).len(),
        });
        let popup = self.context.theme().popup;
        let mut style = options.style.clone();
        style.gap = 0.0;
        let min_pane = options.min_pane;
        // The panels the dock had last time are found by id, wherever they sat.
        let dock = self.context.child(self.parent, &key, Kind::Dock);
        let outer = self.context.enter_dock(dock);
        self.group(key, Kind::Dock, style, |ui| {
            let root = match area {
                DockArea::Main => layout.root.as_ref(),
                DockArea::Window(id) => layout
                    .windows
                    .iter()
                    .find(|window| window.id == id)
                    .map(|window| &window.root),
            };
            if let Some(root) = root {
                node(ui, root, &[], &pass, min_pane);
            }
            if area != DockArea::Main {
                return;
            }
            for float in &layout.floating {
                declare_float(ui, float, bounds, popup, &pass);
            }
        });
        self.context.leave_dock(outer);
        self.set_control(Control::Dock {
            area,
            native: options.native_windows,
        });
        self.set_handler(Handler::Map(Box::new(move |update| match update {
            ControlUpdate::Dock(action) => Some(sink(action)),
            _ => None,
        })));
    }
}

/// One floating group: its grip, its tabs and its resize corner.
fn declare_float<M: 'static>(
    ui: &mut Ui<'_, M>,
    float: &DockFloat,
    bounds: Option<(f32, f32)>,
    popup: Color,
    pass: &RefCell<Pass<'_, M>>,
) {
    // A group of panels the app does not declare has nothing to show.
    let declared = |id: &String| pass.borrow().panels.iter().any(|panel| panel.id == *id);
    if !float.tabs.panels.iter().any(declared) {
        return;
    }
    let first = float.tabs.panels[0].clone();
    let (x, y) = float_origin(float, bounds);
    let (width, height) = (float.width, float.height);
    let handle = |resize| {
        Control::Widget(Box::new(Handle {
            float: first.clone(),
            resize,
            rect: Rect {
                x,
                y,
                width,
                height,
            },
        }))
    };
    ui.group(
        WidgetKey::named(format!("$float:{first}")),
        Kind::DockFloat,
        Style::default()
            .offset(x, y)
            .width(Length::Px(width))
            .height(Length::Px(height))
            .padding(4.0)
            .gap(0.0)
            .radius(8.0)
            .background(popup),
        |ui| {
            ui.push(Element {
                style: Style::default()
                    .width(Length::Percent(1.0))
                    .height(Length::Px(12.0))
                    .radius(4.0),
                enabled: ui.enabled,
                control: handle(false),
                ..Element::new(WidgetKey::Named("$grip".into()), Kind::Widget)
            });
            group(ui, &float.tabs, pass, true);
            ui.push(Element {
                style: Style::default()
                    .offset(width - 16.0, height - 16.0)
                    .width(Length::Px(14.0))
                    .height(Length::Px(14.0))
                    .radius(4.0),
                enabled: ui.enabled,
                control: handle(true),
                ..Element::new(WidgetKey::Named("$resize".into()), Kind::Widget)
            });
        },
    );
    ui.set_control(Control::Widget(Box::new(FloatFrame)));
}

/// A split at `path` from the root of its tree (0 is the first side).
fn node<M: 'static>(
    ui: &mut Ui<'_, M>,
    target: &DockNode,
    path: &[usize],
    pass: &RefCell<Pass<'_, M>>,
    min_pane: f32,
) {
    match target {
        DockNode::Tabs(tabs) => group(ui, tabs, pass, false),
        DockNode::Split {
            axis,
            fraction,
            first,
            second,
        } => {
            let (area, on) = {
                let pass = pass.borrow();
                (pass.area, pass.sink.clone())
            };
            let options = SplitOptions {
                min_first: min_pane,
                min_second: min_pane,
                style: fill(),
                ..SplitOptions::default()
            };
            let mut first_path = path.to_vec();
            first_path.push(0);
            let mut second_path = path.to_vec();
            second_path.push(1);
            let path = path.to_vec();
            ui.at("$split").split(
                *fraction,
                *axis,
                options,
                move |share| {
                    on(DockAction::Ratio {
                        area,
                        path: path.clone(),
                        fraction: share,
                    })
                },
                |ui| node(ui, first, &first_path, pass, min_pane),
                |ui| node(ui, second, &second_path, pass, min_pane),
            );
        }
    }
}

/// One tab group: its tab strip with the panel menu, and the content of
/// the selected panel.
fn group<M: 'static>(
    ui: &mut Ui<'_, M>,
    tabs: &DockTabs,
    pass: &RefCell<Pass<'_, M>>,
    float: bool,
) {
    // Ids the app does not declare are skipped; `slots` keeps where each shown
    // panel sits in the full list, which the positions a drag reports count.
    let visible: Vec<(usize, Tab, String)> = {
        let pass = pass.borrow();
        tabs.panels
            .iter()
            .enumerate()
            .filter_map(|(index, id)| {
                let panel = pass.panels.iter().find(|panel| panel.id == *id)?;
                let tab = if panel.closable {
                    Tab::closable(panel.title.clone())
                } else {
                    Tab::new(panel.title.clone())
                };
                Some((index, tab, id.clone()))
            })
            .collect()
    };
    if visible.is_empty() {
        ui.group(WidgetKey::named("$group"), Kind::Container, fill(), |_| {});
        return;
    }
    let labels: Vec<Tab> = visible.iter().map(|(_, tab, _)| tab.clone()).collect();
    let ids: Vec<String> = visible.iter().map(|(_, _, id)| id.clone()).collect();
    let slots: Vec<usize> = visible.iter().map(|(index, ..)| *index).collect();
    let closable: Vec<bool> = labels.iter().map(|tab| tab.closable).collect();
    let selected = visible
        .iter()
        .position(|(index, ..)| *index == tabs.active)
        .unwrap_or(0);
    let count = tabs.panels.len();
    let sink = pass.borrow().sink.clone();
    ui.group(WidgetKey::named("$group"), Kind::DockGroup, fill(), |ui| {
        let strip = ui.at("$tabs");
        strip.tabs_with(
            selected,
            &labels,
            crate::widgets::tabs::TabsExtra {
                dock_panel: Some(&ids[selected]),
                on_close: None,
                style: None,
            },
            |ui, current| {
                menu(
                    ui,
                    &ids[current],
                    labels[current].closable,
                    pass,
                    float,
                    count,
                );
            },
            |ui, current| {
                let mut pass = pass.borrow_mut();
                (pass.content)(ui, &ids[current]);
            },
        );
        route_tabs(strip, &ids, &closable, &sink);
    });
    ui.set_control(Control::DockGroup {
        panels: ids,
        slots,
        float,
    });
}

/// Sends a tab strip's selection and its close buttons as messages. Delete on
/// a tab clicks its close button, so it reaches the same handler.
fn route_tabs<M: 'static>(
    ui: &mut Ui<'_, M>,
    ids: &[String],
    closable: &[bool],
    on: &Rc<dyn Fn(DockAction) -> M>,
) {
    let Some(index) = ui.declared else {
        return;
    };
    let base = ui.handler_base;
    let handlers = &mut *ui.handlers;
    let element = &mut ui.elements[index];
    let (order, select) = (ids.to_vec(), on.clone());
    set_handler_on(
        element,
        base,
        handlers,
        Handler::Map(Box::new(move |update| match update {
            ControlUpdate::Choice(choice) => order
                .get(choice)
                .map(|id| select(DockAction::Select(id.clone()))),
            _ => None,
        })),
    );
    for (index, _) in closable
        .iter()
        .enumerate()
        .filter(|(_, closable)| **closable)
    {
        let key = WidgetKey::Named(format!("$close-{index}"));
        let Some(button) = find_by_key(element, &key) else {
            continue;
        };
        let close = on.clone();
        let panel = ids[index].clone();
        set_handler_on(
            button,
            base,
            handlers,
            Handler::Message(close(DockAction::Close(panel))),
        );
    }
}

/// Sends the panel menu's pick as the action it names. A disabled item
/// sends nothing, as `Ui::menu` would not return it.
fn route_menu<M: 'static>(
    ui: &mut Ui<'_, M>,
    actions: Vec<Option<DockAction>>,
    on: Rc<dyn Fn(DockAction) -> M>,
) {
    let Some(index) = ui.declared else {
        return;
    };
    let base = ui.handler_base;
    let handlers = &mut *ui.handlers;
    set_handler_on(
        &mut ui.elements[index],
        base,
        handlers,
        Handler::Map(Box::new(move |update| match update {
            ControlUpdate::Choice(choice) => actions
                .get(choice)
                .cloned()
                .flatten()
                .map(|action| on(action)),
            _ => None,
        })),
    );
}

/// What an entry of the panel menu does.
#[derive(Clone, Copy)]
enum PanelAction {
    Float,
    NewWindow,
    MainWindow,
    Dock(DockZone),
    NextGroup,
    Close,
}

/// What an entry of the panel menu asks of the layout, worked out from the
/// layout as declared.
fn panel_action(
    action: PanelAction,
    panel: &str,
    area: DockArea,
    rtl: bool,
    layout: &DockLayout,
) -> Option<DockAction> {
    let target = match action {
        PanelAction::Float => {
            let step = 24.0 * layout.floating.len() as f32;
            DockTarget::Float {
                x: 40.0 + step,
                y: 40.0 + step,
                width: FLOAT_SIZE.0,
                height: FLOAT_SIZE.1,
            }
        }
        PanelAction::NewWindow => DockTarget::Window {
            width: WINDOW_SIZE.0,
            height: WINDOW_SIZE.1,
        },
        PanelAction::MainWindow => DockTarget::Edge {
            area: DockArea::Main,
            zone: DockZone::Center,
        },
        // "Dock left" and "Dock right" name the sides on screen.
        PanelAction::Dock(zone) => DockTarget::Edge {
            area,
            zone: zone.for_layout(rtl),
        },
        PanelAction::NextGroup => {
            let areas = layout.groups_in(area);
            let current = areas
                .iter()
                .position(|group| group.iter().any(|id| id.as_str() == panel))?;
            DockTarget::Group {
                anchor: areas[(current + 1) % areas.len()].first()?.clone(),
                zone: DockZone::Center,
            }
        }
        PanelAction::Close => return Some(DockAction::Close(panel.to_owned())),
    };
    Some(DockAction::Move {
        panel: panel.to_owned(),
        target,
    })
}

/// The group's panel menu, right-aligned in the tab strip. It acts on the
/// active panel and also opens from a right-click or Shift+F10 on the strip.
fn menu<M: 'static>(
    ui: &mut Ui<'_, M>,
    panel: &str,
    closable: bool,
    pass: &RefCell<Pass<'_, M>>,
    float: bool,
    count: usize,
) {
    let (native, area, tree_groups, groups, sink, layout) = {
        let pass = pass.borrow();
        (
            pass.native,
            pass.area,
            pass.tree_groups,
            pass.groups,
            pass.sink.clone(),
            pass.layout,
        )
    };
    let detached = matches!(area, DockArea::Window(_));
    let rtl = ui.context.direction() == crate::Direction::Rtl;
    // The only panel of an area has nowhere to go inside it.
    let alone = !float && tree_groups == 1 && count == 1;
    let item = |key: &str, enabled: bool| {
        let label = ui.context.tr(key, &[]);
        if enabled {
            MenuItem::new(label)
        } else {
            MenuItem::disabled(label)
        }
    };
    // Each entry's label, what it does and whether it can be picked.
    let entries = [
        (
            "glassmere-dock-float",
            PanelAction::Float,
            !detached && !(float && count == 1),
        ),
        (
            "glassmere-dock-new-window",
            PanelAction::NewWindow,
            native && !(detached && alone),
        ),
        (
            "glassmere-dock-main-window",
            PanelAction::MainWindow,
            detached,
        ),
        (
            "glassmere-dock-left",
            PanelAction::Dock(DockZone::Left),
            !alone,
        ),
        (
            "glassmere-dock-right",
            PanelAction::Dock(DockZone::Right),
            !alone,
        ),
        (
            "glassmere-dock-top",
            PanelAction::Dock(DockZone::Top),
            !alone,
        ),
        (
            "glassmere-dock-bottom",
            PanelAction::Dock(DockZone::Bottom),
            !alone,
        ),
        (
            "glassmere-dock-next-group",
            PanelAction::NextGroup,
            groups > 1,
        ),
        ("glassmere-close", PanelAction::Close, closable),
    ];
    let items = entries.map(|(key, _, enabled)| item(key, enabled));
    ui.spacer_at("$gap", Style::default().grow(1.0));
    // The arrow is a small triangle in most fonts: drawn larger, to match the
    // strip's other symbols, on a line no taller than the tabs' text.
    let style = Style {
        padding: 6.0,
        radius: 6.0,
        background: Some(Color::TRANSPARENT),
        font_size: Some(ui.context.theme().font_size * MENU_ARROW_SCALE),
        line_height: Some(1.4 / MENU_ARROW_SCALE),
        ..Style::default()
    };
    ui.menu_shown(WidgetKey::named("$menu"), "▾", &items, style, Length::Auto);
    let actions: Vec<Option<DockAction>> = entries
        .iter()
        .map(|(_, kind, enabled)| {
            enabled
                .then(|| panel_action(*kind, panel, area, rtl, layout))
                .flatten()
        })
        .collect();
    route_menu(ui, actions, sink);
    ui.tooltip(ui.tr("glassmere-dock-options"));
}

/// How much larger than text the panel menu's arrow is drawn.
const MENU_ARROW_SCALE: f32 = 1.5;

/// The smallest a floating group is made by its handles.
const MIN_FLOAT: (f32, f32) = (160.0, 100.0);

/// A floating group's frame.
#[derive(Clone, Debug, PartialEq)]
struct FloatFrame;

impl WidgetKind for FloatFrame {
    fn label(&self) -> Option<&str> {
        Some("Floating panel")
    }

    fn role_description(&self) -> Option<&'static str> {
        Some("glassmere-dock-floating")
    }
}

/// A floating group's grip, which moves it, or its resize corner, with the
/// rectangle the layout gives the group. Floats are named by their first
/// panel.
#[derive(Clone, Debug, PartialEq)]
struct Handle {
    float: String,
    resize: bool,
    rect: Rect,
}

/// Where a drag of a handle started, kept on the handle while it lasts.
struct Grab {
    start: Point,
    origin: Rect,
}

impl Handle {
    /// `rect` moved, or resized from its corner, by `dx` and `dy`.
    fn shifted(&self, mut rect: Rect, dx: f32, dy: f32) -> Rect {
        if self.resize {
            rect.width += dx;
            rect.height += dy;
        } else {
            rect.x += dx;
            rect.y += dy;
        }
        rect
    }

    /// Asks the dock to give the floating group this rectangle, held to a
    /// minimum size and to where it can still be reached.
    fn send(&self, cx: &mut InputCx<'_>, rect: Rect) -> bool {
        let mut dock = cx.this().parent();
        while let Some(node) = dock.filter(|node| node.kind() != Kind::Dock) {
            dock = node.parent();
        }
        let Some(dock) = dock else {
            return false;
        };
        let (id, bounds) = (dock.id(), dock.bounds());
        let own = cx.this().id();
        let width = rect.width.clamp(MIN_FLOAT.0, bounds.width.max(MIN_FLOAT.0));
        let height = rect
            .height
            .clamp(MIN_FLOAT.1, bounds.height.max(MIN_FLOAT.1));
        let rect = Rect {
            x: rect.x.clamp(0.0, (bounds.width - 60.0).max(0.0)),
            y: rect.y.clamp(0.0, (bounds.height - 24.0).max(0.0)),
            width,
            height,
        };
        let float = self.float.clone();
        // Until the next declaration says otherwise, the group is where it was
        // moved, so a key that follows starts from there.
        if let Some(handle) = cx.widget_mut::<Handle>(own) {
            handle.rect = rect;
        }
        cx.update(
            id,
            ControlUpdate::Dock(DockAction::FloatRect {
                float,
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
            }),
        );
        true
    }
}

impl WidgetKind for Handle {
    fn label(&self) -> Option<&str> {
        Some(if self.resize {
            "Resize floating panel"
        } else {
            "Move floating panel"
        })
    }

    fn name(&self) -> &'static str {
        "DockHandle"
    }

    fn role_description(&self) -> Option<&'static str> {
        Some(if self.resize {
            "glassmere-dock-resize"
        } else {
            "glassmere-dock-move"
        })
    }

    fn press(&self, cx: &mut InputCx<'_>, position: Point) -> Option<bool> {
        let id = cx.this().id();
        cx.set_state(
            id,
            Grab {
                start: position,
                origin: self.rect,
            },
        );
        Some(true)
    }

    fn focus_stop(&self) -> bool {
        true
    }

    fn flags(&self) -> WidgetFlags {
        WidgetFlags::HANDLE
    }

    fn background(
        &self,
        theme: &Theme,
        _enabled: bool,
        hovered: bool,
        pressed: bool,
    ) -> Option<Color> {
        Some(crate::widgets::splitter_fill(theme, hovered, pressed))
    }

    fn drag(&self, cx: &mut InputCx<'_>, position: Point) -> Option<bool> {
        let grab = cx.this().state::<Grab>()?;
        let rect = self.shifted(
            grab.origin,
            position.x - grab.start.x,
            position.y - grab.start.y,
        );
        self.send(cx, rect);
        Some(true)
    }

    /// The arrows move the group from its grip, or resize it from its corner.
    fn key(&self, cx: &mut InputCx<'_>, key: Key) -> Option<bool> {
        let (dx, dy) = match key {
            Key::ArrowLeft => (-10.0, 0.0),
            Key::ArrowRight => (10.0, 0.0),
            Key::ArrowUp => (0.0, -10.0),
            Key::ArrowDown => (0.0, 10.0),
            _ => return None,
        };
        Some(self.send(cx, self.shifted(self.rect, dx, dy)))
    }
}
