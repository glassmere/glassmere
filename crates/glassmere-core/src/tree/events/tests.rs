//! Unit tests for the parent module, kept in their own file so the module itself stays short.

use super::*;
use crate::{Align, ComboBox, Direction, Modifiers, Tab};
use crate::{
    Button, DialogOptions, DockFloat, DockLayout, DockNode, DockOptions, DockPanel, DockTabs,
    Label, Length, MenuItem, MonospaceMeasurer, PopoverOptions, Style, Toast, Ui,
};
use alloc::collections::BTreeSet;
use glassmere_scene::Size;

const WINDOW: Size = Size::new(320.0, 260.0);

fn sized(width: f32, height: f32) -> Style {
    Style::default()
        .width(Length::Px(width))
        .height(Length::Px(height))
}

fn button(ui: &mut Ui<'_>, key: &'static str, style: Style, enabled: bool) {
    ui.keyed(key, |ui| {
        ui.button(Button::new(key).enabled(enabled).style(style))
    });
}

/// Overlapping siblings, nested scroll views, two popovers (one over the
/// anchor of the next), a context menu, a floating dock group and, when
/// asked, a modal dialog or a dialog that is not modal.
fn page(ui: &mut Ui<'_>, dialog: Dialog) {
    ui.keyed("page", |ui| {
        ui.column(Style::default().gap(0.0), |ui| {
            ui.keyed("row", |ui| {
                ui.row(Style::default().gap(0.0), |ui| {
                    button(ui, "a", sized(80.0, 40.0), true);
                    button(ui, "b", sized(80.0, 40.0).offset(-30.0, 0.0), true);
                    button(ui, "c", sized(80.0, 40.0).offset(-40.0, 10.0), false);
                });
            });
            ui.keyed("outer", |ui| {
                ui.scroll(sized(260.0, 120.0), |ui| {
                    ui.keyed("inner", |ui| {
                        ui.scroll(sized(200.0, 70.0), |ui| {
                            for key in ["i1", "i2", "i3", "i4"] {
                                button(ui, key, sized(180.0, 30.0), true);
                            }
                        });
                    });
                    ui.keyed("label", |ui| {
                        ui.label(Label::new("text").style(sized(90.0, 20.0)));
                    });
                    for key in ["o1", "o2", "o3"] {
                        button(ui, key, sized(240.0, 40.0), true);
                    }
                });
            });
            ui.keyed("menu", |ui| {
                ui.context_menu(
                    &[MenuItem::new("Copy"), MenuItem::new("Paste")],
                    sized(120.0, 40.0),
                    |_: usize| (),
                    |ui| button(ui, "inside", sized(60.0, 20.0), true),
                );
            });
            ui.keyed("anchor", |ui| ui.button("Anchor"));
            ui.keyed("pop", |ui| {
                ui.popover(
                    true,
                    PopoverOptions::default(),
                    |_| (),
                    |ui| {
                        button(ui, "p1", sized(100.0, 30.0), true);
                    },
                );
            });
            ui.keyed("later", |ui| ui.button("Later"));
            ui.keyed("dock", dock_page);
            ui.keyed("pop2", |ui| {
                ui.popover(
                    true,
                    PopoverOptions::default(),
                    |_| (),
                    |ui| {
                        button(ui, "p2", sized(120.0, 50.0), true);
                    },
                );
            });
        });
    });
    ui.dialog(
        "confirm",
        dialog == Dialog::Modal,
        DialogOptions::new("Sure?").modal(true),
        |_| (),
        |ui| button(ui, "yes", sized(60.0, 24.0), true),
    );
    ui.dialog(
        "note",
        dialog == Dialog::Plain,
        DialogOptions::new("Note").modal(false),
        |_| (),
        |ui| button(ui, "ok", sized(50.0, 24.0), true),
    );
}

/// A dock with a main panel and a floating group over it.
fn dock_page(ui: &mut Ui<'_>) {
    let layout = DockLayout {
        root: Some(DockNode::Tabs(DockTabs {
            panels: vec!["main".into()],
            active: 0,
        })),
        floating: vec![DockFloat {
            x: 60.0,
            y: 20.0,
            width: 140.0,
            height: 90.0,
            tabs: DockTabs {
                panels: vec!["tools".into()],
                active: 0,
            },
        }],
        windows: Vec::new(),
    };
    ui.dock(
        &layout,
        &[
            DockPanel::new("main", "Main"),
            DockPanel::new("tools", "Tools"),
        ],
        DockOptions {
            style: sized(260.0, 150.0).offset(0.0, 0.0),
            ..DockOptions::default()
        },
        |_| (),
        |ui, id| ui.label(id),
    );
}

#[derive(Clone, Copy, PartialEq)]
enum Dialog {
    None,
    Modal,
    Plain,
}

/// A flat list of the whole tree, which is searched from the back: the root,
/// then the popovers, then the panels. The popovers open from the page, so a
/// modal dialog lies over them and they stay where they are in the tree.
fn flat(context: &Context) -> Vec<NodeId> {
    let mut order = Vec::new();
    context.order(context.root, &mut order);
    if context.top_modal().is_none() {
        for popover in context.popovers() {
            context.order(popover, &mut order);
        }
    }
    for panel in context.popup_panels() {
        context.order(panel, &mut order);
    }
    order
}

/// Whether `node` stands over what lies under it: a popup, a popover, a
/// floating group, a toast, the scrim of a modal dialog or the panel of one.
fn covering(context: &Context, node: &Node) -> bool {
    let dialog_surface = match node.kind {
        Kind::Dialog => matches!(node.control, Control::Dialog { modal: true, .. }),
        Kind::Container => node
            .parent
            .is_some_and(|parent| context.nodes[&parent].kind == Kind::Dialog),
        _ => false,
    };
    dialog_surface
        || matches!(
            node.kind,
            Kind::Popup | Kind::Popover | Kind::DockFloat | Kind::Toast
        )
}

