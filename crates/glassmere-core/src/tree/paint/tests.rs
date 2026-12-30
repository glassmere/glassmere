//! Unit tests for the parent module, kept in their own file so the module itself stays short.

use super::super::bounds::Opener;
use super::*;
use crate::{
    Action, Button, Command, Direction, Event, ItemId, Key, Label, ListModel, ListState, Menu,
    MenuEntry, MenuItem, Modifiers, MonospaceMeasurer, PopoverOptions, Shadow, Tab, Transition, Ui,
    VirtualListOptions,
};
use alloc::format;
use alloc::string::String;

impl Context {
    /// The bounds walk written the plain way, which the walk the context
    /// runs by must give the same results as: it works out everything for
    /// every node and copies the children of each.
    #[expect(
        clippy::too_many_lines,
        reason = "the walk in one piece, to be read beside the one it checks"
    )]
    pub(crate) fn update_bounds_reference(&mut self, id: NodeId, origin: Point, clip: Rect) {
        let viewport = self.nodes[&self.root].bounds;
        let node = &self.nodes[&id];
        let hidden =
            node.style.hidden || node.parent.is_some_and(|parent| self.nodes[&parent].hidden);
        let unclipped = node.unclipped();
        self.paint.has_unclipped |= unclipped;
        self.paint.hidden_changed |= node.hidden != hidden;
        let old_bounds = node.bounds;
        let old_clip = node.clip;
        let old_scroll = node.scroll;
        let (content_left, content_right, content_bottom) = self.children_reach_reference(node);
        // The row a submenu's panel opens beside.
        let beside = node
            .parent
            .filter(|_| node.kind == Kind::Popup)
            .map(|parent| &self.nodes[&parent])
            .filter(|parent| matches!(parent.control, Control::Submenu { .. }))
            .and_then(|row| {
                Some(Opener {
                    row: row.bounds,
                    padding: row.style.inset(),
                    menu: self.nodes[&row.parent?].bounds,
                    rtl: row.resolved.rtl(),
                    lap: row.px(super::super::bounds::LAP),
                })
            });
        let node = live_mut(&mut self.nodes, id);
        let layout = self.layout.layout(node.layout_id).unwrap();
        node.bounds = Rect {
            x: origin.x + layout.location.x,
            y: origin.y + layout.location.y,
            width: layout.size.width,
            height: layout.size.height,
        };
        let layout_rect = Rect {
            x: layout.location.x,
            y: layout.location.y,
            width: layout.size.width,
            height: layout.size.height,
        };
        let old_layout_rect = core::mem::replace(&mut node.layout_rect, layout_rect);
        let clip = if matches!(node.kind, Kind::Popup | Kind::Popover) {
            place_popup_reference(
                node,
                &self.overlays.popup_parents,
                self.overlays.popup,
                beside,
                viewport,
                origin,
            );
            viewport
        } else {
            clip
        };
        // Hit tests skip what a clip rules out (`last_at`). Whatever else sets
        // a clip must keep that true of every node but a popup or popover: a
        // non-empty clip of a child starts no further left or up than its
        // parent's, and a clip is empty where its parent's is. The one empty
        // clip that does not start inside its parent's is that of a hidden
        // strip scroll button.
        node.clip = clip.intersect(node.bounds);
        node.hidden = hidden;
        if hidden {
            node.clip.width = 0.0;
            node.clip.height = 0.0;
        }
        fit_scroll_reference(node, (content_left, content_right, content_bottom));
        let rtl = node.resolved.rtl();
        let origin = Point {
            x: node.bounds.x
                + if rtl {
                    node.scroll.offset_x
                } else {
                    -node.scroll.offset_x
                },
            y: node.bounds.y - node.scroll.offset,
        };
        let clip = if unclipped { clip } else { node.clip };
        // Placing a child needs the tree mutably, so the children are copied.
        let children = node.children.clone();
        let node = live_mut(&mut self.nodes, id);
        if old_bounds != node.bounds {
            self.diagnostic.bounds_changed = true;
        }
        self.census.resized |= old_bounds.width != node.bounds.width;
        if old_bounds != node.bounds || old_clip != node.clip || old_scroll != node.scroll {
            let reach = self
                .shadow_of(&self.nodes[&id])
                .map_or(0.0, |shadow| super::shadow_reach(&shadow));
            self.add_damage(super::grown(old_clip, reach));
            // A node painted from its corner that only moved, and that shows
            // or does not as before, keeps its paint, and every chunk it is
            // in is put into the scene again.
            let node = &self.nodes[&id];
            let (bounds, clip) = (node.bounds, node.clip);
            let empty = |clip: Rect| clip.width <= 0.0 || clip.height <= 0.0;
            let carried = node.paint_cache.clone().filter(|chunk| {
                chunk.corner.get().is_some()
                    && (old_bounds.width, old_bounds.height) == (bounds.width, bounds.height)
                    && empty(old_clip) == empty(clip)
            });
            match carried {
                Some(chunk) => {
                    let (painted, mut above) = (self.painted_area(node), node.parent);
                    self.add_damage(painted);
                    chunk.carry(Point {
                        x: bounds.x,
                        y: bounds.y,
                    });
                    while let Some(id) = above {
                        let node = &self.nodes[&id];
                        if let Some(chunk) = &node.paint_cache {
                            chunk.placed.set((0, 0));
                        }
                        above = node.parent;
                    }
                    self.pending |= Dirty::PAINT;
                }
                None => self.invalidate_paint(id),
            }
        }
        self.note_layout_change(id, old_layout_rect, layout_rect);
        self.update_children_reference(id, &children, origin, clip);
    }

    /// How far the children reach past the node's own box, per side.
    fn children_reach_reference(&self, node: &Node) -> (f32, f32, f32) {
        node.children
            .iter()
            .filter(|child| {
                !matches!(self.nodes[*child].kind, Kind::Popup | Kind::Popover)
                    && !matches!(self.nodes[*child].control, Control::StripScroll { .. })
            })
            .map(|child| *self.layout.layout(self.nodes[child].layout_id).unwrap())
            .fold(
                (0.0_f32, 0.0_f32, 0.0_f32),
                |(left, right, bottom), layout| {
                    (
                        left.min(layout.location.x),
                        right.max(layout.location.x + layout.size.width),
                        bottom.max(layout.location.y + layout.size.height),
                    )
                },
            )
    }

    /// The children of node `id`, placed the plain way: a tab strip that scrolls has
    /// its menu and scroll buttons placed too.
    fn update_children_reference(
        &mut self,
        id: NodeId,
        children: &[NodeId],
        origin: Point,
        clip: Rect,
    ) {
        let node = &self.nodes[&id];
        let bounds = node.bounds;
        let rtl = node.resolved.rtl();
        // A tab strip that scrolls keeps its panel menu at the end edge, and
        // the tabs stop where the menu starts.
        let (offset_x, maximum_x) = (node.scroll.offset_x, node.scroll.maximum_x);
        let strip = node.kind == Kind::TabList;
        let pinned = (node.kind == Kind::TabList && node.scroll.maximum_x > 0.0)
            .then(|| {
                node.child_by_key(&self.nodes, &WidgetKey::named(STRIP_MENU))
                    .copied()
            })
            .flatten()
            .map(|menu| {
                let layout = self.layout.layout(self.nodes[&menu].layout_id).unwrap();
                (menu, layout.location.x, layout.size.width)
            });
        // What a scrolling strip shows of its tabs: its box, less the menu and
        // less the button over each side with tabs hidden past it, so nothing
        // of a tab is drawn under a button.
        let tabs = (strip && maximum_x > 0.0).then(|| {
            let menu = pinned.map_or(0.0, |(_, _, width)| width);
            let (start, end) = (offset_x >= 0.5, maximum_x - offset_x >= 0.5);
            // The start side is on the right in a right-to-left strip.
            let (left_button, right_button) = if rtl { (end, start) } else { (start, end) };
            let left = bounds.x
                + if rtl { menu } else { 0.0 }
                + if left_button { STRIP_BUTTON } else { 0.0 };
            let right = bounds.x + bounds.width
                - if rtl { 0.0 } else { menu }
                - if right_button { STRIP_BUTTON } else { 0.0 };
            Rect {
                x: left,
                width: (right - left).max(0.0),
                ..bounds
            }
        });
        for &child in children {
            // The scroll buttons sit over the edges of the part that shows
            // tabs, and only on a side with tabs hidden past it.
            if let Control::StripScroll { end } = self.nodes[&child].control {
                let hidden = if end { maximum_x - offset_x } else { offset_x };
                let menu = pinned.map_or(0.0, |(_, _, width)| width);
                let (left, right) = if rtl {
                    (bounds.x + menu, bounds.x + bounds.width)
                } else {
                    (bounds.x, bounds.x + bounds.width - menu)
                };
                // The start side is on the right in a right-to-left strip.
                let x = if end == rtl {
                    left
                } else {
                    right - STRIP_BUTTON
                };
                let layout_x = self
                    .layout
                    .layout(self.nodes[&child].layout_id)
                    .unwrap()
                    .location
                    .x;
                let origin = Point {
                    x: x - layout_x,
                    y: origin.y,
                };
                let shown = if hidden >= 0.5 {
                    clip
                } else {
                    Rect {
                        width: 0.0,
                        height: 0.0,
                        ..bounds
                    }
                };
                self.update_bounds_reference(child, origin, shown);
                continue;
            }
            match (pinned, tabs) {
                (Some((menu, x, width)), _) if menu == child => {
                    let edge = if rtl {
                        bounds.x
                    } else {
                        bounds.x + bounds.width - width
                    };
                    let origin = Point {
                        x: edge - x,
                        y: origin.y,
                    };
                    self.update_bounds_reference(child, origin, clip);
                }
                (_, Some(tabs)) => {
                    self.update_bounds_reference(child, origin, clip.intersect(tabs));
                }
                _ => self.update_bounds_reference(child, origin, clip),
            }
        }
    }
}

