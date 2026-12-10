//! The accent bar that marks a selected row of a list, tree or grid and the
//! accent underline of the selected tab of the default tab look: where they
//! are painted, in both reading directions, clear of the focus ring, and that
//! nothing else gets one.
use glassmere_core::{
    Action, CellEditor, Context, Direction, Edges, Event, GridColumn, GridModel, GridState, ItemId,
    Key, ListModel, ListState, Modifiers, MonospaceMeasurer, SortDirection, Style, Tab, TabStyle,
    Theme, TreeItem, TreeModel, Ui, VirtualListOptions,
};
use glassmere_scene::{Color, Primitive, Rect, Size};

/// An accent no other part of the theme has, so that the bars can be told
/// from the focus ring, which is the accent in the built-in themes, and a
/// focus ring colour of its own.
const MARK: Color = Color(255, 0, 255, 255);
const RING: Color = Color(0, 255, 0, 255);
const SIZE: Size = Size::new(400.0, 300.0);

fn context(direction: Direction) -> Context {
    let mut context = Context::new();
    let mut theme = Theme::dark();
    theme.accent = MARK;
    theme.focus = RING;
    context.set_theme(theme);
    context.set_direction(direction);
    context
}

/// The quads drawn in `color`.
fn quads(context: &Context, color: Color) -> Vec<Rect> {
    context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Quad { rect, color: c, .. } if *c == color => Some(*rect),
            _ => None,
        })
        .collect()
}

/// The quads drawn in the accent.
fn marks(context: &Context) -> Vec<Rect> {
    quads(context, MARK)
}

fn press(context: &mut Context, key: Key) {
    context.event(Event::KeyDown {
        key,
        modifiers: Modifiers::default(),
        repeat: false,
    });
}

/// Whether the rectangles share some area.
fn overlap(a: Rect, b: Rect) -> bool {
    let shared = a.intersect(b);
    shared.width > 0.0 && shared.height > 0.0
}

fn bounds(context: &Context, path: &[&str]) -> Rect {
    context.node(context.find(path).unwrap()).unwrap().bounds
}

/// Where the bar of a row `row` is drawn in a direction: 2 px wide, 3 px in
/// from its start edge and 6 px from its top and bottom.
fn bar(row: Rect, direction: Direction) -> Rect {
    Rect {
        x: if direction == Direction::Rtl {
            row.x + row.width - 5.0
        } else {
            row.x + 3.0
        },
        y: row.y + 6.0,
        width: 2.0,
        height: row.height - 12.0,
    }
}

fn rows(count: u64) -> TreeModel {
    TreeModel::new(
        (0..count)
            .map(|id| TreeItem::new(ItemId(id), format!("Row {id}")))
            .collect(),
    )
    .unwrap()
}

fn model() -> TreeModel {
    rows(3)
}

fn selecting(id: Option<u64>) -> ListState {
    let mut state = ListState::default();
    state.select(id.map(ItemId));
    state
}

fn list(context: &mut Context, selected: Option<u64>) {
    let (model, state) = (model(), selecting(selected));
    context.run(SIZE, &mut MonospaceMeasurer, |ui: &mut Ui<'_>| {
        ui.keyed("list", |ui| {
            ui.virtual_list(&model, &state, VirtualListOptions::default(), |_| ());
        });
    });
}

#[test]
fn a_selected_row_has_a_bar_on_its_start_edge() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let mut context = context(direction);
        list(&mut context, Some(1));
        let row = bounds(&context, &["list", "item-1"]);
        assert_eq!(marks(&context), [bar(row, direction)], "{direction:?}");
    }
}

#[test]
fn the_bar_moves_with_the_selection_and_goes_with_it() {
    let mut context = context(Direction::Ltr);
    list(&mut context, Some(1));
    list(&mut context, Some(2));
    let row = bounds(&context, &["list", "item-2"]);
    assert_eq!(marks(&context), [bar(row, Direction::Ltr)]);
    list(&mut context, None);
    assert_eq!(marks(&context), []);
}

