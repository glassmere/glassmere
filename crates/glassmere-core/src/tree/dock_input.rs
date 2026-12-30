//! Input for a dock: dragging a tab out of a group to another place in the
//! dock, moving and resizing floating groups by their handles, and the
//! panel menu of a tab strip. Also paints the drop indicators and preview
//! while a tab is dragged. The tree only queues `DockAction`s; the layout
//! itself changes when the dock is next declared.

use super::*;
use crate::controls::DockAction;
use crate::{DockArea, DockTarget, DockZone};
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// A tab being dragged out of a dock group.
pub(super) struct DockDrag {
    dock: NodeId,
    panel: String,
    title: String,
    start: Point,
    active: bool,
    /// The group under the pointer, whose compass is shown.
    group: Option<NodeId>,
    /// Where a release would dock, and the preview rectangle.
    target: Option<(DockTarget, Rect)>,
}

const INDICATOR: f32 = 32.0;
const FLOAT_SIZE: (f32, f32) = (360.0, 260.0);
const WINDOW_SIZE: (f32, f32) = (640.0, 480.0);
/// Where in a float the pointer holds it when a tab released over no
/// indicator becomes one: near its top left, on its title.
const FLOAT_GRAB: (f32, f32) = (40.0, 10.0);

fn square(center: Point, side: f32) -> Rect {
    Rect {
        x: center.x - side / 2.0,
        y: center.y - side / 2.0,
        width: side,
        height: side,
    }
}

/// Drop indicators at the middle of a group. Floating groups only take tabs.
fn compass(node: &Node, float: bool) -> Vec<(DockZone, Rect)> {
    let (bounds, indicator) = (node.bounds, node.px(INDICATOR));
    let center = Point {
        x: bounds.x + bounds.width / 2.0,
        y: bounds.y + bounds.height / 2.0,
    };
    let step = indicator + node.px(4.0);
    let mut zones = vec![(DockZone::Center, square(center, indicator))];
    if !float {
        for (zone, dx, dy) in [
            (DockZone::Left, -step, 0.0),
            (DockZone::Right, step, 0.0),
            (DockZone::Top, 0.0, -step),
            (DockZone::Bottom, 0.0, step),
        ] {
            zones.push((
                zone,
                square(
                    Point {
                        x: center.x + dx,
                        y: center.y + dy,
                    },
                    indicator,
                ),
            ));
        }
    }
    zones
}

/// Drop indicators at the middle of each edge of the whole dock.
fn edges(node: &Node) -> [(DockZone, Rect); 4] {
    let (bounds, indicator) = (node.bounds, node.px(INDICATOR));
    let inset = indicator / 2.0 + node.px(8.0);
    let square = |at| square(at, indicator);
    let (cx, cy) = (
        bounds.x + bounds.width / 2.0,
        bounds.y + bounds.height / 2.0,
    );
    [
        (
            DockZone::Left,
            square(Point {
                x: bounds.x + inset,
                y: cy,
            }),
        ),
        (
            DockZone::Right,
            square(Point {
                x: bounds.x + bounds.width - inset,
                y: cy,
            }),
        ),
        (
            DockZone::Top,
            square(Point {
                x: cx,
                y: bounds.y + inset,
            }),
        ),
        (
            DockZone::Bottom,
            square(Point {
                x: cx,
                y: bounds.y + bounds.height - inset,
            }),
        ),
    ]
}

/// The `share` of `bounds` on the zone's side; all of it for `Center`.
fn side(bounds: Rect, zone: DockZone, share: f32) -> Rect {
    let (width, height) = (bounds.width * share, bounds.height * share);
    match zone {
        DockZone::Center => bounds,
        DockZone::Left => Rect { width, ..bounds },
        DockZone::Right => Rect {
            x: bounds.x + bounds.width - width,
            width,
            ..bounds
        },
        DockZone::Top => Rect { height, ..bounds },
        DockZone::Bottom => Rect {
            y: bounds.y + bounds.height - height,
            height,
            ..bounds
        },
    }
}