/// The node a point is over, found the way a flat list of the whole tree
/// is searched from the back.
fn reference(context: &Context, position: Point) -> Option<NodeId> {
    flat(context).into_iter().rev().find(|id| {
        let node = &context.nodes[id];
        (node.takes_pointer() || covering(context, node)) && node.clip.contains(position)
    })
}

/// The layer a point is in, found the same way: the last node that stands
/// over what lies under it and holds the point, or else the root.
fn layer_reference(context: &Context, position: Point) -> NodeId {
    flat(context)
        .into_iter()
        .rev()
        .find(|id| {
            let node = &context.nodes[id];
            covering(context, node) && node.clip.contains(position)
        })
        .unwrap_or(context.root)
}

/// The innermost node at a point, found the same way. The stack of toasts and
/// a dialog that is not modal are not something to be over.
fn deepest_reference(context: &Context, position: Point) -> Option<NodeId> {
    flat(context).into_iter().rev().find(|id| {
        let node = &context.nodes[id];
        let places =
            node.kind == Kind::Toasts || node.kind == Kind::Dialog && !covering(context, node);
        !places && node.clip.contains(position)
    })
}

fn grid() -> Vec<Point> {
    let mut points = vec![
        Point {
            x: f32::NAN,
            y: 10.0,
        },
        Point {
            x: 10.0,
            y: f32::NAN,
        },
        Point {
            x: f32::INFINITY,
            y: 0.0,
        },
        Point { x: -5.0, y: -5.0 },
        Point { x: 400.0, y: 300.0 },
    ];
    for row in 0..30 {
        for column in 0..38 {
            points.push(Point {
                x: column as f32 * 9.0 - 6.0,
                y: row as f32 * 9.0 - 6.0,
            });
        }
    }
    points
}

/// The grid, and a point just inside each corner and at the middle of
/// every node, so that thin or small nodes are tried too.
fn probes(context: &Context) -> Vec<Point> {
    let mut points = grid();
    for node in context.nodes.values() {
        let rect = node.bounds;
        for (x, y) in [
            (rect.x + 1.0, rect.y + 1.0),
            (rect.x + rect.width - 1.0, rect.y + rect.height - 1.0),
            (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0),
        ] {
            points.push(Point { x, y });
        }
        let clip = node.clip;
        for (x, y) in [
            (clip.x - 0.5, clip.y + clip.height / 2.0),
            (clip.x, clip.y),
            (clip.x + clip.width / 2.0, clip.y - 0.5),
            (clip.x + clip.width / 2.0, clip.y + clip.height + 0.5),
            (clip.x + clip.width + 0.5, clip.y + clip.height / 2.0),
            (clip.x + clip.width - 0.25, clip.y + clip.height - 0.25),
        ] {
            points.push(Point { x, y });
        }
    }
    points
}

/// Hit tests the probes and finds their layers and innermost nodes against the
/// flat search, and returns how many different nodes were found and whether
/// one of each of `kinds` was.
fn agrees(context: &Context, kinds: &[Kind]) -> usize {
    let mut found = BTreeSet::new();
    for position in probes(context) {
        let hit = context.hit_test(position);
        assert_eq!(hit, reference(context, position), "at {position:?}");
        assert_eq!(
            context.layer_at(position),
            layer_reference(context, position),
            "layer at {position:?}"
        );
        assert_eq!(
            context.deepest_at(position),
            deepest_reference(context, position),
            "innermost at {position:?}"
        );
        found.insert(hit.map(|id| id.0));
    }
    for kind in kinds {
        assert!(
            found
                .iter()
                .flatten()
                .any(|id| context.nodes[&NodeId(*id)].kind == *kind),
            "no point is over a {kind:?}"
        );
    }
    found.len()
}

fn run(context: &mut Context, dialog: Dialog) {
    context.run(WINDOW, &mut MonospaceMeasurer, |ui| page(ui, dialog));
}

#[test]
fn hit_test_finds_what_a_search_of_the_flattened_tree_finds() {
    let mut context = Context::new();
    run(&mut context, Dialog::None);
    let inner = context.find(&["page", "outer", "inner"]).unwrap();
    let outer = context.find(&["page", "outer"]).unwrap();
    context.set_scroll(inner, 25.0);
    context.set_scroll(outer, 40.0);
    run(&mut context, Dialog::None);
    context.push_toast(Toast::new("Saved"));
    run(&mut context, Dialog::None);
    // Open a menu over the page, so that its panel is searched first.
    let menu = context.find(&["page", "menu"]).unwrap();
    let area = context.nodes[&menu].bounds;
    // Not by a right-click: the popovers lie over the whole of the area.
    context.open_popup_at(
        menu,
        Some(Point {
            x: area.x + 10.0,
            y: area.y + 10.0,
        }),
    );
    run(&mut context, Dialog::None);
    assert!(!context.popup_panels().is_empty());
    assert_eq!(context.popovers().len(), 2);
    assert!(agrees(&context, &[Kind::DockFloat, Kind::Toast]) > 12);
    // A modal dialog stands over all of it.
    run(&mut context, Dialog::Modal);
    assert!(agrees(&context, &[Kind::Dialog, Kind::Container]) > 3);
    // A dialog that is not modal leaves the page under it to the pointer.
    run(&mut context, Dialog::Plain);
    assert!(agrees(&context, &[Kind::DockFloat, Kind::Container]) > 12);
}

fn press(context: &mut Context, position: Point) {
    context.event(Event::pointer_moved(position));
    context.event(Event::pointer_down());
    context.event(Event::pointer_up());
}

