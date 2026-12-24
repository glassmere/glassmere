//! Unit tests for the parent module, kept in their own file so the module itself stays short.

use super::*;
use crate::collections::FastSet;
use crate::testing_rng::next_random;
use crate::{CustomWidget, Effect, Label, MonospaceMeasurer};
use alloc::vec;
use glassmere_scene::Primitive;

const SIZE: Size = Size::new(400.0, 4000.0);

/// A random number below `below`.
fn below(state: &mut u64, below: usize) -> usize {
    (next_random(state) >> 16) as usize % below
}

/// What a view declares: the key of each child, and whether it is a
/// button and not a label.
type Declared = Vec<(String, bool)>;

fn declare(context: &mut Context, declared: &Declared, style: &Style) -> FrameStats {
    context.run(SIZE, &mut MonospaceMeasurer, |ui| {
        for (key, button) in declared {
            ui.keyed(key.clone(), |ui| {
                if *button {
                    ui.button(key.as_str());
                } else {
                    ui.label(Label::new(key.clone()).style(style.clone()));
                }
            });
        }
    })
}

fn root_children(context: &Context) -> Vec<NodeId> {
    context.nodes[&context.root].children.clone()
}

/// `declared` after a few random edits: children added, dropped, moved
/// and turned from labels into buttons or back.
fn edited(declared: &Declared, state: &mut u64) -> Declared {
    let mut next = declared.clone();
    if below(state, 4) == 0 {
        return next;
    }
    for _ in 0..1 + below(state, 4) {
        match below(state, 7) {
            0 | 1 if next.len() < 40 => {
                let key = format!("k{}", below(state, 60));
                if next.iter().all(|(other, _)| *other != key) {
                    let at = below(state, next.len() + 1);
                    next.insert(at, (key, below(state, 2) == 0));
                }
            }
            2 if !next.is_empty() => {
                let at = below(state, next.len());
                next.remove(at);
            }
            3 if next.len() > 1 => {
                let (one, other) = (below(state, next.len()), below(state, next.len()));
                next.swap(one, other);
            }
            4 if !next.is_empty() => {
                let from = below(state, next.len());
                let child = next.remove(from);
                let to = below(state, next.len() + 1);
                next.insert(to, child);
            }
            5 if !next.is_empty() => {
                let at = below(state, next.len());
                next[at].1 = !next[at].1;
            }
            6 if !next.is_empty() => next.truncate(below(state, next.len())),
            _ => {}
        }
    }
    next
}

// A child is the node it was when its key and kind are still declared,
// and a new one otherwise; whatever is not declared again is gone. This
// is worked out here from the lists, a child at a time.
#[test]
fn children_are_kept_removed_and_created_as_a_list_of_keys_says() {
    let mut state = 0x9e37_79b9_7f4a_7c15;
    let mut context = Context::new();
    let style = Style::default();
    let mut declared = Declared::new();
    let mut ids: Vec<NodeId> = Vec::new();
    let mut seen: FastSet<NodeId> = FastSet::default();
    let mut moved = 0;
    for round in 0..600 {
        let next = edited(&declared, &mut state);
        let stats = declare(&mut context, &next, &style);
        let now = root_children(&context);
        assert_eq!(now.len(), next.len(), "round {round}");
        let (mut created, mut reused) = (0, 0);
        for (at, (key, button)) in next.iter().enumerate() {
            let node = &context.nodes[&now[at]];
            assert_eq!(node.key, WidgetKey::Named(key.clone()), "round {round}");
            assert_eq!(
                node.kind,
                if *button { Kind::Button } else { Kind::Label },
                "round {round}"
            );
            assert_eq!(
                context.nodes[&context.root].child_by_key(&context.nodes, &node.key),
                Some(&now[at])
            );
            // Where it is declared is only where to look first.
            let element = Element::new(node.key.clone(), node.kind);
            for place in [at, at + 1, 0] {
                assert_eq!(
                    context.child_of(Some(context.root), &element, place),
                    Some(now[at]),
                    "round {round}"
                );
            }
            match declared.iter().position(|old| old == &next[at]) {
                Some(old) => {
                    assert_eq!(now[at], ids[old], "{key} was made again in round {round}");
                    reused += 1;
                }
                None => {
                    assert!(seen.insert(now[at]), "{key} was not made in round {round}");
                    created += 1;
                }
            }
        }
        let gone: Vec<NodeId> = ids.iter().filter(|id| !now.contains(id)).copied().collect();
        assert!(gone.iter().all(|id| !context.nodes.contains_key(id)));
        assert_eq!(
            (stats.created, stats.reused, stats.removed),
            (created, reused, gone.len()),
            "round {round}"
        );
        // The list of children is written again exactly when it differs.
        // A new context starts with everything to be done.
        if round > 0 {
            assert_eq!(
                stats.dirty.contains(Dirty::TREE),
                now != ids,
                "round {round}: {declared:?} then {next:?}"
            );
            moved += usize::from(now != ids);
        }
        seen.extend(now.iter().copied());
        (declared, ids) = (next, now);
    }
    assert!(moved > 200 && moved < 599, "{moved}");
}