/// Where a popup or popover goes, the plain way: at the request point of a
/// context menu or beside the row of a submenu, kept inside the window.
fn place_popup_reference(
    node: &mut Node,
    popup_parents: &[PopupState],
    popup: Option<PopupState>,
    beside: Option<Opener>,
    viewport: Rect,
    origin: Point,
) {
    // Context menus anchor at the request point instead of below the owner.
    let anchored = (node.kind == Kind::Popup)
        .then(|| {
            popup_parents
                .iter()
                .copied()
                .chain(popup)
                .find(|popup| Some(popup.owner) == node.parent)
                .and_then(|popup| popup.anchor)
        })
        .flatten();
    if let Some(anchor) = anchored {
        node.bounds.x = if node.resolved.rtl() {
            anchor.x - node.bounds.width
        } else {
            anchor.x
        };
        node.bounds.y = anchor.y;
    }
    node.bounds.width = node.bounds.width.min(viewport.width);
    node.bounds.height = node.bounds.height.min(viewport.height);
    if let Some(opener) = beside {
        let level = (opener.row.y - node.style.inset())
            .min(viewport.height - node.bounds.height)
            .max(0.0);
        let size = Size {
            width: node.bounds.width,
            height: node.bounds.height,
        };
        let at = opener.place(size, level, viewport);
        node.bounds.x = at.x;
        node.bounds.y = at.y;
    }
    node.bounds.x = node
        .bounds
        .x
        .clamp(0.0, (viewport.width - node.bounds.width).max(0.0));
    if beside.is_none() && node.bounds.y + node.bounds.height > viewport.height {
        let above = anchored.map_or(origin.y, |anchor| anchor.y);
        node.bounds.y = above - node.bounds.height;
    }
    node.bounds.y = node
        .bounds
        .y
        .clamp(0.0, (viewport.height - node.bounds.height).max(0.0));
}

/// How far a node scrolls, the plain way, from how far its children reach.
fn fit_scroll_reference(
    node: &mut Node,
    (content_left, content_right, content_bottom): (f32, f32, f32),
) {
    if matches!(node.kind, Kind::Scroll | Kind::Popup | Kind::Collection) {
        node.scroll.maximum = (content_bottom + node.style.inset() - node.bounds.height).max(0.0);
        node.scroll.offset = node.scroll.offset.clamp(0.0, node.scroll.maximum);
    }
    let rtl = node.resolved.rtl();
    if matches!(node.kind, Kind::Scroll | Kind::Collection | Kind::TabList) {
        // Content overflows at the end side: past the right edge, or past
        // the left edge in a right-to-left container.
        let padding = node.style.inset();
        let overflow = if rtl {
            padding - content_left
        } else {
            content_right + padding - node.bounds.width
        };
        // A fraction of a pixel from rounding is not worth a scrollbar.
        node.scroll.maximum_x = if overflow >= 0.5 { overflow } else { 0.0 };
        node.scroll.offset_x = node.scroll.offset_x.clamp(0.0, node.scroll.maximum_x);
    }
}

/// Two contexts that are given the same frames and events, one walking
/// bounds as `update_bounds` does and the other as
/// `update_bounds_reference` does, and are compared after each step.
struct Twins {
    walked: Context,
    reference: Context,
}