fn center(context: &Context, path: &[&str]) -> Point {
    let bounds = context.nodes[&context.find(path).unwrap()].bounds;
    Point {
        x: bounds.x + bounds.width / 2.0,
        y: bounds.y + bounds.height / 2.0,
    }
}

/// The nodes of `kind` the tree holds.
fn counted(context: &Context, kind: Kind) -> usize {
    context
        .nodes
        .values()
        .filter(|node| node.kind == kind)
        .count()
}

/// Scroll views of 80 rows, one of them with a scroll view among its
/// rows and one with its content wider than the view.
fn lists(ui: &mut Ui<'_>, rtl: bool) {
    let direction = if rtl { Direction::Rtl } else { Direction::Ltr };
    ui.keyed("lists", |ui| {
        ui.row(sized(320.0, 260.0).direction(direction), |ui| {
            ui.keyed("long", |ui| {
                ui.scroll(sized(150.0, 240.0), |ui| {
                    for row in 0..80 {
                        ui.keyed(format!("r{row}"), |ui| {
                            ui.row(sized(130.0, 24.0), |ui| {
                                button(ui, "a", sized(40.0, 20.0), true);
                                button(ui, "b", sized(60.0, 20.0), row % 3 != 0);
                            });
                        });
                    }
                });
            });
            ui.keyed("nested", |ui| {
                ui.scroll(sized(150.0, 160.0), |ui| {
                    button(ui, "first", sized(120.0, 30.0), true);
                    ui.keyed("inner", |ui| {
                        ui.scroll(sized(120.0, 60.0), |ui| {
                            for row in 0..10 {
                                ui.keyed(format!("r{row}"), |ui| {
                                    ui.button(Button::new("in").style(sized(300.0, 20.0)))
                                });
                            }
                        });
                    });
                    for row in 0..12 {
                        ui.keyed(format!("r{row}"), |ui| {
                            ui.button(Button::new("out").style(sized(260.0, 24.0)))
                        });
                    }
                });
            });
        });
    });
}

#[test]
fn hit_test_of_scrolled_lists_finds_what_a_search_of_the_flattened_tree_finds() {
    for rtl in [false, true] {
        let mut context = Context::new();
        let declare = |context: &mut Context| {
            context.run(WINDOW, &mut MonospaceMeasurer, |ui| lists(ui, rtl));
        };
        declare(&mut context);
        assert!(context.can_prune_at());
        let long = context.find(&["lists", "long"]).unwrap();
        let nested = context.find(&["lists", "nested"]).unwrap();
        let inner = context.find(&["lists", "nested", "inner"]).unwrap();
        let maximum = context.nodes[&long].scroll.maximum;
        assert!(maximum > 1000.0);
        let mut found = 0;
        for offset in [0.0, 13.0, maximum / 2.0, maximum - 5.0, maximum] {
            context.set_scroll(long, offset);
            context.set_scroll(nested, offset / 40.0);
            context.set_scroll(inner, offset / 100.0);
            context.set_scroll_x(inner, offset / 20.0);
            context.set_scroll_x(nested, offset / 30.0);
            declare(&mut context);
            found = found.max(agrees(&context, &[Kind::Button]));
        }
        assert!(found > 8);
    }
}

/// A row that lines its children up by baseline, with children whose
/// text is of different sizes, in a scroll view and in another such row.
fn baselines(ui: &mut Ui<'_>) {
    let row = |ui: &mut Ui<'_>, height: f32, content: &dyn Fn(&mut Ui<'_>)| {
        ui.row(
            sized(300.0, height).align_items(Align::Baseline).gap(4.0),
            |ui| content(ui),
        );
    };
    ui.keyed("baselines", |ui| {
        ui.scroll(sized(320.0, 100.0), |ui| {
            ui.keyed("outer", |ui| {
                row(ui, 20.0, &|ui| {
                    ui.keyed("small", |ui| {
                        ui.button(Button::new("small").style(Style::default().font_size(10.0)))
                    });
                    ui.keyed("large", |ui| {
                        ui.button(Button::new("large").style(Style::default().font_size(28.0)))
                    });
                    ui.keyed("nested", |ui| {
                        row(ui, 24.0, &|ui| {
                            ui.keyed("tiny", |ui| {
                                ui.button(
                                    Button::new("tiny").style(Style::default().font_size(8.0)),
                                )
                            });
                            ui.keyed("big", |ui| {
                                ui.button(
                                    Button::new("big").style(Style::default().font_size(22.0)),
                                )
                            });
                        });
                    });
                });
            });
            for key in ["after", "later", "last"] {
                button(ui, key, sized(200.0, 40.0), true);
            }
        });
    });
}

#[test]
fn hit_test_finds_a_child_a_baseline_shift_moved_below_its_parent() {
    let mut context = Context::new();
    context.run(WINDOW, &mut MonospaceMeasurer, baselines);
    assert!(context.can_prune_at());
    let row = context.find(&["baselines", "outer"]).unwrap();
    for path in [
        &["baselines", "outer", "small"][..],
        &["baselines", "outer", "nested", "tiny"][..],
    ] {
        let child = context.find(path).unwrap();
        let parent = context.nodes[&context.nodes[&child].parent.unwrap()].bounds;
        assert!(
            context.nodes[&child].bounds.y > parent.y + 0.01,
            "{path:?} moves down"
        );
    }
    // A point under the row's clip and over the moved child.
    let small = context.find(&["baselines", "outer", "small"]).unwrap();
    let (row_clip, clip) = (context.nodes[&row].clip, context.nodes[&small].clip);
    assert!(clip.y + clip.height > row_clip.y + row_clip.height);
    let below = Point {
        x: clip.x + 1.0,
        y: row_clip.y + row_clip.height + 0.5,
    };
    assert_eq!(context.hit_test(below), Some(small));
    let outer = context.find(&["baselines"]).unwrap();
    let mut found = 0;
    for offset in [0.0, 7.0, 31.0] {
        context.set_scroll(outer, offset);
        context.run(WINDOW, &mut MonospaceMeasurer, baselines);
        found = found.max(agrees(&context, &[Kind::Button]));
    }
    assert!(found > 3);
}