/// A node made after others were removed is laid out on the Taffy node one
/// of them left, and where a node of a new context is.
#[test]
fn a_node_made_after_a_removal_is_laid_out_as_a_new_one_is() {
    let style = Style::default();
    let keys =
        |keys: &[&str]| -> Declared { keys.iter().map(|key| ((*key).to_owned(), false)).collect() };
    let bounds = |context: &Context| -> Vec<Rect> {
        root_children(context)
            .iter()
            .map(|id| context.nodes[id].bounds)
            .collect()
    };
    let mut context = Context::new();
    declare(&mut context, &keys(&["a", "bb", "ccc"]), &style);
    declare(&mut context, &keys(&["a"]), &style);
    assert_eq!(context.declaration.layout_spare.len(), 2);
    let after = keys(&["a", "dddd", "e", "ffffff"]);
    declare(&mut context, &after, &style);
    assert!(context.declaration.layout_spare.is_empty());
    let mut fresh = Context::new();
    declare(&mut fresh, &after, &style);
    assert_eq!(bounds(&context), bounds(&fresh));
    assert_eq!(
        context.layout.total_node_count(),
        fresh.layout.total_node_count()
    );
}

/// No more Taffy nodes are kept than the limit; the rest are removed from the
/// layout tree with their nodes.
#[test]
fn taffy_nodes_past_the_limit_of_kept_ones_are_removed() {
    let style = Style::default();
    let keys =
        |count: usize| -> Declared { (0..count).map(|n| (alloc::format!("{n}"), false)).collect() };
    let mut context = Context::new();
    declare(&mut context, &keys(1100), &style);
    declare(&mut context, &keys(1), &style);
    assert_eq!(context.declaration.layout_spare.len(), 1024);
    let mut fresh = Context::new();
    declare(&mut fresh, &keys(1), &style);
    assert_eq!(
        context.layout.total_node_count(),
        fresh.layout.total_node_count() + 1024
    );
}

/// Which of the children with these `bounds` the ghosts the last frame
/// painted are of, in the order they are painted.
fn ghosts_painted(context: &Context, bounds: &[Rect]) -> Vec<usize> {
    context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::PushLayer { bounds: layer, .. } => {
                bounds.iter().position(|rect| rect == layer)
            }
            _ => None,
        })
        .collect()
}

// The children a frame no longer declares are removed in the order they
// had among the old children, and each leaves a ghost, so that order is
// in the scene.
#[test]
fn removed_children_leave_ghosts_in_the_order_they_had() {
    let mut state = 0x2545_f491_4f6c_dd1d;
    let style = Style::default().exit(Effect::fade(100));
    for case in 0..600 {
        let count = 4 + below(&mut state, 37);
        let names: Vec<String> = (0..count)
            .map(|at| format!("{}-{at}", next_random(&mut state) % 10_000))
            .collect();
        let declared: Declared = names.iter().map(|name| (name.clone(), false)).collect();
        let mut context = Context::new();
        declare(&mut context, &declared, &style);
        let bounds: Vec<Rect> = root_children(&context)
            .iter()
            .map(|id| context.nodes[id].bounds)
            .collect();
        assert!(bounds.windows(2).all(|pair| pair[0].y < pair[1].y));
        // A prefix stays, and from there some are dropped from among
        // those that stay after them.
        let from = below(&mut state, count - 3);
        let dropped = 3 + below(&mut state, count - from - 2);
        let after = from + dropped;
        let mut remaining = declared.clone();
        remaining.drain(from..after);
        declare(&mut context, &remaining, &style);
        let expected: Vec<usize> = (from..after).collect();
        assert_eq!(
            ghosts_painted(&context, &bounds),
            expected,
            "case {case}: {count} children, from {from}, {dropped} dropped"
        );
    }
}

// A field declared again leaves the strings it had for the next declaration
// to write into. A long value is let go instead, so that the tree does not
// hold it twice while nothing is declared.
#[test]
fn a_field_declared_again_leaves_its_strings_unless_the_value_is_long() {
    /// The room of the value the declaration of a field showing `value` left.
    fn left(context: &mut Context, value: &str) -> Option<usize> {
        context.run(SIZE, &mut MonospaceMeasurer, |ui: &mut Ui<'_, ()>| {
            ui.text_input("", value, |_| ());
        });
        let spare = context.declaration.text_spare.get_mut();
        spare.front().map(|(value, _)| value.capacity())
    }
    let long = "x".repeat(5000);
    let mut context = Context::new();
    // The declaration that makes the field replaces nothing.
    assert_eq!(left(&mut context, "short"), None);
    assert!(left(&mut context, &long).is_some_and(|room| room >= "short".len()));
    // The value replaced here is the long one.
    assert_eq!(left(&mut context, "short"), Some(0));
}