fn bits(rect: Rect) -> [u32; 4] {
    [rect.x, rect.y, rect.width, rect.height].map(f32::to_bits)
}

fn scroll_bits(scroll: ScrollState) -> [u32; 4] {
    [
        scroll.offset,
        scroll.maximum,
        scroll.offset_x,
        scroll.maximum_x,
    ]
    .map(f32::to_bits)
}

fn sorted(ids: impl Iterator<Item = NodeId>) -> Vec<u64> {
    let mut ids: Vec<u64> = ids.map(|id| id.0).collect();
    ids.sort_unstable();
    ids
}

impl Twins {
    fn new(direction: Direction) -> Self {
        let mut walked = Context::new();
        let mut reference = Context::new();
        reference.paint.reference_walk = true;
        walked.set_direction(direction);
        reference.set_direction(direction);
        Self { walked, reference }
    }

    /// Runs `step` on both and compares what it returns and what it left.
    fn each<R: PartialEq + core::fmt::Debug>(&mut self, step: impl Fn(&mut Context) -> R) -> R {
        for context in [&mut self.walked, &mut self.reference] {
            context.diagnostic.bounds_changed = false;
        }
        let walked = step(&mut self.walked);
        let reference = step(&mut self.reference);
        assert_eq!(walked, reference);
        self.compare();
        walked
    }

    fn frame(&mut self, size: Size, page: &Page) {
        self.each(|context| {
            context.run(size, &mut MonospaceMeasurer, |ui| view(ui, page));
        });
    }

    fn pointer_at(&mut self, path: &[&str]) {
        self.each(|context| {
            let bounds = context.nodes[&context.find(path).unwrap()].bounds;
            context.event(Event::pointer_moved(Point {
                x: bounds.x + bounds.width / 2.0,
                y: bounds.y + bounds.height / 2.0,
            }))
        });
    }

    fn wheel(&mut self, delta_x: f32, delta_y: f32) {
        self.each(|context| context.event(Event::scroll(delta_x, delta_y)));
    }

    fn press(&mut self, key: Key) {
        self.each(|context| {
            let down = context.event(Event::KeyDown {
                key,
                modifiers: Modifiers::default(),
                repeat: false,
            });
            (down, context.event(Event::KeyUp(key)))
        });
    }

    fn compare(&self) {
        let (walked, reference) = (&self.walked, &self.reference);
        let ids = sorted(walked.nodes.keys().copied());
        assert_eq!(ids, sorted(reference.nodes.keys().copied()));
        for id in ids {
            let id = NodeId(id);
            let (one, other) = (&walked.nodes[&id], &reference.nodes[&id]);
            let node = format!("{:?} {:?} {:?}", id, one.kind, one.key);
            assert_eq!(bits(one.bounds), bits(other.bounds), "bounds of {node}");
            assert_eq!(bits(one.clip), bits(other.clip), "clip of {node}");
            assert_eq!(
                bits(one.layout_rect),
                bits(other.layout_rect),
                "layout of {node}"
            );
            assert_eq!(
                scroll_bits(one.scroll),
                scroll_bits(other.scroll),
                "scroll of {node}"
            );
            assert_eq!(one.hidden, other.hidden, "hidden of {node}");
            assert_eq!(
                one.paint_cache.is_some(),
                other.paint_cache.is_some(),
                "paint cache of {node}"
            );
            // Where a layout animation starts from, and when, are private to
            // the module that runs it: they show in what `Debug` prints.
            assert_eq!(
                format!("{:?}", one.anim),
                format!("{:?}", other.anim),
                "anim of {node}"
            );
        }
        // The damage in the order it was added: the merge of more regions
        // than there is room for depends on it.
        let damage = |context: &Context| {
            context
                .paint
                .pending_damage
                .iter()
                .map(|rect| bits(*rect))
                .collect::<Vec<_>>()
        };
        assert_eq!(damage(walked), damage(reference), "pending damage");
        assert_eq!(
            walked.diagnostic.bounds_changed, reference.diagnostic.bounds_changed,
            "bounds changed"
        );
        assert_eq!(
            sorted(walked.paint.spare_chunks.keys().copied()),
            sorted(reference.paint.spare_chunks.keys().copied()),
            "spare chunks"
        );
        assert_eq!(walked.pointer.hovered, reference.pointer.hovered);
        assert_eq!(
            walked.ime_cursor_rect().map(bits),
            reference.ime_cursor_rect().map(bits),
            "input method rectangle"
        );
        assert_eq!(walked.pending, reference.pending);
        let due = |context: &Context| {
            let census = &context.census;
            (census.resized, census.ellipses_due, census.editors_due)
        };
        assert_eq!(due(walked), due(reference), "what is due to be prepared");
        assert_eq!(walked.paint.has_unclipped, reference.paint.has_unclipped);
        assert_eq!(walked.paint.geometry_dirty, reference.paint.geometry_dirty);
        assert_eq!(walked.paint.clips_valid, reference.paint.clips_valid);
        let regions = |context: &Context| {
            context
                .damage_regions()
                .iter()
                .map(|rect| bits(*rect))
                .collect::<Vec<_>>()
        };
        assert_eq!(regions(walked), regions(reference), "damage regions");
        assert!(
            walked.scene().primitives == reference.scene().primitives,
            "scene"
        );
    }
}

/// What the view declares.
struct Page {
    rows: usize,
    tabs: usize,
    selected: usize,
    popover: bool,
    /// Whether the boxes are closer together.
    tight: bool,
    /// Whether the unclipped column with a button inside is hidden, and so is
    /// the button.
    hidden: bool,
}

/// A model of rows labelled by their index.
struct Rows(usize);

impl ListModel for Rows {
    fn len(&self) -> usize {
        self.0
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        ((id.0 as usize) < self.0).then_some(id.0 as usize)
    }
    fn label(&self, index: usize) -> String {
        format!("Row {index}")
    }
}

fn menu() -> Menu {
    let command = |id: &str, label: &str| MenuEntry::Command(Command::with_id(id, label, None));
    Menu::new([
        command("open", "Open..."),
        MenuEntry::submenu(
            "Recent",
            [
                command("a", "a.txt"),
                MenuEntry::submenu("More", [command("b", "b.txt"), command("c", "c.txt")]),
            ],
        ),
        command("save", "Save"),
    ])
}