/// Where a tab released over no indicator lands: floating in the main window,
/// or torn off again from a detached one.
fn drop_loose(
    area: DockArea,
    native: bool,
    window: &DockTarget,
    point: Point,
    bounds: Rect,
) -> Option<(DockTarget, Rect)> {
    if area != DockArea::Main {
        return native.then_some((window.clone(), Rect::default()));
    }
    let x = (point.x - bounds.x - FLOAT_GRAB.0).clamp(0.0, (bounds.width - FLOAT_SIZE.0).max(0.0));
    let y = (point.y - bounds.y - FLOAT_GRAB.1).clamp(0.0, (bounds.height - FLOAT_SIZE.1).max(0.0));
    Some((
        DockTarget::Float {
            x,
            y,
            width: FLOAT_SIZE.0,
            height: FLOAT_SIZE.1,
        },
        Rect {
            x: bounds.x + x,
            y: bounds.y + y,
            width: FLOAT_SIZE.0.min(bounds.width),
            height: FLOAT_SIZE.1.min(bounds.height),
        },
    ))
}

impl Context {
    /// Whether a docking drag is showing its indicators.
    pub fn dock_dragging(&self) -> bool {
        self.pointer
            .dock_drag
            .as_ref()
            .is_some_and(|drag| drag.active)
    }

    fn ancestor(&self, id: NodeId, kind: Kind) -> Option<NodeId> {
        let mut next = self.nodes.get(&id)?.parent;
        while let Some(id) = next {
            let node = self.nodes.get(&id)?;
            if node.kind == kind {
                return Some(id);
            }
            next = node.parent;
        }
        None
    }

    /// The panel menu button of the tab strip that holds `id` (a tab or the strip).
    pub(super) fn strip_menu(&self, id: NodeId) -> Option<NodeId> {
        let node = self.nodes.get(&id)?;
        let strip = match node.kind {
            Kind::Tab => node.parent?,
            Kind::TabList => id,
            _ => return None,
        };
        self.nodes[&strip]
            .child_by_key(&self.nodes, &WidgetKey::named(STRIP_MENU))
            .copied()
            .filter(|menu| self.nodes[menu].enabled)
    }

    /// Opens the panel menu for a right-click on a dock tab strip.
    pub(super) fn open_strip_menu_at(&mut self, point: Point) -> Option<bool> {
        let hit = self.node_at(point, |node| matches!(node.kind, Kind::Tab | Kind::TabList))?;
        let menu = self.strip_menu(hit)?;
        // The menu acts on the active panel, so a right-clicked tab becomes active.
        if self.nodes[&hit]
            .control
            .tab()
            .is_some_and(|(_, selected)| !selected)
        {
            self.widget_activate(hit);
        }
        // The tab is the one that asked: focus goes back to it, not to the button.
        if self.nodes[&hit].focusable() {
            self.focus_in_place(hit);
        }
        Some(self.open_popup_at(menu, Some(point)))
    }

    pub(super) fn dock_event(&mut self, event: &Event) -> Option<bool> {
        match event {
            Event::FocusLost => {
                if self.pointer.dock_drag.take().is_some() {
                    self.pending |= Dirty::PAINT;
                }
                None
            }
            Event::KeyDown {
                key: Key::Escape, ..
            } => {
                // A press that has not become a drag is forgotten, and the key
                // goes on to whatever else takes it.
                let dragging = self.dock_dragging();
                if self.pointer.dock_drag.take().is_some() && dragging {
                    self.pending |= Dirty::PAINT;
                    return Some(true);
                }
                None
            }
            Event::PointerDown { .. } => {
                let point = self.pointer.position?;
                let hit = self.hit_test(point)?;
                self.raise_float(hit);
                let node = &self.nodes[&hit];
                if !node.enabled {
                    return None;
                }
                if let Some((index, _)) = node.control.tab()
                    && let Some(group) = self.ancestor(hit, Kind::DockGroup)
                    && let Some(dock) = self.ancestor(group, Kind::Dock)
                    && let Control::DockGroup { panels, .. } = &self.nodes[&group].control
                    && let Some(panel) = panels.get(index)
                {
                    self.pointer.dock_drag = Some(Box::new(DockDrag {
                        dock,
                        panel: panel.clone(),
                        title: node.text.clone(),
                        start: point,
                        active: false,
                        group: None,
                        target: None,
                    }));
                }
                // The press itself still selects or focuses as usual.
                None
            }
            Event::PointerMoved {
                position: point, ..
            } => {
                let drag = self.pointer.dock_drag.as_ref()?;
                let (dx, dy) = (point.x - drag.start.x, point.y - drag.start.y);
                if !drag.active && dx * dx + dy * dy < DRAG_SLOP * DRAG_SLOP {
                    return None;
                }
                let (group, target) = self.dock_target(drag.dock, drag.group, *point);
                let drag = self.pointer.dock_drag.as_mut().unwrap();
                drag.active = true;
                drag.group = group;
                drag.target = target;
                self.pointer.position = Some(*point);
                self.pointer.captured = None;
                self.input.keyboard_pressed = None;
                self.overlay_damage();
                Some(true)
            }
            Event::PointerUp { .. } => {
                let drag = self.pointer.dock_drag.take()?;
                if !drag.active {
                    return None;
                }
                self.pointer.captured = None;
                self.overlay_damage();
                if let Some((target, _)) = drag.target {
                    self.queue_update(
                        drag.dock,
                        ControlUpdate::Dock(DockAction::Move {
                            panel: drag.panel,
                            target,
                        }),
                    );
                }
                Some(true)
            }
            _ => None,
        }
    }