/// Tabs that do not fit, with a scroll button on one side or both.
fn strip(ui: &mut Ui<'_>, rtl: bool) {
    let direction = if rtl { Direction::Rtl } else { Direction::Ltr };
    let tabs: Vec<Tab> = (0..14)
        .map(|n| Tab::new(format!("Tab number {n}")))
        .collect();
    ui.keyed("strip", |ui| {
        ui.column(sized(280.0, 140.0).direction(direction), |ui| {
            ui.tabs(
                3,
                &tabs,
                |_: usize| (),
                |ui, index| {
                    ui.label(format!("Panel {index}"));
                },
            );
        });
    });
}

#[test]
fn hit_test_of_overflowing_tab_strips_finds_what_a_search_of_the_flattened_tree_finds() {
    for rtl in [false, true] {
        let mut context = Context::new();
        let declare = |context: &mut Context| {
            context.run(WINDOW, &mut MonospaceMeasurer, |ui| strip(ui, rtl));
        };
        declare(&mut context);
        assert!(context.can_prune_at());
        let list = context
            .nodes
            .iter()
            .find(|(_, node)| node.kind == Kind::TabList)
            .map(|(id, _)| *id)
            .unwrap();
        let maximum = context.nodes[&list].scroll.maximum_x;
        assert!(maximum > 100.0);
        let mut hidden = BTreeSet::new();
        for offset in [0.0, 40.0, maximum / 2.0, maximum] {
            context.set_scroll_x(list, offset);
            declare(&mut context);
            for node in context.nodes.values() {
                if matches!(node.control, Control::StripScroll { .. }) {
                    hidden.insert(node.clip.width == 0.0);
                }
            }
            agrees(&context, &[Kind::Tab]);
        }
        assert_eq!(hidden.len(), 2, "scroll buttons both shown and hidden");
    }
}

/// What `scroll_at_pointer` does, worked out from a flat list: the
/// innermost scrollable node under the pointer that can move by `delta`.
fn scrolled_by(context: &Context, pointer: Point, delta: f32) -> Option<NodeId> {
    let mut order = Vec::new();
    context.order(context.root, &mut order);
    order.into_iter().rev().find(|id| {
        let node = &context.nodes[id];
        matches!(
            node.kind,
            Kind::Scroll | Kind::Popup | Kind::Collection | Kind::TextArea | Kind::RichEditor
        ) && node.clip.contains(pointer)
            && (node.scroll.offset + delta).clamp(0.0, node.scroll.maximum) != node.scroll.offset
    })
}

/// Turns the wheel over `position` and checks that the node `scrolled_by`
/// names is the one that moved, and the only one.
fn wheel_agrees(context: &mut Context, position: Point, delta: f32) -> Option<NodeId> {
    context.event(Event::pointer_moved(position));
    let expected = scrolled_by(context, position, delta);
    let before: Vec<_> = context
        .nodes
        .iter()
        .map(|(id, node)| (*id, node.scroll.offset))
        .collect();
    let changed = context.scroll_at_pointer(delta);
    assert_eq!(changed, expected.is_some(), "at {position:?}");
    for (id, offset) in before {
        let now = context.nodes[&id].scroll.offset;
        assert_eq!(now != offset, expected == Some(id), "at {position:?}");
    }
    expected
}

#[test]
fn the_wheel_moves_the_innermost_view_a_search_of_the_flattened_tree_finds() {
    let mut context = Context::new();
    context.run(WINDOW, &mut MonospaceMeasurer, |ui| lists(ui, false));
    assert!(context.can_prune_at());
    let mut moved = BTreeSet::new();
    for (step, position) in grid().into_iter().enumerate() {
        let delta = if step % 5 == 4 { -30.0 } else { 25.0 };
        moved.extend(wheel_agrees(&mut context, position, delta).map(|id| id.0));
    }
    assert!(moved.len() >= 3);
}

/// A popover opened by a button in a list, with a list of its own.
fn popover_in_list(ui: &mut Ui<'_>) {
    ui.keyed("list", |ui| {
        ui.scroll(sized(300.0, 100.0), |ui| {
            ui.keyed("anchor", |ui| {
                ui.button(Button::new("Anchor").style(sized(100.0, 30.0)))
            });
            ui.keyed("popover", |ui| {
                ui.popover(
                    true,
                    PopoverOptions::default(),
                    |_| (),
                    |ui| {
                        ui.keyed("inner", |ui| {
                            ui.scroll(sized(100.0, 60.0), |ui| {
                                for row in 0..8 {
                                    ui.keyed(format!("r{row}"), |ui| {
                                        ui.button(Button::new("row").style(sized(80.0, 24.0)))
                                    });
                                }
                            });
                        });
                    },
                );
            });
            for key in ["a", "b", "c", "d", "e", "f"] {
                button(ui, key, sized(200.0, 40.0), true);
            }
        });
    });
}

#[test]
fn hit_test_and_wheel_reach_a_popover_whose_anchor_is_scrolled_out_of_view() {
    let mut context = Context::new();
    context.run(WINDOW, &mut MonospaceMeasurer, popover_in_list);
    assert_eq!(context.census.popover_count, 1);
    assert!(!context.can_prune_at());
    let list = context.find(&["list"]).unwrap();
    let anchor = context.find(&["list", "anchor"]).unwrap();
    let inner = context
        .find(&["list", "anchor", "popover", "inner"])
        .unwrap();
    let mut apart = 0;
    for offset in [0.0, 12.0, 30.0, 33.0, 40.0, 60.0, 120.0] {
        context.set_scroll(list, offset);
        context.run(WINDOW, &mut MonospaceMeasurer, popover_in_list);
        agrees(&context, &[]);
        let clip = context.nodes[&inner].clip;
        if context.nodes[&anchor].clip.height == 0.0 && clip.height > 0.0 {
            let middle = Point {
                x: clip.x + clip.width / 2.0,
                y: clip.y + clip.height / 2.0,
            };
            assert_eq!(wheel_agrees(&mut context, middle, 10.0), Some(inner));
            apart += 1;
        }
    }
    assert!(apart > 0, "the popover shows with its anchor out of view");
}