/// Nested scrolling containers that overflow on both axes, a list, a
/// tab strip that overflows, and every kind of overlay.
fn view(ui: &mut Ui<'_>, page: &Page) {
    ui.keyed("outer", |ui| outer_scroll(ui, page.rows));
    // Boxes that stay apart wherever they are: more of them move than
    // damage has room for regions. They glide to where layout puts them.
    ui.keyed("boxes", |ui| {
        ui.row(
            Style::default()
                .width(Length::Px(480.0))
                .height(Length::Px(30.0))
                .gap(if page.tight { 20.0 } else { 30.0 }),
            |ui| {
                for index in 0..12 {
                    ui.keyed(format!("box{index}"), |ui| {
                        ui.label(
                            Label::new("").style(
                                Style::default()
                                    .width(Length::Px(10.0))
                                    .height(Length::Px(10.0))
                                    .layout_transition(Transition::new(160))
                                    .background(Color::rgb(20 * index as u8, 90, 200)),
                            ),
                        );
                    });
                }
            },
        );
    });
    ui.keyed("veil", |ui| {
        ui.column(
            Style {
                hidden: page.hidden,
                unclipped: true,
                ..Style::default()
            },
            |ui| {
                ui.keyed("inside", |ui| ui.button("Inside"));
            },
        );
    });
    ui.keyed("list", |ui| {
        ui.virtual_list(
            &Rows(60),
            &ListState::default(),
            VirtualListOptions {
                height: 150.0,
                row_height: 30.0,
                ..VirtualListOptions::default()
            },
            |_| (),
        );
    });
    ui.keyed("tabs", |ui| {
        let tabs: Vec<Tab> = (0..page.tabs)
            .map(|tab| Tab::new(format!("Tab number {tab}")))
            .collect();
        ui.tabs(
            page.selected,
            &tabs,
            |_| (),
            |ui, tab| {
                ui.label(format!("Panel {tab}"));
            },
        );
    });
    ui.keyed("area", |ui| {
        let items: Vec<MenuItem> = (0..24)
            .map(|item| MenuItem::new(format!("Item {item}")))
            .collect();
        ui.context_menu(
            &items,
            Style::default()
                .width(Length::Px(200.0))
                .height(Length::Px(60.0)),
            |_| (),
            |ui| {
                ui.keyed("hint", |ui| ui.label("Right-click"));
            },
        );
    });
    ui.keyed("bar", |ui| {
        ui.row(Style::default().gap(8.0), |ui| {
            ui.keyed("share", |ui| ui.button("Share"));
            ui.keyed("pop", |ui| {
                ui.popover(
                    page.popover,
                    PopoverOptions::default(),
                    |_| (),
                    |ui| {
                        ui.keyed("hint", |ui| ui.label("Share this with anyone"));
                        ui.keyed("copy", |ui| ui.button("Copy link"));
                    },
                );
            });
            ui.keyed("file", |ui| {
                ui.command_menu("File", &menu());
            });
        });
    });
}

/// Rows of buttons that overflow across, and a scroll view nested in them.
fn outer_scroll(ui: &mut Ui<'_>, rows: usize) {
    ui.scroll(
        Style::default().height(Length::Px(220.0)).padding(8.0),
        |ui| {
            for row in 0..rows {
                ui.keyed(format!("row{row}"), |ui| {
                    ui.row(Style::default().gap(30.0), |ui| {
                        for column in 0..6 {
                            ui.keyed(format!("button{column}"), |ui| {
                                ui.button(
                                    Button::new("Open")
                                        .style(Style::button().width(Length::Px(110.0))),
                                );
                            });
                        }
                    });
                });
            }
            ui.keyed("inner", |ui| {
                ui.scroll(Style::default().height(Length::Px(90.0)), |ui| {
                    for row in 0..8 {
                        ui.keyed(format!("n{row}"), |ui| ui.label("nested row"));
                    }
                });
            });
        },
    );
}

const BIG: Size = Size::new(480.0, 900.0);

/// Walks the bounds of the same tree through every kind of change, in
/// the direction given.
fn gallery(direction: Direction) {
    let mut twins = Twins::new(direction);
    let mut page = Page {
        rows: 30,
        tabs: 14,
        selected: 0,
        popover: false,
        tight: false,
        hidden: false,
    };
    twins.frame(BIG, &page);

    // Wheels over the containers that scroll, down and up and sideways.
    for path in [
        &["outer"][..],
        &["outer", "inner"],
        &["list"],
        &["tabs", "$strip"],
    ] {
        twins.pointer_at(path);
        for (delta_x, delta_y) in [
            (0.0, 120.0),
            (0.0, 120.0),
            (60.0, 0.0),
            (0.0, -300.0),
            (-40.0, 0.0),
        ] {
            twins.wheel(delta_x, delta_y);
        }
        twins.frame(BIG, &page);
    }
    // A tab that is not in view is brought into it.
    page.selected = 11;
    twins.frame(BIG, &page);
    page.selected = 2;
    twins.frame(BIG, &page);

    // A window narrower than the content, and then wider.
    for size in [Size::new(200.0, 200.0), Size::new(333.5, 417.25), BIG] {
        twins.frame(size, &page);
    }

    gallery_overlays(&mut twins, &mut page);

    // A column that is hidden, with what is in it, and shown again.
    for hidden in [true, false] {
        page.hidden = hidden;
        twins.frame(BIG, &page);
    }

    // Content that shrinks, so that offsets are clamped, and grows again.
    twins.pointer_at(&["outer"]);
    twins.wheel(0.0, 5000.0);
    page.rows = 2;
    twins.frame(BIG, &page);
    page.rows = 30;
    twins.frame(BIG, &page);

    // Boxes that glide to where layout puts them: from their places, from
    // where they are drawn partway, and from their places again once the
    // glide is over.
    for (now, tight) in [(100, true), (140, false), (900, true), (900, false)] {
        page.tight = tight;
        twins.each(|context| context.set_now(Duration::from_millis(now)));
        twins.frame(BIG, &page);
    }

    gallery_stale_state(&mut twins, &page);
}