    /// Ends a tab drag whose dock or tab the view no longer declares, or
    /// whose dock a modal dialog covers.
    pub(super) fn repair_dock_drag(&mut self) {
        let Some(drag) = &self.pointer.dock_drag else {
            return;
        };
        let mut order = Vec::new();
        if self.attached(drag.dock) {
            self.order(drag.dock, &mut order);
        }
        let there = order.iter().any(|id| {
            matches!(&self.nodes[id].control, Control::DockGroup { panels, .. } if panels.contains(&drag.panel))
        });
        if !there || self.under_dialog(drag.dock) {
            self.pointer.dock_drag = None;
            self.overlay_damage();
        }
    }

    fn overlay_damage(&mut self) {
        let viewport = self.nodes[&self.root].bounds;
        self.add_damage(viewport);
        self.pending |= Dirty::PAINT;
    }

    /// A press inside a floating group that is not frontmost raises it.
    fn raise_float(&mut self, hit: NodeId) {
        let float = if self.nodes[&hit].kind == Kind::DockFloat {
            Some(hit)
        } else {
            self.ancestor(hit, Kind::DockFloat)
        };
        let Some(float) = float else {
            return;
        };
        let Some(dock) = self.nodes[&float].parent else {
            return;
        };
        if self.nodes[&dock].children.last() == Some(&float) {
            return;
        }
        if let WidgetKey::Named(key) = &self.nodes[&float].key
            && let Some(first) = key.strip_prefix("$float:")
        {
            self.queue_update(
                dock,
                ControlUpdate::Dock(DockAction::Raise(first.to_owned())),
            );
            self.pending |= Dirty::PAINT;
        }
    }

