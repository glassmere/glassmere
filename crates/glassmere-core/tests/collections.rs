mod support;

use glassmere_core::app::Action as Message;
use glassmere_core::{
    Action, AreaBuilder, Button, Event, EventArea, GridColumn, GridModel, GridMsg, GridState,
    ItemId, ItemOrder, Key, Length, ListModel, ListState, MenuItem, ModelError, Modifiers,
    SortDirection, Style, TreeItem, TreeModel, Ui, VirtualListOptions,
};
use glassmere_scene::{Point, Size};
use std::cell::Cell;
use support::{Driven, act, center};

const ROOT: Size = Size::new(500.0, 500.0);

struct Million {
    count: usize,
    reverse: bool,
    labels: Cell<usize>,
}
impl ListModel for Million {
    fn len(&self) -> usize {
        self.count
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(if self.reverse {
            self.count - index - 1
        } else {
            index
        } as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        ((id.0 as usize) < self.count).then(|| {
            if self.reverse {
                self.count - id.0 as usize - 1
            } else {
                id.0 as usize
            }
        })
    }
    fn label(&self, index: usize) -> String {
        self.labels.set(self.labels.get() + 1);
        format!("Row {}", self.item_id(index).0)
    }
}
fn model(count: usize) -> Million {
    Million {
        count,
        reverse: false,
        labels: Cell::new(0),
    }
}
fn options() -> VirtualListOptions {
    VirtualListOptions {
        height: 300.0,
        row_height: 30.0,
        ..Default::default()
    }
}

/// A list's state as the application keeps it: the model and the selection.
struct Lists {
    model: Million,
    list: ListState,
    activated: Vec<ItemId>,
    /// How many times the model's loss of the selection was reported.
    deselected: u32,
}

fn lists(count: usize) -> Lists {
    Lists {
        model: model(count),
        list: ListState::default(),
        activated: Vec::new(),
        deselected: 0,
    }
}

fn list_msg(message: GridMsg) -> Message<Lists> {
    act(move |s: &mut Lists| match &message {
        GridMsg::Select(id) => s.list.select(Some(*id)),
        GridMsg::Deselect => s.list.select(None),
        GridMsg::Activate(id) => s.activated.push(*id),
        _ => {}
    })
}

fn list_view(state: &Lists, ui: &mut Ui<'_, Message<Lists>>) {
    ui.keyed("list", |ui| {
        ui.virtual_list(&state.model, &state.list, options(), list_msg);
    });
}

fn key<S: 'static>(driven: &mut Driven<S>, key: Key) {
    driven.context.event(Event::KeyDown {
        key,
        modifiers: Modifiers::default(),
        repeat: false,
    });
}

#[test]
fn million_items_realize_only_the_viewport_and_can_jump_to_last_item() {
    let mut driven = Driven::new(ROOT, lists(1_000_000), list_view);
    assert!(driven.context.find(&["list", "item-0"]).is_some());
    assert!(driven.context.find(&["list", "item-12"]).is_none());
    assert!(driven.context.node_count() < 35);
    assert!(driven.state().model.labels.get() < 30);
    let owner = driven.context.find(&["list"]).unwrap();
    driven.context.action(owner, Action::Focus);
    key(&mut driven, Key::End);
    driven.frame();
    assert_eq!(driven.state().list.selected(), Some(ItemId(999_999)));
    assert!(driven.context.find(&["list", "item-999999"]).is_some());
    assert!(driven.context.node_count() < 35);
    assert_eq!(
        driven.context.node(owner).unwrap().scroll.unwrap().maximum,
        29_999_700.0
    );
    let row = driven.context.find(&["list", "item-999999"]).unwrap();
    let bounds = driven.context.node(row).unwrap().bounds;
    assert!(bounds.y >= 0.0 && bounds.y + bounds.height <= 301.0);
    assert_eq!(
        driven.context.hit_test(Point {
            x: 12.0,
            y: bounds.y + 12.0
        }),
        Some(row)
    );
    assert_eq!(driven.context.focused(), Some(owner));
    // Enter activates the selected row, once.
    assert!(driven.state().activated.is_empty());
    key(&mut driven, Key::Enter);
    driven.frame();
    assert_eq!(driven.state().activated, [ItemId(999_999)]);
}

/// The fill drawn over the whole of `row`.
fn row_fill<S>(driven: &Driven<S>, row: glassmere_core::NodeId) -> glassmere_scene::Color {
    let bounds = driven.context.node(row).unwrap().bounds;
    driven
        .context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            glassmere_scene::Primitive::Quad { rect, color, .. } if *rect == bounds => Some(*color),
            _ => None,
        })
        .expect("the row's fill")
}