/// A context menu, a popover, and a menu with its submenus, in windows that
/// have room and in ones that have not.
fn gallery_overlays(twins: &mut Twins, page: &mut Page) {
    // A context menu, taller than a small window, anchored at the pointer.
    twins.pointer_at(&["area"]);
    twins.each(|context| {
        let at = context.pointer.position.unwrap();
        context.event(Event::ContextMenu(at))
    });
    twins.frame(BIG, page);
    twins.pointer_at(&["area", "$popup"]);
    twins.wheel(0.0, 100.0);
    // The window shrinks while the menu is open.
    twins.frame(Size::new(300.0, 260.0), page);
    twins.wheel(0.0, 100.0);
    twins.press(Key::Escape);
    twins.frame(BIG, page);

    // A popover, and the window shrinking under it.
    page.popover = true;
    twins.frame(BIG, page);
    twins.frame(Size::new(260.0, 400.0), page);
    page.popover = false;
    twins.frame(BIG, page);

    // A menu and its submenus, in a window with room and in one without.
    twins.each(|context| {
        let button = context.find(&["bar", "file"]).unwrap();
        context.action(button, Action::Activate)
    });
    twins.frame(BIG, page);
    twins.press(Key::ArrowDown);
    twins.press(Key::ArrowRight);
    twins.frame(BIG, page);
    twins.press(Key::ArrowDown);
    twins.press(Key::Enter);
    twins.frame(BIG, page);
    twins.frame(Size::new(400.0, 300.0), page);
    twins.press(Key::Escape);
    twins.frame(BIG, page);
}

/// Nodes whose old clip or scroll, or whose place in layout, is not where the
/// walk finds it.
fn gallery_stale_state(twins: &mut Twins, page: &Page) {
    // Nodes whose old clip or scroll differs from what the walk finds
    // while their boxes are where they were.
    twins.each(|context| {
        for node in context.nodes.values_mut() {
            node.clip.x += 3.0;
        }
        context.refresh_bounds(context.window.size);
    });
    twins.frame(BIG, page);
    for path in [&["outer"][..], &["list"], &["tabs", "$strip"]] {
        twins.each(|context| {
            let id = context.find(path).unwrap();
            let scroll = &mut live_mut(&mut context.nodes, id).scroll;
            scroll.maximum = 99.0;
            scroll.maximum_x = 99.0;
            context.refresh_bounds(context.window.size);
        });
        twins.frame(BIG, page);
    }
    // Twelve boxes whose old clips are clear of the new ones and whose
    // places in layout have moved, so that each starts to glide: the damage
    // is added in the order the walk adds it.
    twins.each(|context| {
        for index in 0..12 {
            let id = context.find(&["boxes", &format!("box{index}")]).unwrap();
            let node = live_mut(&mut context.nodes, id);
            node.clip.x += 20.0;
            node.layout_rect.x += 5.0;
        }
        context.refresh_bounds(context.window.size);
    });
    twins.frame(BIG, page);
}

#[test]
fn the_walk_gives_what_the_plain_one_does_through_every_kind_of_change() {
    gallery(Direction::Ltr);
}

#[test]
fn the_walk_gives_what_the_plain_one_does_in_a_right_to_left_tree() {
    gallery(Direction::Rtl);
}

/// `run` takes `hidden_changed` once the walk has set it, so the walk is run
/// by hand here.
#[test]
fn the_walk_notes_a_node_that_is_hidden_or_shown_and_what_is_in_it() {
    let mut twins = Twins::new(Direction::Ltr);
    let page = Page {
        rows: 2,
        tabs: 2,
        selected: 0,
        popover: false,
        tight: false,
        hidden: false,
    };
    twins.frame(BIG, &page);
    // Whether the walk noted a change, and whether the button inside is hidden.
    let mut walk = |hidden: Option<bool>| {
        twins.each(|context| {
            if let Some(hidden) = hidden {
                let id = context.find(&["veil"]).unwrap();
                live_mut(&mut context.nodes, id).style.hidden = hidden;
            }
            context.paint.hidden_changed = false;
            context.refresh_bounds(context.window.size);
            let inside = context.find(&["veil", "inside"]).unwrap();
            (context.paint.hidden_changed, context.nodes[&inside].hidden)
        })
    };
    assert_eq!(walk(None), (false, false), "nothing moved");
    assert_eq!(walk(Some(true)), (true, true), "hidden, and the button");
    assert_eq!(walk(Some(true)), (false, true), "still hidden");
    assert_eq!(walk(Some(false)), (true, false), "shown again");
}

/// A page with nothing unclipped and no overlay, where a scroll places only
/// what is inside the view that moved: buttons around a scroll view that
/// overflows on both axes and holds a field, a hidden column, a label with a
/// shadow, a box that glides and a nested view, and a list.
fn sheet(ui: &mut Ui<'_>) {
    ui.keyed("before", |ui| ui.button("Before"));
    ui.keyed("outer", |ui| {
        ui.scroll(
            Style::default()
                .width(Length::Px(400.0))
                .height(Length::Px(320.0))
                .padding(8.0),
            |ui| {
                ui.keyed("name", |ui| ui.text_input("Name", "typed", |_| ()));
                ui.keyed("gone", |ui| {
                    ui.column(
                        Style {
                            hidden: true,
                            ..Style::default()
                        },
                        |ui| {
                            ui.keyed("inside", |ui| ui.button("Inside"));
                        },
                    );
                });
                ui.keyed("lifted", |ui| {
                    ui.label(
                        Label::new("Lifted").style(
                            Style::default()
                                .shadow(Shadow::lift(Color::rgb(0, 0, 0), 6.0, 2.0))
                                .layout_transition(Transition::new(160)),
                        ),
                    );
                });
                ui.keyed("inner", |ui| {
                    ui.scroll(Style::default().height(Length::Px(90.0)), |ui| {
                        for row in 0..8 {
                            ui.keyed(format!("n{row}"), |ui| ui.label("nested row"));
                        }
                    });
                });
                for row in 0..12 {
                    ui.keyed(format!("row{row}"), |ui| {
                        ui.button(
                            Button::new("Open").style(Style::button().width(Length::Px(700.0))),
                        );
                    });
                }
            },
        );
    });
    ui.keyed("list", |ui| {
        ui.virtual_list(
            &Rows(60),
            &ListState::default(),
            VirtualListOptions {
                height: 150.0,
                row_height: 30.0,
                ..VirtualListOptions::default()
            },
            |_| (),
        );
    });
    ui.keyed("after", |ui| ui.button("After"));
}

fn sheet_frame(context: &mut Context) {
    context.run(BIG, &mut MonospaceMeasurer, sheet);
}

/// The sheet with its field focused, so that the input method has a
/// rectangle to follow.
fn focused_sheet(context: &mut Context) {
    sheet_frame(context);
    let field = context.find(&["outer", "name"]).unwrap();
    assert!(context.action(field, Action::Focus));
    sheet_frame(context);
}