    /// Where a tab dragged to `point` would land if released there: the
    /// group under the pointer, and the target with the rectangle that
    /// previews it. The indicators of `shown`, the group whose compass is
    /// shown, are drawn above everything, floats included, so the one under
    /// the pointer keeps that group.
    fn dock_target(
        &self,
        dock: NodeId,
        shown: Option<NodeId>,
        point: Point,
    ) -> (Option<NodeId>, Option<(DockTarget, Rect)>) {
        let Some(node) = self.nodes.get(&dock) else {
            return (None, None);
        };
        let Control::Dock { area, native } = node.control else {
            return (None, None);
        };
        let bounds = node.bounds;
        let window = DockTarget::Window {
            width: WINDOW_SIZE.0,
            height: WINDOW_SIZE.1,
        };
        if !self.nodes[&self.root].bounds.contains(point) {
            return (None, native.then_some((window, Rect::default())));
        }
        // Released over no indicator: float in the main window, or tear off again
        // from a detached one.
        let loose = || {
            let at = self.local(dock, point);
            drop_loose(area, native, &window, at, node.local_bounds())
                .map(|(target, preview)| (target, preview.scaled(node.zoom)))
        };
        if !bounds.contains(point) {
            return (None, loose());
        }
        let mut order = Vec::new();
        self.order(dock, &mut order);
        let on_compass = shown.filter(|id| self.compass_zone(*id, point).is_some());
        let group = on_compass.or_else(|| self.group_under(&order, point));
        // A group's indicators are painted over the edge indicators and over
        // its own strip, so they are hit first.
        let indicator = group.and_then(|group| self.compass_zone(group, point));
        if indicator.is_none()
            && let Some((zone, _)) = edges(node)
                .into_iter()
                .find(|(_, rect)| rect.contains(point))
        {
            let zone_on_screen = zone;
            let zone = zone.for_layout(node.resolved.rtl());
            return (
                group,
                Some((
                    DockTarget::Edge { area, zone },
                    side(bounds, zone_on_screen, 0.25),
                )),
            );
        }
        let Some(group) = group else {
            // Between the groups of a tree, such as on a divider, there is no
            // indicator either. A tree with no group takes the panel itself.
            let in_tree = order.iter().any(|id| {
                let control = &self.nodes[id].control;
                matches!(control, Control::DockGroup { float: false, .. })
            });
            if in_tree {
                return (None, loose());
            }
            let inside = DockTarget::Edge {
                area,
                zone: DockZone::Center,
            };
            return (None, Some((inside, bounds)));
        };
        let node = &self.nodes[&group];
        let Control::DockGroup { panels, slots, .. } = &node.control else {
            return (None, None);
        };
        let Some(anchor) = panels.first().cloned() else {
            return (None, None);
        };
        let strip = node
            .children
            .first()
            .and_then(|tabs| {
                self.nodes[tabs].child_by_key(&self.nodes, &WidgetKey::Named("$strip".into()))
            })
            .map(|strip| &self.nodes[strip]);
        if indicator.is_none()
            && let Some(strip) = strip.filter(|strip| strip.bounds.contains(point))
        {
            let (index, bar) = self.tab_drop(strip, slots, panels, point);
            return (Some(group), Some((DockTarget::Tab { anchor, index }, bar)));
        }
        let target = indicator
            .map(|zone_on_screen| {
                let zone = zone_on_screen.for_layout(node.resolved.rtl());
                (
                    DockTarget::Group { anchor, zone },
                    side(node.bounds, zone_on_screen, 0.5),
                )
            })
            .or_else(loose);
        (Some(group), target)
    }

    /// The topmost group at `point`, of those in paint `order`. A floating
    /// group's frame stands for its group, so nothing behind it is a target.
    fn group_under(&self, order: &[NodeId], point: Point) -> Option<NodeId> {
        let top = *order.iter().rev().find(|id| {
            let node = &self.nodes[*id];
            matches!(node.kind, Kind::DockGroup | Kind::DockFloat) && node.clip.contains(point)
        })?;
        let node = &self.nodes[&top];
        if node.kind == Kind::DockGroup {
            return Some(top);
        }
        let group = |id: &NodeId| self.nodes[id].kind == Kind::DockGroup;
        node.children.iter().copied().find(group)
    }

    /// The drop indicator of `group` at `point`.
    fn compass_zone(&self, group: NodeId, point: Point) -> Option<DockZone> {
        let node = self.nodes.get(&group)?;
        let float = matches!(node.control, Control::DockGroup { float: true, .. });
        compass(node, float)
            .into_iter()
            .find(|(_, rect)| rect.contains(point))
            .map(|(zone, _)| zone)
    }

    /// Where a tab dragged to `point` over a tab strip would be inserted, and
    /// the bar that marks the place.
    fn tab_drop(
        &self,
        strip: &Node,
        slots: &[usize],
        panels: &[String],
        point: Point,
    ) -> (usize, Rect) {
        let rtl = strip.resolved.rtl();
        let tabs: Vec<Rect> = strip
            .children
            .iter()
            .filter(|id| self.nodes[*id].kind == Kind::Tab)
            .map(|id| self.nodes[id].bounds)
            .collect();
        // The tabs whose middle the pointer has passed, in reading order.
        let passed = tabs
            .iter()
            .filter(|tab| {
                let middle = tab.x + tab.width / 2.0;
                if rtl {
                    middle > point.x
                } else {
                    middle < point.x
                }
            })
            .count();
        // The strip shows the tabs of declared panels; the layout's list
        // also holds the others. The drop goes right after the tab it
        // follows, or first when it follows none.
        let index = match passed {
            0 => 0,
            passed => slots.get(passed - 1).map_or(panels.len(), |slot| slot + 1),
        };
        let start = |tab: &Rect| if rtl { tab.x + tab.width } else { tab.x };
        let end = |tab: &Rect| if rtl { tab.x } else { tab.x + tab.width };
        let x = tabs.get(passed).map_or_else(
            || {
                tabs.last().map_or(
                    if rtl {
                        strip.bounds.x + strip.bounds.width
                    } else {
                        strip.bounds.x
                    },
                    end,
                )
            },
            start,
        );
        let bar = Rect {
            x: x - strip.px(2.0),
            y: strip.bounds.y,
            width: strip.px(4.0),
            height: strip.bounds.height,
        };
        (index, bar)
    }