// A key that is let go of leaves its name for `Context::name` to write the
// next one into, whether its node was declared again, and kept its own, or
// was removed: as many as the declaration took, so none for a view that
// takes none. A long name is the application's and is let go.
#[test]
fn a_key_that_is_let_go_of_leaves_its_name_unless_it_is_long() {
    /// How many names the declaration of labels named `names` left: names
    /// it took when `taken`, else its own.
    fn left(context: &mut Context, names: &[&str], taken: bool) -> usize {
        context.run(SIZE, &mut MonospaceMeasurer, |ui: &mut Ui<'_, ()>| {
            for name in names {
                if taken {
                    let name = ui.context.name(name);
                    ui.label_at(name, "", Style::default());
                } else {
                    ui.label_at(*name, "", Style::default());
                }
            }
        });
        context.declaration.name_spare.get_mut().len()
    }
    let long = "x".repeat(100);
    let names = ["first", "second", long.as_str()];
    let mut context = Context::new();
    assert_eq!(left(&mut context, &names, false), 0);
    assert_eq!(left(&mut context, &names, false), 0);
    // The elements of nodes declared again leave theirs, but for the long.
    assert_eq!(left(&mut context, &names, true), 2);
    // One name was taken, so one of the three nodes removed leaves its own.
    assert_eq!(left(&mut context, &["n"], true), 1);
    let room = context.declaration.name_spare.get_mut()[0].as_ptr();
    let name = context.name_of(format_args!("n{}", 1));
    assert_eq!((name.as_str(), name.as_ptr()), ("n1", room));
    assert_eq!(context.name("whole"), "whole");
}

// No builder gives a column a custom widget or a control, so these
// elements are made here. Declared again with any other pair, or with
// the same, the node holds the pair it was last declared with.
#[test]
fn a_node_declared_again_holds_the_custom_widget_and_the_control_it_was_given() {
    let widget = |width: f32| CustomWidget {
        size: Size::new(width, 10.0),
        ..CustomWidget::default()
    };
    let checkbox = |checked: bool| crate::widgets::checkbox::control("box".into(), checked);
    let pairs = [
        (None, Control::None),
        (Some(widget(10.0)), Control::None),
        (None, checkbox(true)),
        (Some(widget(10.0)), checkbox(true)),
        (Some(widget(20.0)), checkbox(false)),
        (None, Control::SelectableText),
    ];
    let declare = |context: &mut Context, (custom, control): &(Option<CustomWidget>, Control)| {
        let mut element = Element::new(WidgetKey::named("node"), Kind::Column);
        element.custom = custom.clone();
        element.control = control.clone();
        context.reconcile(context.root, vec![element], &mut MonospaceMeasurer);
        let id = context.nodes[&context.root].children[0];
        let node = &context.nodes[&id];
        assert_eq!(node.custom.as_deref(), custom.as_ref());
        assert_eq!(node.control, *control);
    };
    for first in &pairs {
        for second in &pairs {
            let mut context = Context::new();
            declare(&mut context, first);
            declare(&mut context, second);
            declare(&mut context, second);
            declare(&mut context, first);
        }
    }
}

// What the tables kept per node hold for a node goes with it, and what they
// hold for a node that stays does not. Each table is tried on its own, so
// that one being empty says nothing of another.
#[test]
fn a_removed_node_leaves_the_tables_kept_per_node_and_no_other_does() {
    let element = |key: &str| Element::new(WidgetKey::named(key), Kind::Column);
    for table in 0..4 {
        let mut context = Context::new();
        let both = vec![element("stays"), element("goes")];
        context.reconcile(context.root, both, &mut MonospaceMeasurer);
        let [stays, goes] = root_children(&context)[..] else {
            panic!("two children");
        };
        for id in [stays, goes] {
            match table {
                0 => drop(context.dispatch.clicks.insert(id)),
                1 => drop(
                    context
                        .dispatch
                        .updates
                        .insert(id, crate::controls::ControlUpdate::Number(1.0)),
                ),
                2 => drop(context.widget_states.insert(id, Box::new(()))),
                _ => drop(context.dispatch.submitted.insert(id)),
            }
        }
        context.reconcile(context.root, vec![element("stays")], &mut MonospaceMeasurer);
        assert_eq!(root_children(&context), [stays]);
        assert!(!context.nodes.contains_key(&goes));
        let held = |id: NodeId| {
            [
                context.dispatch.clicks.contains(&id),
                context.dispatch.updates.contains_key(&id),
                context.widget_states.contains_key(&id),
                context.dispatch.submitted.contains(&id),
            ]
        };
        assert_eq!(held(goes), [false; 4], "table {table}");
        assert_eq!(
            held(stays),
            core::array::from_fn(|at| at == table),
            "table {table}"
        );
    }
}