/// Wheels over each view of the sheet, several to a frame, and compares the
/// walk a scroll makes with the plain one of the whole tree.
fn scrolled_sheet(direction: Direction) {
    let mut twins = Twins::new(direction);
    twins.each(focused_sheet);
    for path in [&["outer"][..], &["outer", "inner"], &["list"], &["outer"]] {
        twins.pointer_at(path);
        // Nothing is unclipped and nothing floats, so each of these scrolls
        // is one that places only what it moves.
        assert!(twins.walked.can_prune_at());
        for (delta_x, delta_y) in [
            (0.0, 50.0),
            (0.0, 30.5),
            (60.0, 0.0),
            (0.0, -20.0),
            (-40.0, 0.0),
            (0.0, 5000.0),
            (0.0, -70.0),
        ] {
            twins.wheel(delta_x, delta_y);
        }
        twins.each(sheet_frame);
    }
    // A scroll that follows a change the walk has yet to see.
    twins.each(|context| {
        let id = context.find(&["before"]).unwrap();
        live_mut(&mut context.nodes, id).style.hidden = true;
        context.paint.geometry_dirty = true;
        context.event(Event::scroll(0.0, -30.0))
    });
    twins.each(sheet_frame);
}

#[test]
fn a_scroll_places_what_the_plain_walk_of_the_whole_tree_does() {
    scrolled_sheet(Direction::Ltr);
}

#[test]
fn a_scroll_places_what_the_plain_walk_does_in_a_right_to_left_tree() {
    scrolled_sheet(Direction::Rtl);
}

/// No frame runs after the wheel here: what reads bounds between an event and
/// the next frame finds them moved already.
#[test]
fn a_wheel_moves_what_is_in_the_view_at_once_and_nothing_around_it() {
    let mut context = Context::new();
    focused_sheet(&mut context);
    let bounds = |context: &Context, path: &[&str]| {
        context
            .node(context.find(path).unwrap())
            .map(|node| (node.bounds, node.clip))
            .unwrap()
    };
    // Up by `by` from where it was, to the rounding of the sums on the way.
    let moved = |now: Rect, (before, _): (Rect, Rect), by: f32| {
        (now.y - (before.y - by)).abs() < 0.001 && Rect { y: before.y, ..now } == before
    };
    let around = [&["before"][..], &["outer"], &["list"], &["after"]];
    let inside = [
        &["outer", "name"][..],
        &["outer", "gone", "inside"],
        &["outer", "lifted"],
        &["outer", "inner"],
        &["outer", "inner", "n3"],
        &["outer", "row0"],
        &["outer", "row11"],
    ];
    let places = |context: &Context, paths: &[&[&str]]| {
        paths
            .iter()
            .map(|path| bounds(context, path))
            .collect::<Vec<_>>()
    };
    let (around_before, inside_before) = (places(&context, &around), places(&context, &inside));
    let caret = context.ime_cursor_rect().unwrap();
    let view = bounds(&context, &["outer"]).1;
    let row = bounds(&context, &["outer", "row0"]).0;
    let pointer = Point {
        x: row.x + 20.0,
        y: row.y + row.height / 2.0,
    };
    context.event(Event::pointer_moved(pointer));
    assert_eq!(context.hovered(), context.find(&["outer", "row0"]));

    assert!(context.event(Event::scroll(0.0, 6.0)));
    assert_eq!(places(&context, &around), around_before);
    for (path, before) in inside.iter().zip(&inside_before) {
        assert!(moved(bounds(&context, path).0, *before, 6.0), "{path:?}");
    }
    // The hidden button stays hidden, and a row below the view stays cut.
    assert_eq!(bounds(&context, &["outer", "gone", "inside"]).1.height, 0.0);
    assert_eq!(bounds(&context, &["outer", "row11"]).1.height, 0.0);
    // The input method follows the field, and so does the reader.
    assert_eq!(
        context.ime_cursor_rect().unwrap(),
        Rect {
            y: caret.y - 6.0,
            ..caret
        }
    );
    let field = context.find(&["outer", "name"]).unwrap();
    let read = context
        .snapshots()
        .into_iter()
        .find(|node| node.id == field)
        .unwrap();
    assert!(moved(read.bounds, inside_before[0], 6.0));

    // Far enough that the row two below is under the pointer, which has not
    // moved.
    assert!(context.event(Event::scroll(0.0, row.height * 2.0)));
    let under = context.find(&["outer", "row2"]);
    assert_eq!(context.hit_test(pointer), under);
    assert_eq!(context.hovered(), under);
    let scrolled = 6.0 + row.height * 2.0;

    // The nested view moves what is in it and nothing else, on top of what
    // the outer one moved it by.
    let inner = bounds(&context, &["outer", "inner"]);
    assert!(inner.1.height > 0.0, "the nested view shows: {inner:?}");
    context.event(Event::pointer_moved(Point {
        x: inner.1.x + 20.0,
        y: inner.1.y + inner.1.height / 2.0,
    }));
    assert!(context.event(Event::scroll(0.0, 15.0)));
    assert_eq!(places(&context, &around), around_before);
    for (path, before) in inside.iter().zip(&inside_before) {
        let by = if path.ends_with(&["n3"]) { 15.0 } else { 0.0 };
        assert!(
            moved(bounds(&context, path).0, *before, scrolled + by),
            "{path:?}"
        );
    }

    // The frame draws the view again, with the shadow of the label in it,
    // which reaches 20 px past the label and so 12 px past the view's edge,
    // and nothing above or below.
    sheet_frame(&mut context);
    assert_eq!(
        context.damage_regions(),
        [Rect {
            x: view.x - 12.0,
            width: view.width + 12.0,
            ..view
        }]
    );
}

/// Values for which `y + h - h` is below `y`.
fn rounds_below(heights: &[f32]) -> Vec<(f32, f32)> {
    let mut found = Vec::new();
    for &h in heights {
        for step in 0..4000 {
            let y = step as f32 * 0.1;
            if y + h - h < y {
                found.push((y, h));
                break;
            }
        }
    }
    found
}

#[test]
fn a_line_as_tall_as_its_box_sits_at_its_top_where_rounding_leaves_no_room() {
    let mut cases = vec![(98.4_f32, 40.0_f32)];
    cases.extend(rounds_below(&[17.0, 24.0, 33.5, 48.0]));
    assert!(cases.len() >= 3, "{cases:?}");
    for (y, h) in cases {
        // The box has no more room than the line, and the bound
        // computed from it is below the box's own top.
        assert!(y + h - h < y, "{y} {h}");
        for top in [y - 3.0, y, y + 3.0] {
            assert_eq!(within_box(top, y, h, h), y, "{y} {h} {top}");
        }
    }
}