#[test]
fn a_hovered_or_current_row_has_no_bar() {
    let mut context = context(Direction::Ltr);
    list(&mut context, None);
    let row = bounds(&context, &["list", "item-0"]);
    context.event(Event::pointer_moved(glassmere_scene::Point {
        x: row.x + row.width / 2.0,
        y: row.y + row.height / 2.0,
    }));
    context.event(Event::KeyDown {
        key: Key::Tab,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    list(&mut context, None);
    assert!(context.focused().is_some(), "a row has the keyboard");
    assert_eq!(marks(&context), []);
}

#[test]
fn a_focused_list_draws_its_ring_clear_of_the_bar() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let mut context = context(direction);
        list(&mut context, Some(1));
        context.event(Event::KeyDown {
            key: Key::Tab,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        list(&mut context, Some(1));
        let ring = context
            .scene()
            .primitives
            .iter()
            .filter_map(|primitive| match primitive {
                Primitive::Quad { rect, color, .. } if *color == RING => Some(*rect),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(!ring.is_empty(), "the list shows its ring");
        let [mark] = marks(&context)[..] else {
            panic!("one bar");
        };
        for edge in ring {
            let overlap = mark.intersect(edge);
            assert!(
                overlap.width <= 0.0 || overlap.height <= 0.0,
                "{direction:?}: the ring {edge:?} covers the bar {mark:?}"
            );
        }
    }
}

#[test]
fn a_tree_row_has_its_bar_at_the_edge_of_the_row_not_of_its_text() {
    let mut context = context(Direction::Ltr);
    let mut tree = TreeModel::new(vec![
        TreeItem::new(ItemId(1), "src"),
        TreeItem::new(ItemId(2), "main.rs").parent(ItemId(1)),
    ])
    .unwrap();
    tree.expand_many([ItemId(1)]);
    let state = selecting(Some(2));
    context.run(SIZE, &mut MonospaceMeasurer, |ui: &mut Ui<'_>| {
        ui.keyed("tree", |ui| {
            ui.tree_view(&tree, &state, VirtualListOptions::default(), |_| ());
        });
    });
    let row = bounds(&context, &["tree", "item-2"]);
    assert_eq!(marks(&context), [bar(row, Direction::Ltr)]);
}

struct Table(TreeModel, Vec<GridColumn>);

impl ListModel for Table {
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

impl GridModel for Table {
    fn columns(&self) -> &[GridColumn] {
        &self.1
    }
    fn cell(&self, row: usize, column: usize) -> String {
        format!("{row}.{column}")
    }
    fn sort(&mut self, _: usize, _: SortDirection) -> bool {
        false
    }
}

#[test]
fn a_grid_marks_the_selected_row_not_a_cell() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let mut context = context(direction);
        let table = Table(
            model(),
            vec![GridColumn::new("A", 120.0), GridColumn::new("B", 120.0)],
        );
        let mut state = GridState::default();
        state.rows.select(Some(ItemId(1)));
        context.run(SIZE, &mut MonospaceMeasurer, |ui: &mut Ui<'_>| {
            ui.keyed("grid", |ui| {
                ui.data_grid(&table, &state, VirtualListOptions::default(), |_| ());
            });
        });
        let row = bounds(&context, &["grid", "$rows", "item-1"]);
        assert_eq!(marks(&context), [bar(row, direction)], "{direction:?}");
    }
}

/// The editor of the selected row of a grid.
const EDITOR: [&str; 7] = [
    "grid",
    "$rows",
    "item-1",
    "$cells",
    "$scrolling",
    "$strip",
    "$edit",
];

fn editable_grid(context: &mut Context) {
    let table = Table(
        model(),
        vec![
            GridColumn::new("A", 120.0).editor(CellEditor::Text),
            GridColumn::new("B", 120.0).editor(CellEditor::Text),
        ],
    );
    let mut state = GridState::default();
    state.rows.select(Some(ItemId(1)));
    context.run(SIZE, &mut MonospaceMeasurer, |ui: &mut Ui<'_>| {
        ui.keyed("grid", |ui| {
            ui.data_grid(&table, &state, VirtualListOptions::default(), |_| ());
        });
    });
}