#[test]
fn a_row_under_the_pointer_is_lit_until_the_pointer_leaves_and_a_selected_one_stays_selected() {
    let mut driven = Driven::new(ROOT, lists(20), list_view);
    let theme = driven.context.theme().clone();
    let (even, odd) = (
        driven.context.find(&["list", "item-2"]).unwrap(),
        driven.context.find(&["list", "item-3"]).unwrap(),
    );
    assert_eq!(row_fill(&driven, even), theme.row);
    for (key, row, rest) in [
        ("item-2", even, theme.row),
        ("item-3", odd, theme.row_alternate),
    ] {
        driven.context.event(Event::pointer_moved(center(
            &driven.context,
            &["list", key],
        )));
        driven.frame();
        let lit = row_fill(&driven, row);
        assert!(lit != rest && lit != theme.selection, "{lit:?}");
        assert!(theme.text.contrast_ratio(lit) >= glassmere_core::MIN_TEXT_CONTRAST);
    }
    assert_eq!(row_fill(&driven, even), theme.row, "the row left is back");
    driven.context.event(Event::PointerLeft);
    driven.frame();
    assert_eq!(row_fill(&driven, odd), theme.row_alternate);

    // The keyboard's row, selected, keeps the selection's fill under the pointer.
    driven.state_mut().list.select(Some(ItemId(3)));
    driven.frame();
    driven.context.event(Event::pointer_moved(center(
        &driven.context,
        &["list", "item-3"],
    )));
    driven.frame();
    assert_eq!(row_fill(&driven, odd), theme.selection);
}

#[test]
fn enter_activates_only_a_selected_row() {
    let mut driven = Driven::new(ROOT, lists(10), list_view);
    let owner = driven.context.find(&["list"]).unwrap();
    driven.context.action(owner, Action::Focus);
    key(&mut driven, Key::Enter);
    driven.frame();
    assert!(driven.state().activated.is_empty());
    key(&mut driven, Key::ArrowDown);
    key(&mut driven, Key::Enter);
    driven.frame();
    assert_eq!(driven.state().activated, [ItemId(0)]);
}

#[test]
fn an_application_that_keeps_a_lost_selection_is_told_once() {
    let mut driven = Driven::new(ROOT, lists(10), |state, ui| {
        ui.keyed("list", |ui| {
            ui.virtual_list(&state.model, &state.list, options(), |message| {
                act(move |s: &mut Lists| match message {
                    GridMsg::Select(id) => s.list.select(Some(id)),
                    GridMsg::Deselect => s.deselected += 1,
                    _ => {}
                })
            });
        });
    });
    driven.state_mut().list.select(Some(ItemId(8)));
    driven.frame();
    driven.state_mut().model.count = 5;
    let declared = (0..6).filter(|_| driven.frame().declared).count();
    assert_eq!(driven.state().list.selected(), Some(ItemId(8)));
    assert_eq!(driven.state().deselected, 1, "told once, and told");
    assert!(
        declared <= 2,
        "the view declared {declared} times in 6 batches"
    );
}

#[test]
fn a_list_that_appears_with_a_lost_selection_has_it_cleared_without_input() {
    let mut first = lists(5);
    first.list.select(Some(ItemId(8)));
    let mut driven = Driven::new(ROOT, first, list_view);
    driven.frame();
    driven.frame();
    assert_eq!(driven.state().list.selected(), None);
}

#[test]
fn pointer_capture_survives_the_intervening_frame_and_keyboard_events_accumulate() {
    let mut driven = Driven::new(ROOT, lists(1000), list_view);
    driven
        .context
        .event(Event::pointer_moved(Point { x: 15.0, y: 75.0 }));
    driven.context.event(Event::pointer_down());
    driven.frame();
    assert!(driven.context.captured().is_some());
    driven.context.event(Event::pointer_up());
    driven.frame();
    assert_eq!(driven.state().list.selected(), Some(ItemId(2)));
    for _ in 0..7 {
        key(&mut driven, Key::ArrowDown);
    }
    driven.frame();
    assert_eq!(driven.state().list.selected(), Some(ItemId(9)));
    driven
        .context
        .event(Event::pointer_moved(Point { x: 15.0, y: 75.0 }));
    driven.context.event(Event::scroll(0.0, 450.0));
    driven.frame();
    assert!(driven.context.find(&["list", "item-12"]).is_none());
    assert!(driven.context.find(&["list", "item-13"]).is_some());
}

#[test]
fn empty_lists_and_disabled_collections_reject_selection() {
    let mut driven = Driven::new(ROOT, lists(0), list_view);
    let owner = driven.context.find(&["list"]).unwrap();
    driven.context.action(owner, Action::Focus);
    key(&mut driven, Key::End);
    driven.frame();
    assert!(driven.context.find(&["list", "item-0"]).is_none());
    driven.state_mut().model.count = 100;
    driven.set_view(|state, ui| {
        ui.enabled(false, |ui| {
            ui.keyed("list", |ui| {
                ui.virtual_list(&state.model, &state.list, options(), list_msg);
            });
        });
    });
    driven.frame();
    assert!(!driven.context.action(owner, Action::Focus));
    assert!(!driven.context.action(
        driven.context.find(&["list", "item-0"]).unwrap(),
        Action::Activate
    ));
    // Nothing was chosen in the empty list, nor by a key or a click here.
    key(&mut driven, Key::End);
    driven
        .context
        .event(Event::pointer_moved(Point { x: 15.0, y: 15.0 }));
    driven.context.event(Event::pointer_down());
    driven.context.event(Event::pointer_up());
    driven.frame();
    assert_eq!(driven.state().list.selected(), None);
    // It can still be read: the list scrolls, and a row comes into view.
    assert!(driven.context.action(owner, Action::ScrollBy(20.0)));
    let first = driven.context.find(&["list", "item-0"]).unwrap();
    assert!(driven.context.action(first, Action::ScrollIntoView));
}