// Without an `App` there is no handler to take what reaches an event area, so
// it must not be kept.
#[test]
fn a_view_without_an_app_keeps_no_events_for_its_areas() {
    let mut context = Context::new();
    let view = |ui: &mut Ui<'_>| {
        let style = Style::default().width(Length::Px(100.0));
        let area = crate::AreaBuilder::new(crate::EventArea::pointer());
        ui.event_area(style.height(Length::Px(100.0)), area, |_| {});
    };
    let size = Size::new(200.0, 200.0);
    context.run(size, &mut MonospaceMeasurer, view);
    for step in 0..10 {
        let at = glassmere_scene::Point {
            x: 10.0 + step as f32,
            y: 10.0,
        };
        context.event(crate::Event::pointer_moved(at));
    }
    context.run(size, &mut MonospaceMeasurer, view);
    assert!(context.dispatch.pending_area_events.borrow().is_empty());
}

/// A long table whose every cell has an editor, and whether it says that no
/// row of it ever changes.
struct Table(Vec<crate::GridColumn>, bool);

impl crate::ListModel for Table {
    fn len(&self) -> usize {
        5000
    }
    fn item_id(&self, index: usize) -> crate::ItemId {
        crate::ItemId(index as u64)
    }
    fn index_of(&self, id: crate::ItemId) -> Option<usize> {
        Some(id.0 as usize).filter(|index| *index < 5000)
    }
    fn label(&self, index: usize) -> String {
        format!("row {index}")
    }
    fn row_revision(&self, _: usize) -> Option<u64> {
        self.1.then_some(0)
    }
}

impl crate::GridModel for Table {
    fn columns(&self) -> &[crate::GridColumn] {
        &self.0
    }
    fn cell(&self, row: usize, column: usize) -> String {
        format!("r{row}c{column}")
    }
    fn sort(&mut self, _: usize, _: crate::SortDirection) -> bool {
        false
    }
    fn column_align(&self, column: usize) -> crate::TextAlign {
        use crate::TextAlign::{Center, End, Start};
        [Start, End, Center][column % 3]
    }
    fn cell_style(&self, row: usize, column: usize) -> crate::CellStyle {
        let look = crate::CellStyle::default();
        match (row + column) % 5 {
            0 => look.background(glassmere_scene::Color::rgb(200, 30, 30)),
            1 => look.foreground(glassmere_scene::Color::rgb(30, 30, 200)),
            2 => look.align(crate::TextAlign::End),
            _ => look,
        }
    }
}

/// Everything about where the nodes are and what is drawn.
fn placement(context: &Context) -> Vec<String> {
    let bits = |rect: Rect| [rect.x, rect.y, rect.width, rect.height].map(f32::to_bits);
    let mut ids: Vec<NodeId> = context.nodes.keys().copied().collect();
    ids.sort_unstable_by_key(|id| id.0);
    let mut all: Vec<String> = ids
        .iter()
        .map(|id| {
            let node = &context.nodes[id];
            format!(
                "{id:?} {:?} {:?} bounds {:?} clip {:?} layout {:?} scroll {:?} hidden {}",
                node.key,
                node.children,
                bits(node.bounds),
                bits(node.clip),
                bits(node.layout_rect),
                node.scroll,
                node.hidden,
            )
        })
        .collect();
    all.push(format!("{:?} {:?}", context.focused(), context.hovered()));
    all.push(format!("{:?}", context.scene()));
    all
}