/// A grid with row 1 selected, its rows focused, and the editor opened with
/// F2 on the cell the cursor is in, after `moves` presses of Right.
fn editing(direction: Direction, moves: usize) -> Context {
    let mut context = context(direction);
    editable_grid(&mut context);
    press(&mut context, Key::Tab);
    editable_grid(&mut context);
    for _ in 0..moves {
        press(&mut context, Key::ArrowRight);
        editable_grid(&mut context);
    }
    let row = bounds(&context, &["grid", "$rows", "item-1"]);
    assert_eq!(marks(&context), [bar(row, direction)], "before the edit");
    press(&mut context, Key::F2);
    editable_grid(&mut context);
    editable_grid(&mut context);
    let editor = context.find(&EDITOR).expect("the editor is open");
    assert_eq!(context.focused(), Some(editor), "and has the keyboard");
    context
}

#[test]
fn the_editor_of_the_first_column_has_no_bar_in_it_and_keeps_its_ring() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let context = editing(direction, 0);
        let field = bounds(&context, &EDITOR);
        assert_eq!(
            context
                .node(context.find(&EDITOR).unwrap())
                .unwrap()
                .semantics
                .label,
            "A"
        );
        let row = bounds(&context, &["grid", "$rows", "item-1"]);
        assert!(
            overlap(field, bar(row, direction)),
            "the editor is at the bar"
        );
        assert_eq!(marks(&context), [], "{direction:?}: a bar in the editor");
        let ring = quads(&context, RING);
        assert!(!ring.is_empty(), "{direction:?}: the editor has its ring");
        assert!(
            ring.iter().all(|edge| overlap(*edge, field)),
            "{direction:?}"
        );
    }
}

#[test]
fn an_editor_in_another_column_leaves_the_bar_where_it_is() {
    let context = editing(Direction::Ltr, 1);
    let field = bounds(&context, &EDITOR);
    assert_eq!(
        context
            .node(context.find(&EDITOR).unwrap())
            .unwrap()
            .semantics
            .label,
        "B"
    );
    let row = bounds(&context, &["grid", "$rows", "item-1"]);
    assert_eq!(marks(&context), [bar(row, Direction::Ltr)]);
    assert!(!overlap(field, bar(row, Direction::Ltr)));
}

/// What a row of `custom_rows` holds.
type Content = dyn Fn(&mut Ui<'_>);

/// A list of `model` that is `height` tall, each row holding `content` `inset`
/// px from the row's start.
fn custom_rows(
    context: &mut Context,
    model: &TreeModel,
    state: &ListState,
    height: f32,
    inset: f32,
    content: &Content,
) {
    let options = VirtualListOptions {
        height,
        ..VirtualListOptions::default()
    };
    context.run(SIZE, &mut MonospaceMeasurer, |ui: &mut Ui<'_>| {
        ui.keyed("list", |ui| {
            ui.virtual_list_with(
                model,
                state,
                options.clone(),
                |_| (),
                |ui, _, _, _| {
                    ui.keyed("r", |ui| {
                        ui.row(
                            Style::default()
                                .width(glassmere_core::Length::Percent(1.0))
                                .padding_sides(Edges::new(0.0, 0.0, 0.0, inset)),
                            |ui| content(ui),
                        );
                    });
                },
            );
        });
    });
}

fn text_field(ui: &mut Ui<'_>) {
    ui.keyed("field", |ui| {
        ui.text_input("Name", "text", |_| ());
    });
}

/// A list of three rows, each a text field `inset` px from the row's start.
fn fields(context: &mut Context, inset: f32) {
    custom_rows(
        context,
        &model(),
        &selecting(Some(1)),
        VirtualListOptions::default().height,
        inset,
        &text_field,
    );
}

#[test]
fn a_field_with_the_keyboard_hides_the_bar_only_where_it_covers_it() {
    for (inset, covered) in [(0.0, true), (6.0, false)] {
        let mut context = context(Direction::Ltr);
        fields(&mut context, inset);
        let row = bounds(&context, &["list", "item-1"]);
        assert_eq!(
            marks(&context),
            [bar(row, Direction::Ltr)],
            "{inset}: no focus"
        );
        let field = context.find(&["list", "item-1", "r", "field"]);
        let field = field.unwrap_or_else(|| panic!("{inset}: no field"));
        context.action(field, Action::Focus);
        fields(&mut context, inset);
        assert_eq!(context.focused(), Some(field), "{inset}");
        let expected = if covered {
            vec![]
        } else {
            vec![bar(row, Direction::Ltr)]
        };
        assert_eq!(
            marks(&context),
            expected,
            "{inset}: the field has the keyboard"
        );
        // A field in another row has no say.
        let other = context.find(&["list", "item-2", "r", "field"]).unwrap();
        context.action(other, Action::Focus);
        fields(&mut context, inset);
        assert_eq!(
            marks(&context),
            [bar(row, Direction::Ltr)],
            "{inset}: another row"
        );
    }
}