    /// Drop preview, indicators and the dragged tab's label. Painted above content.
    pub(super) fn paint_dock_drag(&mut self, scene: &mut Scene, measurer: &mut impl TextMeasurer) {
        let Some(drag) = self.pointer.dock_drag.as_ref().filter(|drag| drag.active) else {
            return;
        };
        let zoom = self.nodes.get(&drag.dock).map_or(1.0, |dock| dock.zoom);
        // Nothing here is a node, so every rectangle names itself as damage.
        let mut painted = Vec::new();
        let theme = &self.config.theme;
        let accent = theme.accent;
        if let Some((_, preview)) = &drag.target
            && preview.width > 0.0
        {
            painted.push(*preview);
            scene.primitives.push(Primitive::Quad {
                rect: *preview,
                color: Color(accent.0, accent.1, accent.2, 70),
                radius: 6.0 * zoom,
            });
        }
        let mut indicators = Vec::new();
        if let Some(dock) = self.nodes.get(&drag.dock) {
            indicators.extend(edges(dock));
        }
        if let Some(group) = drag.group.and_then(|id| self.nodes.get(&id)) {
            let float = matches!(group.control, Control::DockGroup { float: true, .. });
            indicators.extend(compass(group, float));
        }
        let pointer = self.pointer.position.unwrap_or_default();
        for (zone, rect) in indicators {
            painted.push(rect);
            // The edge sets an indicator apart from a floating group's frame,
            // which is in the same colour.
            scene.primitives.push(Primitive::Quad {
                rect,
                color: theme.popup_border,
                radius: 6.0 * zoom,
            });
            scene.primitives.push(Primitive::Quad {
                rect: Rect {
                    x: rect.x + zoom,
                    y: rect.y + zoom,
                    width: rect.width - 2.0 * zoom,
                    height: rect.height - 2.0 * zoom,
                },
                color: theme.popup,
                radius: 5.0 * zoom,
            });
            let inner = Rect {
                x: rect.x + 6.0 * zoom,
                y: rect.y + 6.0 * zoom,
                width: rect.width - 12.0 * zoom,
                height: rect.height - 12.0 * zoom,
            };
            scene.primitives.push(Primitive::Quad {
                rect: side(inner, zone, 0.5),
                color: if rect.contains(pointer) {
                    accent
                } else {
                    theme.text_muted
                },
                radius: 2.0 * zoom,
            });
        }
        let style = TextStyle {
            font_size: 13.0 * zoom,
            family: theme.font_family.clone(),
            ..TextStyle::default()
        };
        // Outside the window there is no place to draw the label at.
        if let Some(pointer) = self.pointer.position {
            let measured = measurer.measure_styled(&drag.title, &style, None);
            let rect = Rect {
                x: pointer.x + 14.0 * zoom,
                y: pointer.y + 14.0 * zoom,
                width: measured.width + 16.0 * zoom,
                height: measured.height + 12.0 * zoom,
            };
            painted.push(rect);
            scene.primitives.push(Primitive::Quad {
                rect,
                color: theme.popup,
                radius: 6.0 * zoom,
            });
            scene.primitives.push(Primitive::StyledText {
                rect: Rect {
                    x: rect.x + 8.0 * zoom,
                    y: rect.y + 6.0 * zoom,
                    width: measured.width,
                    height: measured.height,
                },
                text: drag.title.clone(),
                style,
                color: theme.text,
            });
        }
        for rect in painted {
            self.painted_overlay(rect);
        }
    }
}