// Assistive technology goes from one row's button to the next. The list
// scrolls after it, and declares the rows that come next.
#[test]
fn the_focus_of_assistive_technology_walks_through_a_whole_list() {
    let mut driven = Driven::new(ROOT, lists(40), |state, ui| {
        ui.keyed("list", |ui| {
            ui.virtual_list_with(
                &state.model,
                &state.list,
                options(),
                list_msg,
                |ui, model, index, _| {
                    ui.button(Button::new("Open").on_click(act(|_: &mut Lists| {})));
                    ui.label(model.label(index));
                },
            );
        });
    });
    for index in 0..40 {
        let row = format!("item-{index}");
        let row = driven.context.find(&["list", &row]);
        let row = row.unwrap_or_else(|| panic!("row {index} is not there"));
        let button = driven.context.node(row).unwrap().children[0];
        assert!(driven.context.action(button, Action::Focus));
        driven.frame();
    }
}

/// A tree's state as the application keeps it: the model and the selection.
struct Trees {
    tree: TreeModel,
    list: ListState,
}

fn tree_msg(message: GridMsg) -> Message<Trees> {
    act(move |s: &mut Trees| match &message {
        GridMsg::Select(id) => s.list.select(Some(*id)),
        GridMsg::Expand { row, open } => {
            s.tree.set_expanded(*row, *open);
        }
        _ => {}
    })
}

fn tree_view(state: &Trees, ui: &mut Ui<'_, Message<Trees>>) {
    ui.keyed("tree", |ui| {
        ui.tree_view(&state.tree, &state.list, options(), tree_msg);
    });
}

#[test]
fn a_model_error_says_what_is_wrong_in_words() {
    assert_eq!(
        ModelError::Duplicate(ItemId(7)).to_string(),
        "invalid collection model: two items have the identity 7"
    );
    assert_eq!(
        ModelError::MissingParent(ItemId(8)).to_string(),
        "invalid collection model: an item names the parent 8, and no item has it"
    );
    assert_eq!(
        ModelError::Cycle(ItemId(9)).to_string(),
        "invalid collection model: the parents of the items form a loop through 9"
    );
}

#[test]
fn tree_validation_and_expansion_preserve_logical_identity() {
    assert!(matches!(
        ItemOrder::new([ItemId(1), ItemId(1)]),
        Err(ModelError::Duplicate(ItemId(1)))
    ));
    let item = |id, parent: Option<u64>| TreeItem {
        id: ItemId(id),
        parent: parent.map(ItemId),
        label: format!("Node {id}"),
        ..TreeItem::default()
    };
    assert!(matches!(
        TreeModel::new(vec![item(1, Some(2))]),
        Err(ModelError::MissingParent(ItemId(2)))
    ));
    assert!(matches!(
        TreeModel::new(vec![item(1, Some(2)), item(2, Some(1))]),
        Err(ModelError::Cycle(_))
    ));
    let tree = TreeModel::new(vec![
        item(1, None),
        item(2, Some(1)),
        item(3, Some(2)),
        item(4, None),
    ])
    .unwrap();
    let mut driven = Driven::new(
        ROOT,
        Trees {
            tree,
            list: ListState::default(),
        },
        tree_view,
    );
    assert_eq!(driven.state().tree.len(), 2);
    driven
        .context
        .action(driven.context.find(&["tree"]).unwrap(), Action::Focus);
    key(&mut driven, Key::Home);
    key(&mut driven, Key::ArrowRight);
    driven.frame();
    assert_eq!(driven.state().tree.len(), 3);
    key(&mut driven, Key::ArrowRight);
    driven.frame();
    assert_eq!(driven.state().list.selected(), Some(ItemId(2)));
    key(&mut driven, Key::ArrowRight);
    driven.frame();
    assert_eq!(driven.state().tree.len(), 4);
    key(&mut driven, Key::ArrowLeft);
    driven.frame();
    assert_eq!(driven.state().tree.len(), 3);
    key(&mut driven, Key::ArrowLeft);
    driven.frame();
    assert_eq!(driven.state().list.selected(), Some(ItemId(1)));
    driven.context.action(
        driven.context.find(&["tree", "item-1"]).unwrap(),
        Action::Collapse,
    );
    driven.frame();
    assert_eq!(driven.state().tree.len(), 2);
}