#[test]
fn a_control_that_is_not_a_field_never_hides_the_bar() {
    let mut context = context(Direction::Ltr);
    let (model, state) = (model(), selecting(Some(1)));
    let button = |ui: &mut Ui<'_>| {
        ui.keyed("go", |ui| {
            ui.button("Go");
        });
    };
    let declare = |context: &mut Context| {
        custom_rows(context, &model, &state, 320.0, 0.0, &button);
    };
    declare(&mut context);
    let row = bounds(&context, &["list", "item-1"]);
    let go = context.find(&["list", "item-1", "r", "go"]).unwrap();
    assert!(
        overlap(
            bounds(&context, &["list", "item-1", "r", "go"]),
            bar(row, Direction::Ltr)
        ),
        "the button is at the bar"
    );
    context.action(go, Action::Focus);
    declare(&mut context);
    assert_eq!(context.focused(), Some(go));
    assert_eq!(marks(&context), [bar(row, Direction::Ltr)]);
}

/// Whether the damage of the latest frame holds `area` in one rectangle.
fn damaged(context: &Context, area: Rect) -> bool {
    context.damage_regions().iter().any(|region| {
        region.x <= area.x
            && region.y <= area.y
            && region.x + region.width >= area.x + area.width
            && region.y + region.height >= area.y + area.height
    })
}

#[test]
fn a_row_scrolled_part_way_out_of_view_is_still_under_its_field() {
    // The list's height and how far it is scrolled to once the field has the
    // keyboard: row 1 is cut by the top of the list, then by its bottom.
    for (height, offset) in [(84.0, 40.0), (44.0, 0.0)] {
        let mut context = context(Direction::Ltr);
        let (model, mut state) = (rows(8), selecting(Some(1)));
        let declare = |context: &mut Context, state: &ListState| {
            custom_rows(context, &model, state, height, 0.0, &text_field);
        };
        declare(&mut context, &state);
        declare(&mut context, &state);
        let row = bounds(&context, &["list", "item-1"]);
        assert_eq!(marks(&context), [bar(row, Direction::Ltr)], "{height}");
        // Focus scrolls the field into view; the row is cut after that.
        let field = context.find(&["list", "item-1", "r", "field"]).unwrap();
        context.action(field, Action::Focus);
        declare(&mut context, &state);
        assert_eq!(context.focused(), Some(field), "{height}");
        state.scroll_to(offset);
        declare(&mut context, &state);
        assert_eq!(context.focused(), Some(field), "{height}: scrolled");
        let list = bounds(&context, &["list"]);
        let bar = bar(bounds(&context, &["list", "item-1"]), Direction::Ltr);
        let seen = bar.intersect(list);
        assert!(
            seen.height > 0.0 && seen.height < bar.height,
            "{height}: the list cuts the bar: {bar:?} in {list:?}"
        );
        assert_eq!(marks(&context), [], "{height}: a bar over the field");
    }
}

#[test]
fn the_bar_comes_and_goes_with_the_editor_and_its_area_is_damaged_each_time() {
    let mut context = context(Direction::Ltr);
    editable_grid(&mut context);
    press(&mut context, Key::Tab);
    editable_grid(&mut context);
    let row = bounds(&context, &["grid", "$rows", "item-1"]);
    let bar = bar(row, Direction::Ltr);
    assert_eq!(marks(&context), [bar], "before the edit");
    // The frame that takes the bar away damages where it was, and so does the
    // one that brings it back.
    for (key, shown) in [(Key::F2, false), (Key::Escape, true)] {
        press(&mut context, key);
        let changed = (0..4).any(|_| {
            editable_grid(&mut context);
            (marks(&context) == [bar]) == shown
        });
        assert!(changed, "{key:?}: the bar never changed");
        assert!(damaged(&context, bar), "{key:?}: {bar:?}");
    }
}