/// The rows of a grid are put where the widths of the columns say, without
/// the layout. One context does that and the other asks the layout for every
/// node, through whatever a table goes through: sizes, widths with
/// fractions, frozen and hidden columns, both scrolls, low rows, a
/// right-to-left grid and a cell being edited, each of which the layout
/// takes back and gives up again. The grid is as wide as it is told, as its
/// columns or as what is around it leaves, and what is around it is a row,
/// a column or a scroll view, padded, limited or of a direction of its own.
/// A third context has a model that gives row revisions, and so keeps the
/// rows it can: what it keeps is where a row declared again would be.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one random walk: its steps share the two contexts and the counts"
)]
fn the_cells_of_a_grid_are_placed_where_the_layout_puts_them() {
    use crate::{CellEditor, Direction, Event, GridColumn, GridState, Key, Modifiers};
    const COLUMNS: usize = 12;
    let columns = || {
        (0..COLUMNS)
            .map(|column| GridColumn::new(format!("C{column}"), 90.0).editor(CellEditor::Text))
            .collect()
    };
    let models = [
        Table(columns(), false),
        Table(columns(), false),
        Table(columns(), true),
    ];
    let mut grid = GridState::default();
    let mut contexts = [Context::new(), Context::new(), Context::new()];
    contexts[1].paint.reference_layout = true;
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let (mut size, mut row_height) = (Size::new(700.0, 500.0), 24.0);
    let mut direction = Direction::Ltr;
    // What is around the grid, how wide the grid is, and whether it fills.
    let (mut around, mut width, mut fill) = (0, 0, false);
    // How many steps ended with rows placed, with an editor, and with both;
    // with rows placed in a grid as wide as its columns, and with cells in
    // one whose direction is not the window's.
    let (mut placed, mut edited, mut both, mut hugging, mut turned) = (0, 0, 0, 0, 0);
    // How many steps ended with rows kept, and with every row declared.
    let (mut kept_rows, mut declared_rows) = (0, 0);
    for step in 0..700 {
        let rows = contexts[0]
            .nodes
            .values()
            .find(|node| node.key == WidgetKey::named("$rows"))
            .map(|rows| rows.bounds);
        let over = rows.map(|rows| Point {
            x: rows.x + rows.width / 2.0,
            y: rows.y + rows.height / 2.0,
        });
        let mut events = Vec::new();
        match below(&mut state, 17) {
            12 => around = below(&mut state, 7),
            13 => width = below(&mut state, 7),
            14 => fill = !fill,
            0 => {
                size = Size::new(
                    200.0 + below(&mut state, 9000) as f32 / 7.0,
                    200.0 + below(&mut state, 400) as f32,
                );
            }
            1 => grid.columns.frozen = below(&mut state, 4),
            2 | 3 => {
                let width = 40.0 + below(&mut state, 2000) as f32 / 7.0;
                grid.columns.set_width(below(&mut state, COLUMNS), width);
            }
            4 => {
                grid.columns.hide(COLUMNS, below(&mut state, COLUMNS));
            }
            5 => grid.columns.show_all(),
            6 | 7 => {
                grid.rows.scroll_to(below(&mut state, 100_000) as f32 / 3.0);
                // An edit whose row went out of view would stay open with
                // nothing to leave it by, and keep the next from starting.
                for context in &mut contexts {
                    for grid in context.collections.grid_nodes.get_mut().values_mut() {
                        grid.edit = None;
                    }
                }
            }
            8 => row_height = [8.0, 12.0, 24.0, 30.5][below(&mut state, 4)],
            9 => {
                direction = if below(&mut state, 4) == 0 {
                    Direction::Rtl
                } else {
                    Direction::Ltr
                };
            }
            10 => events.extend(over.into_iter().flat_map(|over| {
                let across = below(&mut state, 600) as f32 - 300.0;
                [Event::pointer_moved(over), Event::scroll(across, 0.0)]
            })),
            _ => {
                // A row in view is selected and its current cell edited, or
                // the edit is left.
                let first = (grid.rows.scroll_offset() / row_height) as u64;
                grid.rows.select(Some(crate::ItemId(first + 1)));
                let key = if below(&mut state, 3) == 0 {
                    Key::Escape
                } else {
                    Key::F2
                };
                events.extend(
                    over.into_iter()
                        .flat_map(|over| {
                            [
                                Event::pointer_moved(over),
                                Event::pointer_down(),
                                Event::pointer_up(),
                            ]
                        })
                        .chain([
                            Event::KeyDown {
                                key,
                                modifiers: Modifiers::default(),
                                repeat: false,
                            },
                            Event::KeyUp(key),
                        ]),
                );
            }
        }
        let options = crate::VirtualListOptions {
            height: size.height - 40.0,
            row_height,
            style: match width {
                0 => Style::default().width(Length::Px(size.width - 60.0)),
                1 => Style::default(),
                2 => Style {
                    grow: 1.0,
                    ..Style::default()
                },
                3 => Style::default().width(Length::Percent(0.7)),
                4 => Style {
                    max_width: Length::Px(300.0),
                    ..Style::default()
                },
                5 => Style {
                    direction: Some(Direction::Rtl),
                    ..Style::default().width(Length::Percent(1.0))
                },
                _ => Style {
                    padding: 5.0,
                    ..Style::default()
                },
            },
            fill,
            ..crate::VirtualListOptions::default()
        };
        let outer = match around {
            2 => Style {
                direction: Some(Direction::Rtl),
                ..Style::default().width(Length::Px(600.0))
            },
            3 => Style {
                padding: 7.5,
                ..Style::default().width(Length::Percent(0.9))
            },
            4 => Style::default().height(Length::Px(size.height - 10.0)),
            5 => Style {
                max_width: Length::Px(350.0),
                ..Style::default()
            },
            6 => Style {
                direction: Some(Direction::Ltr),
                ..Style::default()
            },
            _ => Style::default(),
        };
        for (context, model) in contexts.iter_mut().zip(&models) {
            context.set_direction(direction);
            // The first declaration learns the width and shows the selected
            // row, which the events and the declarations after it go by.
            for frame in 0..3 {
                context.run(size, &mut MonospaceMeasurer, |ui| {
                    let grid = |ui: &mut Ui<'_, ()>| {
                        ui.keyed("grid", |ui| {
                            ui.data_grid(model, &grid, options.clone(), |_| ());
                        });
                    };
                    match around {
                        1 | 2 | 5 => ui.row_at("around", outer.clone(), grid),
                        4 => ui.scroll_at("around", outer.clone(), grid),
                        _ => ui.container_at("around", outer.clone(), grid),
                    }
                });
                for event in events.iter().filter(|_| frame == 0) {
                    context.event(event.clone());
                }
            }
        }
        let [one, reference, kept] = &contexts;
        let (placed_at, laid_out_at) = (placement(one), placement(reference));
        let kept_at = placement(kept);
        let stale = placed_at
            .iter()
            .zip(&kept_at)
            .find(|(one, other)| one != other);
        assert!(
            stale.is_none() && placed_at.len() == kept_at.len(),
            "step {step}, around {around}, width {width}, {direction:?}, kept: {stale:?}"
        );
        // Only a model that gives revisions has anything kept: its header
        // is at most one of them.
        assert_eq!(one.stats.skipped, 0);
        kept_rows += usize::from(kept.stats.skipped > 1);
        declared_rows += usize::from(kept.stats.skipped <= 1);
        let differs = placed_at
            .iter()
            .zip(&laid_out_at)
            .find(|(one, other)| one != other);
        assert!(
            differs.is_none() && placed_at.len() == laid_out_at.len(),
            "step {step}, around {around}, width {width}, {direction:?}: {differs:?}"
        );
        assert!(reference.nodes.values().all(|node| !node.placed));
        let has_placed = one.nodes.values().any(|node| node.placed);
        let has_editor = one
            .nodes
            .values()
            .any(|node| node.key == WidgetKey::named("$edit"));
        let has_cells = one
            .nodes
            .values()
            .any(|node| node.kind == Kind::Label && node.text.starts_with('r'));
        placed += usize::from(has_placed);
        edited += usize::from(has_editor);
        both += usize::from(has_placed && has_editor);
        hugging += usize::from(has_placed && has_cells && matches!(width, 1 | 2 | 4 | 6));
        turned +=
            usize::from(has_cells && direction == Direction::Ltr && (around == 2 || width == 5));
    }
    assert!(
        placed > 100 && edited > 20 && both > 10 && hugging > 40 && turned > 20,
        "{placed} {edited} {both} {hugging} {turned}"
    );
    assert!(kept_rows > 400, "{kept_rows} {declared_rows}");
}