#[test]
fn a_saved_set_of_open_rows_is_restored_in_one_call() {
    let item = |id, parent: Option<u64>| TreeItem {
        id: ItemId(id),
        parent: parent.map(ItemId),
        ..TreeItem::default()
    };
    let mut tree = TreeModel::new(vec![
        item(1, None),
        item(2, Some(1)),
        item(3, Some(2)),
        item(4, None),
    ])
    .unwrap();
    assert_eq!(tree.len(), 2);
    // 3 has no children and 99 is not in the tree.
    assert!(tree.expand_many([ItemId(1), ItemId(2), ItemId(3), ItemId(99)]));
    assert_eq!(tree.len(), 4);
    assert_eq!(tree.expanded(0), Some(true));
    assert_eq!(tree.expanded(2), None);
    assert!(!tree.expand_many([ItemId(1), ItemId(2)]));
}

struct Table {
    rows: Million,
    columns: Vec<GridColumn>,
    grid: GridState,
}
impl ListModel for Table {
    fn len(&self) -> usize {
        self.rows.len()
    }
    fn item_id(&self, index: usize) -> ItemId {
        self.rows.item_id(index)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        self.rows.index_of(id)
    }
    fn label(&self, index: usize) -> String {
        self.rows.label(index)
    }
}
impl GridModel for Table {
    fn columns(&self) -> &[GridColumn] {
        &self.columns
    }
    fn cell(&self, row: usize, column: usize) -> String {
        format!("{} / {column}", self.item_id(row).0)
    }
    fn sort(&mut self, _: usize, direction: SortDirection) -> bool {
        self.rows.reverse = direction == SortDirection::Descending;
        true
    }
}

fn grid_msg(message: GridMsg) -> Message<Table> {
    act(move |s: &mut Table| {
        s.grid.apply(&message);
        if let GridMsg::Sort(column, direction) = &message {
            s.sort(*column, *direction);
        }
    })
}

fn grid_view(state: &Table, ui: &mut Ui<'_, Message<Table>>) {
    ui.keyed("grid", |ui| {
        ui.data_grid(state, &state.grid, options(), grid_msg);
    });
}

#[test]
fn grid_realizes_bounded_cells_and_sorting_preserves_selected_identity() {
    let table = Table {
        rows: model(100_000),
        columns: vec![
            GridColumn {
                label: "ID".into(),
                width: 120.0,
                sortable: true,
                editor: None,
                filterable: false,
            },
            GridColumn {
                label: "Value".into(),
                width: 200.0,
                sortable: false,
                editor: None,
                filterable: false,
            },
        ],
        grid: GridState::default(),
    };
    let mut driven = Driven::new(ROOT, table, grid_view);
    driven.state_mut().grid.rows.select(Some(ItemId(7)));
    driven.frame();
    // About thirteen realized rows of six nodes each (the row, its line, the
    // window onto the scrolling columns, their strip and two cells) plus the
    // header: bounded by the viewport, not by the hundred thousand rows.
    assert!(driven.context.node_count() < 100);
    let header = driven
        .context
        .find(&[
            "grid",
            "$header",
            "$scrolling",
            "$strip",
            "0",
            "$cell",
            "$drop",
            "$drag",
            "$sort",
        ])
        .unwrap();
    driven.context.action(header, Action::Activate);
    driven.frame();
    driven.context.action(header, Action::Activate);
    driven.frame();
    assert_eq!(
        driven.state().grid.sort,
        Some((0, SortDirection::Descending))
    );
    assert_eq!(driven.state().grid.rows.selected(), Some(ItemId(7)));
    assert!(driven.context.node_count() < 100);
    let info = driven
        .context
        .node(driven.context.find(&["grid"]).unwrap())
        .unwrap()
        .collection
        .unwrap();
    assert_eq!(info.total, 100_000);
    assert_eq!(info.columns, Some(2));
}

/// A hundred thousand rows of two columns, with row 12 selected, brought to
/// each of `offsets` in turn.
fn grid_scrolled(offsets: &[f32]) -> Driven<Table> {
    let column = |label: &str| GridColumn {
        label: label.into(),
        width: 150.0,
        sortable: false,
        editor: None,
        filterable: false,
    };
    let table = Table {
        rows: model(100_000),
        columns: vec![column("ID"), column("Value")],
        grid: GridState::default(),
    };
    let mut driven = Driven::new(ROOT, table, grid_view);
    driven.state_mut().grid.rows.select(Some(ItemId(12)));
    driven.frame();
    let rows = driven.context.find(&["grid", "$rows"]).unwrap();
    for offset in offsets {
        driven.context.action(rows, Action::ScrollTo(*offset));
        driven.frame();
    }
    driven
}