fn tabs(context: &mut Context, selected: usize, styles: Option<&TabStyle>, width: f32) {
    let tabs = [
        Tab::new("Files"),
        Tab::closable("Notes"),
        Tab::new("Search"),
        Tab::new("Settings"),
        Tab::new("Extensions"),
    ];
    context.run(SIZE, &mut MonospaceMeasurer, |ui: &mut Ui<'_>| {
        ui.keyed("box", |ui| {
            ui.container(
                Style::default().width(glassmere_core::Length::Px(width)),
                |ui| {
                    ui.keyed("tabs", |ui| match styles {
                        Some(styles) => ui.tabs_styled(selected, &tabs, styles, |_| (), |_, _| ()),
                        None => ui.tabs(selected, &tabs, |_| (), |_, _| ()),
                    });
                },
            );
        });
    });
}

/// The underline of `tab`: its width less a corner's room on
/// each side, along its bottom edge.
fn underline(tab: Rect) -> Rect {
    Rect {
        x: tab.x + 6.0,
        y: tab.y + tab.height - 3.0,
        width: tab.width - 12.0,
        height: 3.0,
    }
}

#[test]
fn the_selected_tab_has_an_underline_inside_its_box() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        for selected in [0, 1] {
            let mut context = context(direction);
            tabs(&mut context, selected, None, 400.0);
            let tab = bounds(&context, &["box", "tabs", "$strip", &selected.to_string()]);
            assert_eq!(
                marks(&context),
                [underline(tab)],
                "{direction:?} {selected}"
            );
        }
    }
}

#[test]
fn a_focused_selected_tab_has_its_ring_over_the_underline() {
    let mut context = context(Direction::Ltr);
    tabs(&mut context, 1, None, 400.0);
    press(&mut context, Key::Tab);
    tabs(&mut context, 1, None, 400.0);
    let path = ["box", "tabs", "$strip", "1"];
    assert_eq!(context.focused(), context.find(&path), "the selected tab");
    assert_eq!(marks(&context), [underline(bounds(&context, &path))]);
    // The tab is rounded, so its ring is a stroked path.
    let primitives = &context.scene().primitives;
    let line = primitives
        .iter()
        .position(|primitive| matches!(primitive, Primitive::Quad { color, .. } if *color == MARK));
    let ring = primitives.iter().position(|primitive| {
        matches!(primitive, Primitive::Path { stroke: Some(stroke), .. } if stroke.color == RING)
    });
    let (line, ring) = (line.unwrap(), ring.expect("the ring"));
    assert!(line < ring, "the ring is drawn over the underline");
}

#[test]
fn the_underline_of_a_closable_tab_stops_short_of_its_close_button() {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let mut context = context(direction);
        tabs(&mut context, 1, None, 400.0);
        let close = bounds(&context, &["box", "tabs", "$strip", "$close-1"]);
        let [mark] = marks(&context)[..] else {
            panic!("one underline");
        };
        let overlap = mark.intersect(close);
        assert!(
            overlap.width <= 0.0 || overlap.height <= 0.0,
            "{direction:?}: {mark:?} over {close:?}"
        );
    }
}

#[test]
fn a_strip_that_scrolls_underlines_only_the_selected_tab() {
    let mut context = context(Direction::Ltr);
    tabs(&mut context, 4, None, 220.0);
    assert!(
        bounds(&context, &["box", "tabs", "$strip", "0"]).x < 0.0,
        "the strip scrolled"
    );
    let tab = bounds(&context, &["box", "tabs", "$strip", "4"]);
    assert_eq!(marks(&context), [underline(tab)]);
}

#[test]
fn a_tab_style_of_the_applications_own_gets_no_underline() {
    let mut context = context(Direction::Ltr);
    let styles = TabStyle::new(Style::default(), Style::default());
    tabs(&mut context, 0, Some(&styles), 400.0);
    assert_eq!(marks(&context), []);
}