/// A popover opened by a button in a list, with tabs that do not fit.
fn strip_in_popover(ui: &mut Ui<'_>) {
    ui.keyed("list", |ui| {
        ui.scroll(sized(300.0, 100.0), |ui| {
            ui.keyed("anchor", |ui| {
                ui.button(Button::new("Anchor").style(sized(100.0, 30.0)))
            });
            ui.keyed("popover", |ui| {
                ui.popover(
                    true,
                    PopoverOptions::default(),
                    |_| (),
                    |ui| {
                        let tabs: Vec<Tab> = (0..14)
                            .map(|n| Tab::new(format!("Tab number {n}")))
                            .collect();
                        ui.column(sized(200.0, 60.0), |ui| {
                            ui.tabs(3, &tabs, |_: usize| (), |_, _| ());
                        });
                    },
                );
            });
            for key in ["a", "b", "c", "d", "e", "f"] {
                button(ui, key, sized(200.0, 40.0), true);
            }
        });
    });
}

#[test]
fn the_wheel_moves_a_tab_strip_in_a_popover_whose_anchor_is_scrolled_out_of_view() {
    let mut context = Context::new();
    context.run(WINDOW, &mut MonospaceMeasurer, strip_in_popover);
    assert_eq!(context.census.popover_count, 1);
    assert!(!context.can_prune_at());
    let list = context.find(&["list"]).unwrap();
    let anchor = context.find(&["list", "anchor"]).unwrap();
    let strip = context
        .nodes
        .iter()
        .find(|(_, node)| node.kind == Kind::TabList)
        .map(|(id, _)| *id)
        .unwrap();
    let mut apart = 0;
    for offset in [0.0, 12.0, 30.0, 33.0, 40.0, 60.0, 120.0] {
        context.set_scroll(list, offset);
        context.run(WINDOW, &mut MonospaceMeasurer, strip_in_popover);
        let clip = context.nodes[&strip].clip;
        if context.nodes[&anchor].clip.height == 0.0 && clip.height > 0.0 {
            let position = Point {
                x: clip.x + clip.width / 2.0,
                y: clip.y + clip.height / 2.0,
            };
            context.event(Event::pointer_moved(position));
            let before = context.nodes[&strip].scroll.offset_x;
            assert!(context.scroll_strip_at_pointer(20.0), "at {position:?}");
            assert_ne!(context.nodes[&strip].scroll.offset_x, before);
            apart += 1;
        }
    }
    assert!(apart > 0, "the strip shows with its anchor out of view");
}

/// Fails to measure wrapped text that reads "BOOM" while armed.
struct Failing {
    armed: bool,
}

impl crate::TextMeasurer for Failing {
    fn measure_styled(&mut self, text: &str, style: &crate::TextStyle, width: Option<f32>) -> Size {
        assert!(!(self.armed && text == "BOOM" && width.is_some()), "boom");
        MonospaceMeasurer.measure_styled(text, style, width)
    }

    fn geometry(
        &mut self,
        text: &str,
        style: &crate::TextStyle,
        width: Option<f32>,
    ) -> glassmere_scene::TextGeometry {
        MonospaceMeasurer.geometry(text, style, width)
    }
}

#[test]
fn hit_test_after_a_frame_unwound_between_reconcile_and_layout_finds_what_it_found() {
    let group = |panel: &str| {
        DockNode::Tabs(DockTabs {
            panels: vec![panel.into()],
            active: 0,
        })
    };
    let split = |first: DockNode, second: DockNode| DockNode::Split {
        axis: crate::Axis::Horizontal,
        fraction: 0.5,
        first: Box::new(first),
        second: Box::new(second),
    };
    let declare = |context: &mut Context, measurer: &mut Failing, root, wrapped: bool| {
        let layout = DockLayout {
            root: Some(root),
            floating: Vec::new(),
            windows: Vec::new(),
        };
        context.run(WINDOW, measurer, |ui| {
            ui.dock(
                &layout,
                &[
                    DockPanel::new("main", "Main"),
                    DockPanel::new("tools", "Tools"),
                ],
                DockOptions {
                    style: sized(300.0, 200.0),
                    ..DockOptions::default()
                },
                |_| (),
                |ui, id| {
                    ui.keyed(id, |ui| {
                        ui.column(Style::default(), |ui| {
                            button(ui, "b", sized(60.0, 24.0), true);
                            if wrapped {
                                ui.keyed("t", |ui| {
                                    ui.label(
                                        Label::new("BOOM")
                                            .style(Style::default().wrap(crate::TextWrap::Word)),
                                    );
                                });
                            }
                        });
                    });
                },
            );
        });
    };
    let mut context = Context::new();
    let mut measurer = Failing { armed: false };
    declare(
        &mut context,
        &mut measurer,
        split(group("main"), group("tools")),
        false,
    );
    assert!(context.can_prune_at());
    let found = |context: &Context| {
        grid()
            .into_iter()
            .map(|position| context.hit_test(position))
            .collect::<Vec<_>>()
    };
    let before = found(&context);
    assert!(before.iter().flatten().count() > 20);
    // The panels swap sides, and the frame unwinds in layout, after
    // reconcile gave them their new parents.
    measurer.armed = true;
    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        declare(
            &mut context,
            &mut measurer,
            split(group("tools"), group("main")),
            true,
        );
    }));
    measurer.armed = false;
    assert!(unwound.is_err());
    assert!(!context.can_prune_at());
    assert_eq!(found(&context), before);
    agrees(&context, &[Kind::Button]);
    // A frame that completes sets the clips right again.
    declare(
        &mut context,
        &mut measurer,
        split(group("tools"), group("main")),
        true,
    );
    assert!(context.can_prune_at());
    agrees(&context, &[Kind::Button]);
}