#[test]
fn a_line_is_kept_in_its_box_as_clamp_would() {
    // (top asked for, box top, box height, line height, result)
    let table = [
        (12.0, 10.0, 40.0, 20.0, 12.0),
        (5.0, 10.0, 40.0, 20.0, 10.0),
        (10.0, 10.0, 40.0, 20.0, 10.0),
        (35.0, 10.0, 40.0, 20.0, 30.0),
        (30.0, 10.0, 40.0, 20.0, 30.0),
        (-4.0, 0.0, 16.0, 10.0, 0.0),
        (4.0, 0.0, 16.0, 10.0, 4.0),
        (80.0, 0.0, 16.0, 10.0, 6.0),
    ];
    for (top, y, extent, height, expected) in table {
        assert_eq!(within_box(top, y, extent, height), expected);
        assert_eq!(top.clamp(y, y + extent - height), expected);
    }
}

/// A grid of two columns over `Rows`.
struct Sheet(Rows, [crate::GridColumn; 2]);

impl ListModel for Sheet {
    fn len(&self) -> usize {
        self.0.len()
    }
    fn item_id(&self, index: usize) -> ItemId {
        self.0.item_id(index)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        self.0.index_of(id)
    }
    fn label(&self, index: usize) -> String {
        self.0.label(index)
    }
}

impl crate::GridModel for Sheet {
    fn columns(&self) -> &[crate::GridColumn] {
        &self.1
    }
    fn cell(&self, row: usize, column: usize) -> String {
        format!("{row}:{column}")
    }
    fn sort(&mut self, _column: usize, _direction: crate::SortDirection) -> bool {
        false
    }
}

/// A widget that fills the box of the node it is in, which is not its own.
#[derive(Clone, Debug, PartialEq)]
struct Around;

impl crate::widget_kind::WidgetKind for Around {
    fn paint(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        scene.primitives.push(Primitive::Quad {
            rect: cx.this().parent().unwrap().bounds(),
            color: Color::rgb(9, 9, 9),
            radius: 0.0,
        });
    }
}

/// A list, a tree with a picture on every row and a grid, with `selected`
/// selected in each, at places and with rows that are not whole pixels, and
/// a list whose rows hold two labels `gap` apart, text to select and an
/// unclipped box, and what is not painted from its corner: a label in a
/// layer, a text field and a widget that reads where another node is.
fn collections(ui: &mut Ui<'_>, tree: &crate::TreeModel, selected: Option<ItemId>, gap: f32) {
    let options = || VirtualListOptions {
        height: 100.0,
        row_height: 23.7,
        ..VirtualListOptions::default()
    };
    let mut state = ListState::default();
    state.select(selected);
    let style = Style {
        padding: 3.3,
        ..Style::default()
    };
    ui.keyed("page", |ui| {
        ui.column(style, |ui| {
            ui.keyed("list", |ui| {
                ui.virtual_list(&Rows(60), &state, options(), |_| ());
            });
            ui.keyed("tree", |ui| ui.tree_view(tree, &state, options(), |_| ()));
            ui.keyed("grid", |ui| {
                let columns = ["Name", "Place"].map(|name| crate::GridColumn::new(name, 90.5));
                let grid = crate::GridState::default();
                ui.data_grid(&Sheet(Rows(60), columns), &grid, options(), |_| ());
            });
            ui.keyed("pairs", |ui| {
                ui.virtual_list_with(
                    &Rows(60),
                    &state,
                    options(),
                    |_| (),
                    |ui, model, index, _| {
                        ui.row(Style::default().gap(gap), |ui| {
                            ui.label("Row");
                            ui.label(model.label(index));
                            let turned = crate::Transform::rotate(10.0);
                            ui.label(Label::new("Lit").style(Style {
                                opacity: 0.5,
                                transform: turned,
                                ..Style::default()
                            }));
                            ui.label(Label::new("Pick").selectable());
                            ui.text_input(crate::TextInput::new("Name"), "Ada", |_| ());
                            let open = Style {
                                unclipped: true,
                                ..Style::default()
                            };
                            ui.container(open, |ui| ui.label("Out"));
                            ui.control(
                                WidgetKey::named("around"),
                                Kind::Container,
                                String::new(),
                                Style::default().width(Length::Px(4.0)),
                                Control::Widget(Box::new(Around)),
                            );
                        });
                    },
                );
            });
        });
    });
}

/// Whether two scenes say the same but for numbers within a thousandth of
/// each other: the sum of a corner and a place in the node, and the sum the
/// node's own painting makes of them, can differ in their last bit.
fn near(one: &Scene, other: &Scene) -> bool {
    const CUTS: [char; 4] = [' ', ',', '(', ')'];
    let (one, other) = (format!("{one:?}"), format!("{other:?}"));
    one.split(CUTS).count() == other.split(CUTS).count()
        && one.split(CUTS).zip(other.split(CUTS)).all(|(one, other)| {
            one == other
                || matches!((one.parse::<f32>(), other.parse::<f32>()),
                    (Ok(one), Ok(other)) if (one - other).abs() <= 1e-3)
        })
}