/// The rows a grid scrolled to `offset` has nodes for: the item and its node.
fn grid_rows(driven: &Driven<Table>, offset: f32) -> Vec<(u64, glassmere_core::NodeId)> {
    let top = (offset / 30.0) as u64;
    (top.saturating_sub(10)..top + 30)
        .filter_map(|item| {
            let key = format!("item-{item}");
            Some((item, driven.context.find(&["grid", "$rows", &key])?))
        })
        .collect()
}

// A row that scrolls out goes with the five nodes under it, a row that stays
// is the node it was, and only the rows that come are made. What is painted
// then, the fill of the selected row included, is what a grid brought there
// in one step paints, and the whole of the rows is painted again.
#[test]
fn a_grid_scrolled_in_steps_keeps_its_rows_and_paints_what_a_jump_there_paints() {
    let mut driven = grid_scrolled(&[]);
    let theme = driven.context.theme().clone();
    let rows = driven.context.find(&["grid", "$rows"]).unwrap();
    let mut offset = 0.0;
    // Three rows, half a row, a jump to where no row stays, three rows
    // there, and back to where the selected row shows.
    for next in [90.0, 105.0, 2_400_000.0, 2_400_090.0, 240.0] {
        let before = grid_rows(&driven, offset);
        driven.context.action(rows, Action::ScrollTo(next));
        let stats = driven.frame();
        let after = grid_rows(&driven, next);
        let came = after.iter().filter(|row| !before.contains(row)).count();
        let gone: Vec<_> = before.iter().filter(|row| !after.contains(row)).collect();
        assert!(came > 0, "at {next}");
        for (item, node) in &gone {
            assert!(driven.context.node(*node).is_none(), "row {item} at {next}");
            assert!(after.iter().all(|(other, _)| other != item), "row {item}");
        }
        assert_eq!(
            (stats.created, stats.removed),
            (6 * came, 6 * gone.len()),
            "at {next}"
        );
        let jumped = grid_scrolled(&[next]);
        assert_eq!(driven.context.scene(), jumped.context.scene(), "at {next}");
        let shown = driven.context.node(rows).unwrap().clip;
        assert!(
            driven.context.damage_regions().iter().any(|damage| {
                damage.x <= shown.x
                    && damage.y <= shown.y
                    && damage.x + damage.width >= shown.x + shown.width
                    && damage.y + damage.height >= shown.y + shown.height
            }),
            "at {next}: {:?}",
            driven.context.damage_regions()
        );
        offset = next;
    }
    let selected = driven.context.find(&["grid", "$rows", "item-12"]).unwrap();
    assert_eq!(row_fill(&driven, selected), theme.selection);
    let beside = driven.context.find(&["grid", "$rows", "item-13"]).unwrap();
    assert_eq!(row_fill(&driven, beside), theme.row_alternate);
}

#[test]
fn stable_selection_outlives_unrealized_nodes_and_reorder_preserves_anchor() {
    let mut driven = Driven::new(ROOT, lists(1000), list_view);
    let old_node = driven.context.find(&["list", "item-4"]).unwrap();
    driven.context.action(old_node, Action::Activate);
    driven.frame();
    let owner = driven.context.find(&["list"]).unwrap();
    let offset =
        |driven: &Driven<Lists>| driven.context.node(owner).unwrap().scroll.unwrap().offset;
    driven.context.action(owner, Action::ScrollTo(15000.0));
    driven.frame();
    assert!(driven.context.node(old_node).is_none());
    assert_eq!(driven.state().list.selected(), Some(ItemId(4)));
    assert_eq!(offset(&driven), 15000.0);
    // The row on top (500) is where the reversed model puts it.
    driven.state_mut().model.reverse = true;
    driven.frame();
    assert_eq!(offset(&driven), 499.0 * 30.0);
    assert_eq!(driven.state().list.selected(), Some(ItemId(4)));
    driven.state_mut().list.reveal(ItemId(4));
    driven.frame();
    assert_ne!(driven.context.find(&["list", "item-4"]).unwrap(), old_node);
    assert!(!driven.context.action(old_node, Action::Activate));
    driven.state_mut().model.count = 3;
    driven.frame();
    driven.frame();
    assert_eq!(driven.state().list.selected(), None);
    assert_eq!(offset(&driven), 0.0);
}

#[test]
fn a_list_at_the_top_stays_there_and_a_scrolled_one_keeps_its_view() {
    let mut driven = Driven::new(ROOT, lists(1000), list_view);
    let owner = driven.context.find(&["list"]).unwrap();
    let offset =
        |driven: &Driven<Lists>| driven.context.node(owner).unwrap().scroll.unwrap().offset;
    driven.frame();
    // A sort reversed at the top shows the new first rows.
    driven.state_mut().model.reverse = true;
    driven.frame();
    assert_eq!(offset(&driven), 0.0);
    // So does a feed with the newest first.
    driven.state_mut().model.count = 1005;
    driven.frame();
    assert_eq!(offset(&driven), 0.0);
    assert!(driven.context.find(&["list", "item-1004"]).is_some());
    // Scrolled down, what is inserted above leaves the view where it was.
    driven.context.action(owner, Action::ScrollTo(300.0));
    driven.frame();
    driven.state_mut().model.count = 1008;
    driven.frame();
    assert_eq!(offset(&driven), 390.0);
}