#[test]
fn the_wheel_moves_the_tab_strip_a_search_of_the_flattened_tree_finds() {
    let mut context = Context::new();
    context.run(WINDOW, &mut MonospaceMeasurer, |ui| strip(ui, false));
    assert!(context.can_prune_at());
    let mut moved = 0;
    for (step, position) in grid().into_iter().enumerate() {
        let delta = if step % 4 == 3 { -30.0 } else { 20.0 };
        context.event(Event::pointer_moved(position));
        let mut order = Vec::new();
        context.order(context.root, &mut order);
        let expected = order.into_iter().rev().find(|id| {
            let node = &context.nodes[id];
            node.kind == Kind::TabList
                && node.scroll.maximum_x > 0.0
                && node.clip.contains(position)
        });
        let before = expected.map(|id| context.nodes[&id].scroll.offset_x);
        let changed = context.scroll_strip_at_pointer(delta);
        let moves = before.is_some_and(|offset| {
            let maximum = context.nodes[&expected.unwrap()].scroll.maximum_x;
            (offset + delta).clamp(0.0, maximum) != offset
        });
        assert_eq!(changed, moves, "at {position:?}");
        moved += usize::from(changed);
    }
    assert!(moved > 3);
}

/// A list that holds two combo boxes and a menu, so that a popup can be
/// opened over a view that has scrolled it out of sight.
fn pickers(ui: &mut Ui<'_>) {
    ui.keyed("pickers", |ui| {
        ui.scroll(sized(300.0, 100.0), |ui| {
            ui.keyed("combo", |ui| {
                ui.combo_box(
                    ComboBox::new("Theme"),
                    1,
                    &["Light", "Dark", "Sepia"],
                    |_| (),
                )
            });
            ui.keyed("size", |ui| {
                ui.combo_box(ComboBox::new("Size"), 0, &["Small", "Large"], |_| ())
            });
            for key in ["a", "b", "c", "d", "e", "f"] {
                button(ui, key, sized(200.0, 40.0), true);
            }
        });
    });
}

#[test]
fn hit_test_finds_the_rows_of_a_popup_whose_owner_is_scrolled_out_of_view() {
    let mut context = Context::new();
    context.run(WINDOW, &mut MonospaceMeasurer, pickers);
    assert!(context.can_prune_at());
    let owner = center(&context, &["pickers", "combo"]);
    press(&mut context, owner);
    context.run(WINDOW, &mut MonospaceMeasurer, pickers);
    assert_eq!(counted(&context, Kind::Popup), 1);
    assert_eq!(context.census.popup_count, 1);
    assert!(!context.can_prune_at());
    let view = context.find(&["pickers"]).unwrap();
    let maximum = context.nodes[&view].scroll.maximum;
    let combo = context.find(&["pickers", "combo"]).unwrap();
    let mut apart = 0;
    for offset in [0.0, 20.0, 46.0, 60.0, 90.0, maximum] {
        context.set_scroll(view, offset);
        context.run(WINDOW, &mut MonospaceMeasurer, pickers);
        assert_eq!(context.census.popup_count, 1, "the popup stays open");
        agrees(&context, &[]);
        // The popup is over the window, whatever the view clips of its owner.
        let popup = context.popup_panels()[0];
        let rows = context.nodes[&popup].children.clone();
        for row in rows {
            let clip = context.nodes[&row].clip;
            if clip.width > 0.0 && clip.height > 0.0 && context.nodes[&combo].clip.height == 0.0 {
                let middle = Point {
                    x: clip.x + clip.width / 2.0,
                    y: clip.y + clip.height / 2.0,
                };
                let hit = context.hit_test(middle).unwrap();
                assert!(context.path_to(hit).contains(&popup));
                apart += 1;
            }
        }
    }
    assert!(apart > 0, "a popup row shows with its owner out of view");
}