// A row and what is in it are painted with the node's corner at the origin and
// moved to where the node is as the scene is put together, so that a row a
// scroll moved keeps its paint. Painting each node where it is must give the
// same picture, and a row that moved must be what painting it there gives.
#[test]
fn what_is_in_a_row_is_painted_from_its_corner_and_is_what_painting_it_in_place_gives() {
    let icon =
        crate::Icon::new(glassmere_scene::Image::from_rgba8(1, 1, alloc::vec![255; 4]).unwrap());
    let items = (0..40u64)
        .map(|id| crate::TreeItem::new(ItemId(id), format!("Node {id}")).icon(icon.clone()))
        .collect();
    let tree = crate::TreeModel::new(items).unwrap();
    // `carried` keeps what it painted, `painted` paints every node on every
    // frame, and `placed` paints every node where it is.
    let mut contexts = [Context::new(), Context::new(), Context::new()];
    contexts[2].paint.in_place = true;
    let mut carried_nodes = 0;
    // How far each is scrolled, the row selected, and whether the window
    // reads from the right. From the fourth on the tree has the keyboard.
    let steps: [(f32, Option<ItemId>, bool); 9] = [
        (0.0, None, false),
        (0.0, None, false),
        (37.3, None, false),
        (81.9, Some(ItemId(4)), false),
        (81.9, Some(ItemId(5)), false),
        (12.25, Some(ItemId(5)), false),
        (12.25, Some(ItemId(5)), true),
        (140.6, Some(ItemId(5)), true),
        (2.5, None, false),
    ];
    for (step, (offset, selected, rtl)) in steps.into_iter().enumerate() {
        for (index, context) in contexts.iter_mut().enumerate() {
            context.set_direction(if rtl { Direction::Rtl } else { Direction::Ltr });
            // Over a row of the list, which is lit.
            context.event(Event::pointer_moved(Point { x: 40.0, y: 40.0 }));
            if step == 3 {
                let tree = context.find(&["page", "tree"]).unwrap();
                context.action(tree, Action::Focus);
                context.event(Event::KeyDown {
                    key: Key::ArrowDown,
                    modifiers: Modifiers::default(),
                    repeat: false,
                });
            }
            for path in [
                &["page", "list"][..],
                &["page", "tree"],
                &["page", "grid", "$rows"],
                &["page", "pairs"],
            ] {
                if let Some(rows) = context.find(path) {
                    context.action(rows, Action::ScrollTo(offset));
                }
            }
            if index == 1 {
                for node in context.nodes.values_mut() {
                    node.paint_cache = None;
                }
            }
            let stats = context.run(BIG, &mut MonospaceMeasurer, |ui| {
                // The second label of a pair moves in a row that does not.
                collections(ui, &tree, selected, if step == 5 { 9.5 } else { 4.0 });
            });
            if index == 0 {
                carried_nodes += stats.paint_cache_hits;
            }
        }
        let [carried, painted, placed] = &contexts;
        assert_eq!(carried.scene(), painted.scene(), "scrolled to {offset}");
        assert!(
            near(carried.scene(), placed.scene()),
            "scrolled to {offset}: {:?}\n{:?}",
            carried.scene(),
            placed.scene()
        );
        // Nor does what a frame damages depend on which way a row is painted.
        assert_eq!(
            carried.damage_regions(),
            placed.damage_regions(),
            "scrolled to {offset}"
        );
    }
    let from_corner = |context: &Context| {
        context
            .nodes
            .values()
            .filter_map(|node| node.paint_cache.as_ref())
            .filter(|chunk| chunk.corner.get().is_some())
            .count()
    };
    assert!(from_corner(&contexts[0]) > 30);
    assert_eq!(from_corner(&contexts[2]), 0);
    assert!(carried_nodes > 30, "{carried_nodes} nodes kept their paint");
}

// A chunk that is in the scene stands for every chunk under it, so when one
// is carried, the chunks it is in are put into the scene again even if nothing
// else has them painted.
#[test]
fn a_carried_chunk_has_the_chunks_it_is_in_placed_again() {
    let mut context = Context::new();
    context.run(BIG, &mut MonospaceMeasurer, |ui| {
        let state = ListState::default();
        ui.virtual_list(&Rows(60), &state, VirtualListOptions::default(), |_| ());
    });
    let (row, list) = context
        .nodes
        .iter()
        .find(|(_, node)| node.kind == Kind::CollectionRow && node.bounds.y > 0.0)
        .map(|(id, node)| (*id, node.parent.unwrap()))
        .unwrap();
    let placed = |context: &Context, id| {
        let chunk = context.nodes[&id].paint_cache.as_ref().unwrap();
        (
            chunk.placed.get(),
            chunk.corner.get().map(|corner| corner.y),
        )
    };
    let (before, was) = placed(&context, row);
    assert_ne!(before, (0, 0));
    assert_ne!(placed(&context, list).0, (0, 0));
    // The row moves and the list it is in is not looked at.
    context.nodes.get_mut(&list).unwrap().scroll.offset += 3.0;
    context.refresh_bounds_inside(row);
    assert_eq!(
        placed(&context, row),
        ((0, 0), was.map(|y| y - 3.0)),
        "the row was carried"
    );
    assert_eq!(placed(&context, list).0, (0, 0));
    assert_eq!(placed(&context, context.root).0, (0, 0));
}

// A primitive moved in place is the primitive `translated` gives.
#[test]
fn a_primitive_moved_in_its_slot_is_the_one_translated() {
    let by = Point { x: 3.3, y: -7.1 };
    let rect = Rect {
        x: 1.5,
        y: 2.25,
        width: 10.0,
        height: 4.0,
    };
    let chunk = PaintChunk::new(
        alloc::vec![
            Primitive::PushClip(rect),
            Primitive::Quad {
                rect,
                color: Color::rgb(1, 2, 3),
                radius: 2.0,
            },
            Primitive::Text {
                rect,
                text: "text".into(),
                font_size: 12.0,
                color: Color::rgb(1, 2, 3),
            },
            Primitive::StyledText {
                rect,
                text: "styled".into(),
                style: TextStyle::default(),
                color: Color::rgb(1, 2, 3),
            },
            Primitive::Shadow {
                rect,
                radius: 1.0,
                color: Color::rgb(1, 2, 3),
                blur: 2.0,
                spread: 1.0,
                offset: Point { x: 1.0, y: 1.0 },
                inset: false,
            },
            Primitive::PopClip,
        ],
        3,
        Vec::new(),
        None,
    );
    let translated: Vec<Primitive> = chunk
        .primitives
        .iter()
        .map(|primitive| primitive.translated(by))
        .collect();
    chunk.carry(by);
    let mut appended = Vec::new();
    chunk.append_to(&mut appended);
    assert_eq!(appended, translated);
    // Over a scene that holds other primitives, and past its end.
    let mut scene = alloc::vec![Primitive::PopClip; 4];
    let mut at = 0;
    chunk.place(&mut scene, &mut at, 2);
    assert_eq!((at, &scene), (6, &translated));
}

// What a scroll moves is inside what the scroller damaged just before, and
// is not handed on to be found so: the regions are what adding it gives.
#[test]
fn damage_inside_the_region_damaged_last_is_what_adding_it_gives() {
    let rects = [
        (0.0, 0.0, 300.0, 200.0),
        // Inside it, the same as it, and along its far edges.
        (10.0, 20.0, 50.0, 30.0),
        (0.0, 0.0, 300.0, 200.0),
        (250.0, 150.0, 50.0, 50.0),
        // Apart from it, then inside the one that is no longer last.
        (600.0, 0.0, 40.0, 40.0),
        (10.0, 20.0, 50.0, 30.0),
        // Inside the last, over its edge, and with no area.
        (605.0, 5.0, 10.0, 10.0),
        (630.0, 30.0, 20.0, 20.0),
        (610.0, 10.0, 0.0, 10.0),
    ];
    let mut context = Context::new();
    context.paint.pending_damage.clear();
    let mut plain = Vec::new();
    for (x, y, width, height) in rects {
        let rect = Rect {
            x,
            y,
            width,
            height,
        };
        context.add_damage(rect);
        glassmere_scene::add_damage(&mut plain, rect);
        assert_eq!(context.paint.pending_damage, plain, "{rect:?}");
    }
    assert_eq!(plain.len(), 2);
}