/// A page that scrolls, with a list whose lower part is below its edge and a
/// context menu around the list.
fn cut_off_list(state: &Lists, ui: &mut Ui<'_, Message<Lists>>) {
    ui.keyed("page", |ui| {
        ui.scroll(Style::default().height(Length::Px(500.0)), |ui| {
            ui.keyed("above", |ui| {
                ui.column(Style::default().height(Length::Px(300.0)), |_| {});
            });
            ui.keyed("area", |ui| {
                ui.context_menu(
                    &[MenuItem::new("Delete")],
                    Style::default(),
                    |_| act(|_: &mut Lists| {}),
                    |ui| list_view(state, ui),
                );
            });
        });
    });
}

const CUT_OFF_ROW: [&str; 4] = ["page", "area", "list", "item-3"];

#[test]
fn a_right_click_on_a_row_selects_it_before_the_menu_opens() {
    let mut driven = Driven::new(ROOT, lists(10), cut_off_list);
    let at = center(&driven.context, &CUT_OFF_ROW);
    assert!(driven.context.event(Event::ContextMenu(at)));
    driven.frame();
    assert_eq!(driven.state().list.selected(), Some(ItemId(3)));
    assert!(driven.context.find(&["page", "area", "$popup"]).is_some());
}

/// The row's menu takes the place of one that was open for the button.
#[test]
fn escape_leaves_the_focus_with_the_list_whose_row_was_right_clicked() {
    let mut driven = Driven::new(ROOT, lists(10), |state, ui| {
        ui.keyed("area", |ui| {
            ui.context_menu(
                &[MenuItem::new("Delete")],
                Style::default(),
                |_| act(|_: &mut Lists| {}),
                |ui| {
                    ui.keyed("name", |ui| ui.button("Name"));
                    list_view(state, ui);
                },
            );
        });
    });
    let name = driven.context.find(&["area", "name"]).unwrap();
    let list = driven.context.find(&["area", "list"]).unwrap();
    driven.context.action(name, Action::Focus);
    key(&mut driven, Key::ContextMenu);
    driven.frame();
    assert!(driven.context.find(&["area", "$popup"]).is_some());
    let row = center(&driven.context, &["area", "list", "item-3"]);
    driven.context.event(Event::ContextMenu(row));
    driven.frame();
    assert!(driven.context.find(&["area", "$popup"]).is_some());
    key(&mut driven, Key::Escape);
    driven.frame();
    assert_eq!(driven.context.find(&["area", "$popup"]), None);
    assert_eq!(driven.context.focused(), Some(list));
}

#[test]
fn a_press_in_a_partly_visible_list_selects_the_row_and_leaves_the_page_where_it_is() {
    let mut driven = Driven::new(ROOT, lists(10), cut_off_list);
    let page = driven.context.find(&["page"]).unwrap();
    let at = center(&driven.context, &CUT_OFF_ROW);
    driven.context.event(Event::pointer_moved(at));
    let offset = |driven: &Driven<Lists>| driven.context.node(page).unwrap().scroll.unwrap().offset;
    driven.context.event(Event::pointer_down());
    driven.frame();
    assert_eq!(offset(&driven), 0.0, "the press moved the page");
    driven.context.event(Event::pointer_up());
    driven.frame();
    assert_eq!(offset(&driven), 0.0, "the release moved the page");
    assert_eq!(driven.state().list.selected(), Some(ItemId(3)));
}

#[test]
fn text_matches_ignores_case_in_greek_too() {
    // A capital sigma lowercases by where it stands in the word, and what is
    // typed ends where the cell's word goes on.
    assert!(glassmere_core::text_matches("ΟΔΟΣΤΡΩΜΑ", "ΟΔΟΣ"));
    assert!(glassmere_core::text_matches("ΟΔΟΣ", "οδοσ"));
    assert!(glassmere_core::text_matches("οδος", "ΟΔΟΣ"));
}

#[test]
fn a_stored_width_that_is_not_a_number_falls_back_to_the_default() {
    let mut columns = glassmere_core::GridColumns::default();
    columns.widths.insert(0, f32::NAN);
    assert_eq!(columns.width(0, 100.0), 100.0);
}

#[test]
fn a_row_taller_than_the_view_is_revealed_from_its_top() {
    let items = (1..=20).map(|id| TreeItem::new(ItemId(id), "row"));
    let mut tree = TreeModel::new(items.collect()).unwrap();
    tree.set_row_height(ItemId(10), Some(500.0));
    let view = |state: &(TreeModel, ListState),
                ui: &mut Ui<'_, Message<(TreeModel, ListState)>>| {
        ui.keyed("tree", |ui| {
            ui.tree_view(&state.0, &state.1, options(), |_| act(|_| {}));
        });
    };
    let mut driven = Driven::new(ROOT, (tree, ListState::default()), view);
    driven.state_mut().1.select(Some(ItemId(10)));
    driven.frame();
    let list = driven.context.find(&["tree"]).unwrap();
    let offset = driven.context.node(list).unwrap().scroll.unwrap().offset;
    assert_eq!(offset, 9.0 * 30.0);
}