/// What a context shows apart from the `$space` nodes, each node by its
/// keys from the root: what `Context::snapshots` gives of it, where the
/// focus and the pointer are, and the scene.
fn shown(context: &Context) -> Vec<String> {
    let space = WidgetKey::named("$space");
    let mut all: Vec<String> = context
        .snapshots()
        .into_iter()
        .filter(|node| context.nodes[&node.id].key != space)
        .map(|mut node| {
            let at = path(context, node.id);
            let children: Vec<String> = node
                .children
                .iter()
                .filter(|id| context.nodes[*id].key != space)
                .map(|id| path(context, *id))
                .collect();
            let bits = [node.bounds, node.clip]
                .map(|rect| [rect.x, rect.y, rect.width, rect.height].map(f32::to_bits));
            let active = node.active_descendant.take();
            let active = active.map(|id| path(context, id));
            (node.id, node.parent, node.children) = (NodeId(0), None, Vec::new());
            format!("{at} {children:?} {active:?} {bits:?} {node:?}")
        })
        .collect();
    let (focused, hovered) = (context.focused(), context.hovered());
    all.push(format!(
        "{:?} {:?}",
        focused.map(|id| path(context, id)),
        hovered.map(|id| path(context, id))
    ));
    all.push(format!("{:?}", context.scene()));
    all
}

/// The keys of node `id` and of what it is in, from the root.
fn path(context: &Context, id: NodeId) -> String {
    let mut keys: Vec<String> = core::iter::successors(Some(id), |id| context.nodes[id].parent)
        .map(|id| format!("{:?}", context.nodes[&id].key))
        .collect();
    keys.reverse();
    keys.join("/")
}