#[test]
fn hit_test_finds_a_popup_the_context_closed_before_the_next_declaration() {
    let mut context = Context::new();
    context.run(WINDOW, &mut MonospaceMeasurer, pickers);
    let owner = center(&context, &["pickers", "size"]);
    press(&mut context, owner);
    context.run(WINDOW, &mut MonospaceMeasurer, pickers);
    assert_eq!(context.census.popup_count, 1);
    agrees(&context, &[]);
    context.event(Event::KeyDown {
        key: Key::Escape,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    // The popup is closed, but its node stays until the next declaration.
    assert!(context.popup_panels().is_empty());
    assert_eq!(counted(&context, Kind::Popup), 1);
    assert!(!context.can_prune_at());
    agrees(&context, &[]);
    context.run(WINDOW, &mut MonospaceMeasurer, pickers);
    assert_eq!(counted(&context, Kind::Popup), 0);
    assert!(context.can_prune_at());
    agrees(&context, &[Kind::ComboBox]);
}

#[test]
fn the_popup_and_popover_counts_follow_the_nodes_that_come_and_go() {
    let recount = |context: &Context| {
        assert_eq!(context.census.popup_count, counted(context, Kind::Popup));
        assert_eq!(
            context.census.popover_count,
            counted(context, Kind::Popover)
        );
        (context.census.popup_count, context.census.popover_count)
    };
    let page = |ui: &mut Ui<'_>, popover: bool| {
        pickers(ui);
        ui.keyed("popover", |ui| {
            ui.popover(
                popover,
                PopoverOptions::default(),
                |_| (),
                |ui| button(ui, "p", sized(60.0, 20.0), true),
            );
        });
    };
    let mut context = Context::new();
    context.run(WINDOW, &mut MonospaceMeasurer, |ui| page(ui, false));
    assert_eq!(recount(&context), (0, 0));
    let combo = center(&context, &["pickers", "combo"]);
    press(&mut context, combo);
    context.run(WINDOW, &mut MonospaceMeasurer, |ui| page(ui, false));
    assert_eq!(recount(&context), (1, 0));
    // A popup and a popover at once.
    context.run(WINDOW, &mut MonospaceMeasurer, |ui| page(ui, true));
    assert_eq!(recount(&context), (1, 1));
    // The combo box closes, then the other one opens in its place.
    context.event(Event::KeyDown {
        key: Key::Escape,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    context.run(WINDOW, &mut MonospaceMeasurer, |ui| page(ui, true));
    assert_eq!(recount(&context), (0, 1));
    let size = center(&context, &["pickers", "size"]);
    press(&mut context, size);
    context.run(WINDOW, &mut MonospaceMeasurer, |ui| page(ui, false));
    assert_eq!(recount(&context), (1, 0));
    // The whole list goes away with its popup.
    context.run(WINDOW, &mut MonospaceMeasurer, |ui| {
        ui.keyed("popover", |ui| ui.label("none"));
    });
    assert_eq!(recount(&context), (0, 0));
}

#[test]
fn the_layer_count_follows_the_nodes_that_come_and_go() {
    let recount = |context: &Context| {
        let held: usize = [Kind::DockFloat, Kind::Toast, Kind::Dialog]
            .into_iter()
            .map(|kind| counted(context, kind))
            .sum();
        assert_eq!(context.census.layer_count, held);
        held
    };
    // A layer on its own: with no popup or popover to make a search go on,
    // only the count says that something lies over the root.
    let alone = |context: &Context, kinds: &[Kind]| {
        assert_eq!(context.census.popup_count + context.census.popover_count, 0);
        assert_eq!(recount(context), 1);
        agrees(context, kinds);
    };
    let bare = |context: &mut Context| {
        context.run(WINDOW, &mut MonospaceMeasurer, |ui| ui.label("none"));
    };
    let mut context = Context::new();
    bare(&mut context);
    assert_eq!(recount(&context), 0);
    assert_eq!(context.layer_at(Point { x: 10.0, y: 10.0 }), context.root);
    context.run(WINDOW, &mut MonospaceMeasurer, dock_page);
    alone(&context, &[Kind::DockFloat]);
    let toast = context.push_toast(Toast::new("Saved"));
    bare(&mut context);
    alone(&context, &[Kind::Toast]);
    context.dismiss_toast(toast);
    context.run(WINDOW, &mut MonospaceMeasurer, |ui| {
        ui.dialog(
            "confirm",
            true,
            DialogOptions::new("Sure?").modal(true),
            |_| (),
            |ui| button(ui, "yes", sized(60.0, 24.0), true),
        );
    });
    alone(&context, &[Kind::Dialog, Kind::Container]);
    // All of them at once, with popovers too, and then none.
    let toast = context.push_toast(Toast::new("Saved"));
    run(&mut context, Dialog::Modal);
    assert!(recount(&context) > 2);
    context.dismiss_toast(toast);
    bare(&mut context);
    assert_eq!(recount(&context), 0);
}

#[test]
fn the_tab_strip_count_follows_the_nodes_that_come_and_go() {
    let held = |context: &Context| {
        let held = counted(context, Kind::TabList);
        assert_eq!(context.census.tab_list_count, held);
        held
    };
    let mut context = Context::new();
    context.run(WINDOW, &mut MonospaceMeasurer, |ui| ui.label("none"));
    assert_eq!(held(&context), 0);
    // With no strip in the tree, a wheel finds none to move.
    context.event(Event::pointer_moved(Point { x: 10.0, y: 10.0 }));
    assert!(!context.scroll_strip_at_pointer(20.0));
    // A strip stays one through the frames that reuse it.
    for _ in 0..2 {
        context.run(WINDOW, &mut MonospaceMeasurer, |ui| strip(ui, false));
        assert_eq!(held(&context), 1);
    }
    context.run(WINDOW, &mut MonospaceMeasurer, strip_in_popover);
    assert_eq!(held(&context), 1);
    context.run(WINDOW, &mut MonospaceMeasurer, |ui| {
        strip(ui, true);
        strip_in_popover(ui);
    });
    assert_eq!(held(&context), 2);
    context.run(WINDOW, &mut MonospaceMeasurer, |ui| ui.label("none"));
    assert_eq!(held(&context), 0);
    assert!(!context.scroll_strip_at_pointer(20.0));
}

#[test]
fn hit_test_without_a_frame_or_a_window_or_children_finds_nothing() {
    let mut context = Context::new();
    for position in grid() {
        assert_eq!(context.hit_test(position), reference(&context, position));
        assert_eq!(
            context.hit_test(position),
            None,
            "before a frame, at {position:?}"
        );
    }
    for size in [
        Size::new(0.0, 0.0),
        Size::new(320.0, 0.0),
        Size::new(0.0, 100.0),
    ] {
        context.run(size, &mut MonospaceMeasurer, |ui| {
            ui.scroll(sized(100.0, 100.0), |ui| {
                button(ui, "a", sized(50.0, 20.0), true);
            });
        });
        agrees(&context, &[]);
        for position in probes(&context) {
            assert_eq!(
                context.hit_test(position),
                None,
                "{size:?}, at {position:?}"
            );
        }
    }
    context.run(WINDOW, &mut MonospaceMeasurer, |_| ());
    agrees(&context, &[]);
    for position in probes(&context) {
        assert_eq!(
            context.hit_test(position),
            None,
            "no children, at {position:?}"
        );
    }
    assert!(context.can_prune_at());
}

#[test]
fn hit_test_follows_a_dock_whose_panels_move_and_hide() {
    let tabs = |panels: &[&str], active: usize| {
        DockNode::Tabs(DockTabs {
            panels: panels.iter().map(|id| (*id).into()).collect(),
            active,
        })
    };
    let declare = |context: &mut Context, root: DockNode| {
        let layout = DockLayout {
            root: Some(root),
            floating: Vec::new(),
            windows: Vec::new(),
        };
        context.run(WINDOW, &mut MonospaceMeasurer, |ui| {
            ui.dock(
                &layout,
                &[
                    DockPanel::new("main", "Main"),
                    DockPanel::new("tools", "Tools"),
                    DockPanel::new("log", "Log"),
                ],
                DockOptions {
                    style: sized(300.0, 200.0),
                    ..DockOptions::default()
                },
                |_| (),
                |ui, id| {
                    ui.keyed(id, |ui| {
                        ui.scroll(sized(120.0, 80.0), |ui| {
                            for row in 0..8 {
                                ui.keyed(format!("r{row}"), |ui| {
                                    ui.button(Button::new("row").style(sized(100.0, 24.0)))
                                });
                            }
                        });
                    });
                },
            );
        });
    };
    let mut context = Context::new();
    let split = |first: DockNode, second: DockNode| DockNode::Split {
        axis: crate::Axis::Horizontal,
        fraction: 0.5,
        first: Box::new(first),
        second: Box::new(second),
    };
    for root in [
        tabs(&["main", "tools", "log"], 0),
        tabs(&["main", "tools", "log"], 2),
        split(tabs(&["main"], 0), tabs(&["tools", "log"], 0)),
        split(tabs(&["tools"], 0), tabs(&["log", "main"], 1)),
        tabs(&["main", "tools", "log"], 1),
        tabs(&["main", "tools", "log"], 0),
    ] {
        declare(&mut context, root);
        agrees(&context, &[Kind::Button]);
    }
}

/// How many nodes of each kind the editors' counters should hold.
#[cfg(feature = "std")]
fn recounted(context: &Context) -> (usize, usize) {
    let count = |kind| {
        context
            .nodes
            .values()
            .filter(|node| node.kind == kind)
            .count()
    };
    (count(Kind::TextArea), count(Kind::RichEditor))
}

#[test]
#[cfg(feature = "std")]
fn the_editor_counters_follow_the_nodes_that_come_and_go() {
    use crate::{CodeEditorOptions, RichDocument, RichEditorOptions, TextDocument};
    let text = TextDocument::from_text("one\ntwo");
    let notes = RichDocument::new();
    // Which of two text areas and one rich editor are declared, and
    // whether a label stands in the first one's place.
    let declare = |context: &mut Context, first: bool, second: bool, rich: bool, label: bool| {
        context.run(WINDOW, &mut MonospaceMeasurer, |ui| {
            if label {
                ui.keyed("first", |ui| ui.label("first"));
            }
            if first {
                ui.keyed("first", |ui| {
                    ui.text_area(&text, CodeEditorOptions::default(), |_| ());
                });
            }
            if second {
                ui.keyed("second", |ui| {
                    ui.code_editor(&text, CodeEditorOptions::default(), |_| ());
                });
            }
            if rich {
                ui.keyed("rich", |ui| {
                    ui.rich_editor(&notes, RichEditorOptions::default(), |_| ());
                });
            }
        });
        (
            context.census.text_area_count,
            context.census.rich_editor_count,
        )
    };
    let mut context = Context::new();
    for (first, second, rich, label, expected) in [
        (false, false, false, false, (0, 0)),
        (true, false, false, false, (1, 0)),
        (true, true, true, false, (2, 1)),
        (true, true, true, false, (2, 1)),
        (false, true, true, true, (1, 1)),
        (true, true, false, false, (2, 0)),
        (false, false, true, false, (0, 1)),
        (false, false, false, false, (0, 0)),
    ] {
        let counts = declare(&mut context, first, second, rich, label);
        assert_eq!(counts, expected);
        assert_eq!(counts, recounted(&context));
    }
}

#[test]
fn what_reached_an_area_waits_for_the_next_declaration_only_while_the_area_is_there() {
    let area = |ui: &mut Ui<'_>, key: &'static str| {
        ui.keyed(key, |ui| {
            ui.event_area(
                sized(100.0, 40.0),
                crate::AreaBuilder::new(crate::EventArea::pointer()),
                |_| (),
            );
        });
    };
    let waiting = |context: &Context| {
        let mut ids: Vec<u64> = context
            .dispatch
            .pending_area_events
            .borrow()
            .keys()
            .map(|id| id.0)
            .collect();
        ids.sort_unstable();
        ids
    };
    let mut context = Context::new();
    context.run(WINDOW, &mut MonospaceMeasurer, |ui| {
        area(ui, "gone");
        area(ui, "kept");
    });
    let [gone, kept] = ["gone", "kept"].map(|key| context.find(&[key]).unwrap().0);
    for key in ["gone", "kept"] {
        context.event(Event::pointer_moved(center(&context, &[key])));
    }
    assert_eq!(waiting(&context), [gone, kept]);
    // What reached an area that is gone has nobody to be answered by.
    // Declared as an app declares: `run` keeps nothing for an area.
    context.declare::<()>(
        WINDOW,
        &mut MonospaceMeasurer,
        &mut Vec::new(),
        false,
        |ui| {
            area(ui, "kept");
        },
    );
    assert_eq!(waiting(&context), [kept]);
}