/// Forty top-level rows that each have a child.
fn forest() -> Trees {
    let items = (1..=40).flat_map(|id| {
        [
            TreeItem::new(ItemId(id), "folder"),
            TreeItem::new(ItemId(100 + id), "file").parent(ItemId(id)),
        ]
    });
    Trees {
        tree: TreeModel::new(items.collect()).unwrap(),
        list: ListState::default(),
    }
}

#[test]
fn expanding_a_row_far_from_the_selection_opens_that_row() {
    let mut driven = Driven::new(ROOT, forest(), tree_view);
    let list = driven.context.find(&["tree"]).unwrap();
    driven.context.action(list, Action::ScrollTo(600.0));
    driven.frame();
    let row = driven.context.find(&["tree", "item-25"]).unwrap();
    assert!(driven.context.action(row, Action::Expand));
    driven.frame();
    assert_eq!(driven.state().list.selected(), Some(ItemId(25)));
    assert_eq!(driven.state().tree.expanded(24), Some(true));
}

#[test]
fn keys_after_a_jump_to_a_far_parent_do_not_go_to_the_top() {
    let mut items = vec![
        TreeItem::new(ItemId(1), "first"),
        TreeItem::new(ItemId(2), "folder"),
    ];
    items.extend((3..=60).map(|id| TreeItem::new(ItemId(id), "file").parent(ItemId(2))));
    let mut tree = TreeModel::new(items).unwrap();
    tree.set_expanded(ItemId(2), true);
    let state = Trees {
        tree,
        list: ListState::default(),
    };
    let mut driven = Driven::new(ROOT, state, tree_view);
    driven.state_mut().list.select(Some(ItemId(50)));
    driven.frame();
    let list = driven.context.find(&["tree"]).unwrap();
    driven.context.action(list, Action::Focus);
    // Both arrive before the tree is declared again.
    key(&mut driven, Key::ArrowLeft);
    key(&mut driven, Key::ArrowDown);
    driven.frame();
    assert_eq!(driven.state().list.selected(), Some(ItemId(2)));
    driven.frame();
    assert_eq!(driven.state().list.selected(), Some(ItemId(3)));
}

#[test]
fn a_key_after_a_far_row_was_chosen_does_not_move_from_the_old_one() {
    let mut driven = Driven::new(ROOT, forest(), tree_view);
    driven.state_mut().list.select(Some(ItemId(1)));
    driven.frame();
    let list = driven.context.find(&["tree"]).unwrap();
    driven.context.action(list, Action::ScrollTo(600.0));
    driven.frame();
    let row = driven.context.find(&["tree", "item-25"]).unwrap();
    driven.context.action(row, Action::Activate);
    key(&mut driven, Key::ArrowDown);
    driven.frame();
    assert_eq!(driven.state().list.selected(), Some(ItemId(25)));
    driven.frame();
    assert_eq!(driven.state().list.selected(), Some(ItemId(26)));
}

/// `keys` with a frame after each, then without one between them.
fn paced<S: 'static>(mut start: impl FnMut() -> Driven<S>, keys: &[Key]) -> [Driven<S>; 2] {
    [true, false].map(|frames| {
        let mut driven = start();
        for &each in keys {
            key(&mut driven, each);
            if frames {
                driven.frame();
            }
        }
        for _ in keys {
            driven.frame();
        }
        driven
    })
}

/// A list knows the rows around the selected one, and no others until it is
/// declared again.
#[test]
fn a_key_after_a_jump_goes_on_from_the_row_the_jump_led_to() {
    let start = |selected: Option<u64>| {
        let mut driven = Driven::new(ROOT, lists(1000), list_view);
        driven.state_mut().list.select(selected.map(ItemId));
        driven.frame();
        let list = driven.context.find(&["list"]).unwrap();
        driven.context.action(list, Action::Focus);
        driven
    };
    let (up, down) = (Key::ArrowUp, Key::ArrowDown);
    for (selected, keys, row) in [
        (Some(500), &[Key::End, up, Key::Enter][..], 998),
        (Some(500), &[Key::Home, down, Key::Enter], 1),
        (Some(500), &[Key::PageDown, Key::PageDown, Key::Enter], 520),
        (Some(500), &[down, down, Key::PageDown, Key::Enter], 512),
        // With nothing selected, the first step up leads to the last row.
        (None, &[up, Key::Enter], 999),
    ] {
        for driven in paced(|| start(selected), keys) {
            assert_eq!(driven.state().list.selected(), Some(ItemId(row)));
            assert_eq!(driven.state().activated, [ItemId(row)]);
        }
    }
}