/// A row the library builds for a tree stands in from the left by the margin
/// of its one node, and so has a spacer less for the layout to place. One
/// context declares that and the other a spacer for every row, as rows
/// were: what is painted, what a point hits and what each node says of
/// itself are the same in both, through rows deeper than the deepest
/// indent, rows with pictures, a list as wide as it is told, as its rows or
/// as what is around it leaves, and a direction of the window, of the list
/// or of what is around it or of a popover's anchor. A row read from the right keeps its spacer, and
/// so does a row the application builds.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one random walk: its steps share the two contexts and the counts"
)]
fn a_tree_row_stands_in_by_a_margin_as_it_did_by_a_spacer() {
    use crate::{Direction, Event, ItemId, ListModel as _, ListState, TreeItem, TreeModel};
    let picture = glassmere_scene::Image::from_rgba8(2, 2, [255, 0, 0, 255].repeat(4)).unwrap();
    // A chain deeper than the deepest indent, then rows under its start.
    let items = (0..600_u64)
        .map(|id| {
            let mut item = TreeItem::new(ItemId(id), format!("item {id}"));
            if id % 5 == 0 {
                item = item.icon(crate::Icon::new(picture.clone()));
            }
            match id {
                0 => item,
                1..=130 => item.parent(ItemId(id - 1)),
                _ if id % 11 == 0 => item,
                _ => item.parent(ItemId((id - 1) / 3)),
            }
        })
        .collect();
    let mut model = TreeModel::new(items).unwrap();
    model.expand_many((0..600).map(ItemId));
    let mut list = ListState::default();
    let mut contexts = [Context::new(), Context::new()];
    contexts[1].paint.reference_layout = true;
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let (mut size, mut row_height) = (Size::new(700.0, 500.0), 24.0);
    let mut direction = Direction::Ltr;
    // What is around the tree, how wide the tree is, whether it fills and
    // whether the application builds its rows.
    let (mut around, mut width, mut fill, mut own) = (0, 0, false, false);
    // How many steps ended with rows that stand in by a margin; with such
    // rows in a tree as wide as they are, with a picture and at the deepest
    // indent; with rows of the library's that kept their spacers; and with
    // rows in a dialog declared where the direction is not the window's.
    let (mut margined, mut hugging, mut pictured, mut deepest, mut spaced) = (0, 0, 0, 0, 0);
    let mut layered = 0;
    for step in 0..700 {
        let rows = contexts[0]
            .nodes
            .values()
            .find(|node| node.key == WidgetKey::named("tree"))
            .map(|rows| rows.bounds);
        let mut events = Vec::new();
        let over = |state: &mut u64| {
            rows.map(|rows| Point {
                x: rows.x + below(state, 4000) as f32 / 4000.0 * rows.width,
                y: rows.y + below(state, 4000) as f32 / 4000.0 * rows.height,
            })
        };
        match below(&mut state, 16) {
            0 => {
                size = Size::new(
                    200.0 + below(&mut state, 9000) as f32 / 7.0,
                    200.0 + below(&mut state, 400) as f32,
                );
            }
            1 => around = below(&mut state, 11),
            2 => width = below(&mut state, 7),
            3 => fill = !fill,
            4 => row_height = [17.3, 24.0, 30.5][below(&mut state, 3)],
            5 => {
                direction = if below(&mut state, 4) == 0 {
                    Direction::Rtl
                } else {
                    Direction::Ltr
                };
            }
            6 => own = below(&mut state, 4) == 0,
            7 => {
                let id = ItemId(below(&mut state, 600) as u64);
                model.set_expanded(id, below(&mut state, 3) != 0);
            }
            // The chain is open again down to its end.
            8 => drop(model.expand_many((0..131).map(ItemId))),
            // Half of the time to where the chain is.
            9 => list.scroll_to(below(&mut state, 12_000) as f32 / 3.0),
            10 => list.scroll_to(below(&mut state, 40_000) as f32 / 3.0),
            11 => list.select(Some(ItemId(below(&mut state, 600) as u64))),
            12 => events.extend(over(&mut state).into_iter().flat_map(|over| {
                let down = below(&mut state, 600) as f32 - 300.0;
                [Event::pointer_moved(over), Event::scroll(0.0, down)]
            })),
            _ => events.extend(over(&mut state).into_iter().flat_map(|over| {
                [
                    Event::pointer_moved(over),
                    Event::pointer_down(),
                    Event::pointer_up(),
                ]
            })),
        }
        let options = crate::VirtualListOptions {
            height: size.height - 40.0,
            row_height,
            style: match width {
                0 => Style::default().width(Length::Px(size.width - 60.0)),
                1 => Style::default(),
                2 => Style {
                    grow: 1.0,
                    ..Style::default()
                },
                3 => Style::default().width(Length::Percent(0.7)),
                4 => Style {
                    max_width: Length::Px(300.0),
                    ..Style::default()
                },
                5 => Style {
                    direction: Some(Direction::Rtl),
                    ..Style::default().width(Length::Percent(1.0))
                },
                _ => Style {
                    direction: Some(Direction::Ltr),
                    ..Style::default().width(Length::Percent(1.0))
                },
            },
            fill,
            ..crate::VirtualListOptions::default()
        };
        let outer = match around {
            2 => Style {
                direction: Some(Direction::Rtl),
                ..Style::default().width(Length::Px(600.0))
            },
            3 => Style {
                padding: 7.5,
                ..Style::default().width(Length::Percent(0.9))
            },
            4 => Style::default().height(Length::Px(size.height - 10.0)),
            5 => Style {
                max_width: Length::Px(350.0),
                ..Style::default()
            },
            6 | 7 | 10 => Style {
                direction: Some(Direction::Ltr),
                ..Style::default()
            },
            8 | 9 => Style {
                direction: Some(Direction::Rtl),
                ..Style::default()
            },
            _ => Style::default(),
        };
        for context in &mut contexts {
            context.set_direction(direction);
            for frame in 0..3 {
                context.run(size, &mut MonospaceMeasurer, |ui| {
                    let tree = |ui: &mut Ui<'_, ()>| {
                        ui.keyed("tree", |ui| {
                            if own {
                                let row = |ui: &mut Ui<'_, ()>, model: &TreeModel, index, _| {
                                    ui.label(model.label(index));
                                    ui.button("Open");
                                };
                                ui.tree_view_with(&model, &list, options.clone(), |_| (), row);
                            } else {
                                ui.tree_view(&model, &list, options.clone(), |_| ());
                            }
                        });
                    };
                    match around {
                        1 | 2 | 5 => ui.row_at("around", outer.clone(), tree),
                        4 => ui.scroll_at("around", outer.clone(), tree),
                        // A dialog is in the window, wherever it is declared.
                        7 | 8 => ui.container_at("around", outer.clone(), |ui| {
                            let options = crate::DialogOptions::new("Tree");
                            ui.dialog("dialog", true, options, |_| (), tree);
                        }),
                        // A popover is read as its anchor is.
                        9 | 10 => ui.container_at("around", Style::default(), |ui| {
                            ui.row_at("anchor", outer.clone(), |_| ());
                            let options = crate::PopoverOptions::default();
                            ui.popover(true, options, |_| (), tree);
                        }),
                        _ => ui.container_at("around", outer.clone(), tree),
                    }
                });
                for event in events.iter().filter(|_| frame == 0) {
                    context.event(event.clone());
                }
            }
        }
        let [one, reference] = &contexts;
        let (now, before) = (shown(one), shown(reference));
        // Where the two first differ, and what each has from there.
        let differs = now.iter().zip(&before).find_map(|(one, other)| {
            let at = one.bytes().zip(other.bytes()).position(|(a, b)| a != b)?;
            let from = at.saturating_sub(200);
            let cut =
                |text: &String| String::from_utf8_lossy(&text.as_bytes()[from..]).into_owned();
            Some((cut(one), cut(other)))
        });
        assert!(
            differs.is_none() && now.len() == before.len(),
            "step {step}, around {around}, width {width}, {direction:?}: {differs:?}"
        );
        // Points anywhere, and points on the line between two rows where
        // the indent is, which is where a spacer was.
        let edges: Vec<f32> = reference
            .nodes
            .values()
            .filter(|node| node.kind == Kind::CollectionRow)
            .map(|row| row.bounds.y)
            .collect();
        for at in 0..24 {
            let mut point = Point {
                x: below(&mut state, 8000) as f32 / 8000.0 * size.width,
                y: below(&mut state, 8000) as f32 / 8000.0 * size.height,
            };
            if at % 2 == 0 && !edges.is_empty() {
                point.y = edges[below(&mut state, edges.len())];
            }
            let hit = |context: &Context| context.hit_test(point).map(|id| path(context, id));
            assert_eq!(hit(one), hit(reference), "step {step}, {point:?}");
        }
        // A row keeps its spacer where it is read from the right, and
        // where the application builds it.
        let named = |node: &Node, name: &str| node.key == WidgetKey::named(name);
        let (mut with, mut without) = (0, 0);
        for indent in one.nodes.values().filter(|node| named(node, "$indent")) {
            let space = named(&one.nodes[&indent.children[0]], "$space");
            assert_eq!(space, own || indent.resolved.rtl(), "step {step}");
            with += usize::from(space);
            without += usize::from(!space);
        }
        let spaces = |context: &Context| {
            let spaces = context.nodes.values().filter(|node| named(node, "$space"));
            spaces.count()
        };
        assert_eq!(spaces(reference), with + without, "step {step}");
        let margin = |node: &Node| node.style.margin.left;
        margined += usize::from(without > 0);
        hugging += usize::from(without > 0 && matches!(width, 1 | 2 | 4));
        pictured += usize::from(
            one.nodes
                .values()
                .any(|node| named(node, "$icon-row") && margin(node) > 0.0),
        );
        deepest += usize::from(one.nodes.values().any(|node| margin(node) == 1800.0));
        spaced += usize::from(with > 0 && !own);
        let turned = (around == 7) == (direction == Direction::Rtl);
        layered += usize::from(with + without > 0 && matches!(around, 7 | 8) && turned);
    }
    assert!(
        margined > 200 && hugging > 60 && pictured > 100 && deepest > 20 && spaced > 60,
        "{margined} {hugging} {pictured} {deepest} {spaced}"
    );
    assert!(layered > 15, "{layered}");
}

/// A node sized by measuring that holds a popover is measured through a leaf
/// of its own in the layout, only while it holds one: nothing is added to a
/// node that holds none, and nothing is left behind by one that did.
#[test]
fn a_node_that_holds_a_popover_is_measured_by_a_leaf_that_goes_with_it() {
    let declare = |context: &mut Context, anchor: bool, open: bool| {
        context.run(SIZE, &mut MonospaceMeasurer, |ui| {
            if anchor {
                ui.label("Anchor");
                ui.popover(
                    open,
                    crate::PopoverOptions::default(),
                    |_| (),
                    |ui| {
                        ui.label("Inside");
                    },
                );
            }
        })
    };
    let mut context = Context::new();
    declare(&mut context, true, false);
    assert!(context.declaration.measures.is_empty());
    let closed = context.layout.total_node_count();
    declare(&mut context, true, true);
    assert_eq!(context.declaration.measures.len(), 1);
    declare(&mut context, true, false);
    assert!(context.declaration.measures.is_empty());
    assert_eq!(context.layout.total_node_count(), closed + 2);
    declare(&mut context, true, true);
    declare(&mut context, false, false);
    assert!(context.declaration.measures.is_empty());
}