#[test]
fn a_key_after_one_that_opens_or_closes_a_row_goes_by_the_rows_there_are_then() {
    let start = || {
        let mut driven = Driven::new(ROOT, forest(), tree_view);
        driven.state_mut().list.select(Some(ItemId(1)));
        driven.frame();
        let tree = driven.context.find(&["tree"]).unwrap();
        driven.context.action(tree, Action::Focus);
        driven
    };
    for driven in paced(start, &[Key::ArrowRight, Key::ArrowDown]) {
        assert_eq!(driven.state().list.selected(), Some(ItemId(101)));
    }
    for driven in paced(start, &[Key::Space, Key::ArrowLeft, Key::ArrowDown]) {
        assert_eq!(driven.state().list.selected(), Some(ItemId(2)));
    }
    // Space opens the row that the key before it led to.
    for driven in paced(start, &[Key::ArrowDown, Key::Space, Key::ArrowDown]) {
        assert_eq!(driven.state().list.selected(), Some(ItemId(102)));
    }
}

#[test]
fn a_context_menu_over_a_focused_list_has_the_arrows_and_enter() {
    let mut driven = Driven::new(ROOT, lists(10), |state, ui| {
        let items = [MenuItem::new("Open"), MenuItem::new("Delete")];
        let pick = |_| act(|s: &mut Lists| s.activated.push(ItemId(99)));
        ui.context_menu(&items, Style::default(), pick, |ui| {
            ui.keyed("list", |ui| {
                ui.virtual_list(&state.model, &state.list, options(), list_msg);
            });
        });
    });
    key(&mut driven, Key::Tab);
    driven.frame();
    assert!(driven.context.focused().is_some());
    key(&mut driven, Key::ContextMenu);
    driven.frame();
    key(&mut driven, Key::ArrowDown);
    key(&mut driven, Key::Enter);
    driven.frame();
    // The menu's pick, and no row of the list was selected or activated.
    assert_eq!(driven.state().activated, [ItemId(99)]);
    assert_eq!(driven.state().list.selected(), None);
}

/// Rows inside an area that hears their keys, and everything sent, in order.
struct Heard {
    table: Table,
    sent: Vec<String>,
}

fn heard_view(grid: bool) -> impl Fn(&Heard, &mut Ui<'_, Message<Heard>>) {
    move |state, ui| {
        let area = AreaBuilder::new(EventArea::keyboard())
            .on_event(|_| Some(act(|s: &mut Heard| s.sent.push("area".into()))));
        let on = |message: GridMsg| {
            act(move |s: &mut Heard| {
                s.table.grid.apply(&message);
                s.sent.push(format!("{message:?}"));
            })
        };
        ui.keyed("area", |ui| {
            ui.event_area(Style::default(), area, |ui| {
                ui.keyed("rows", |ui| {
                    if grid {
                        ui.data_grid(&state.table, &state.table.grid, options(), on);
                    } else {
                        ui.virtual_list(&state.table, &state.table.grid.rows, options(), on);
                    }
                });
            });
        });
    }
}

fn heard(grid: bool, selected: u64) -> Driven<Heard> {
    let column = GridColumn {
        label: "ID".into(),
        width: 120.0,
        sortable: false,
        editor: None,
        filterable: false,
    };
    let table = Table {
        rows: model(20),
        columns: vec![column],
        grid: GridState::default(),
    };
    let state = Heard {
        table,
        sent: Vec::new(),
    };
    let mut driven = Driven::new(ROOT, state, heard_view(grid));
    driven
        .state_mut()
        .table
        .grid
        .rows
        .select(Some(ItemId(selected)));
    driven.frame();
    let path: &[&str] = if grid {
        &["area", "rows", "$rows"]
    } else {
        &["area", "rows"]
    };
    let rows = driven.context.find(path).unwrap();
    assert!(driven.context.action(rows, Action::Focus));
    driven.frame();
    driven
}

// A page turn: the application replaces the rows, and the key is still held.
#[test]
fn a_key_after_a_lost_selection_is_sent_after_the_area_around_the_list() {
    for grid in [false, true] {
        let mut driven = heard(grid, 15);
        driven.state_mut().table.rows.count = 10;
        driven.frame();
        assert!(driven.state().sent.is_empty(), "{:?}", driven.state().sent);
        key(&mut driven, Key::ArrowDown);
        driven.frame();
        assert_eq!(
            driven.state().sent,
            ["Deselect", "area", "Select(ItemId(0))"],
            "grid: {grid}"
        );
    }
}

#[test]
fn a_key_after_an_activated_row_is_sent_after_the_area_around_the_grid() {
    let mut driven = heard(true, 3);
    key(&mut driven, Key::Enter);
    driven.frame();
    assert_eq!(driven.state().sent, ["area"]);
    key(&mut driven, Key::ArrowDown);
    driven.frame();
    assert_eq!(
        driven.state().sent,
        ["area", "Activate(ItemId(3))", "area", "Select(ItemId(4))"]
    );
}
