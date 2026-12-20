//! `GridModel::column_align` and `GridModel::cell_style`: where the text of a
//! column sits in its header, body and footer, and what a cell looks like.

mod support;

use glassmere_core::app::Action as Message;
use glassmere_core::{
    Action, CellEditor, CellStyle, Context, Direction, Event, GridColumn, GridModel, GridMsg,
    GridState, ItemId, Key, ListModel, MIN_TEXT_CONTRAST, Modifiers, Role, SortDirection, Theme,
    Ui, VirtualListOptions,
};
use glassmere_scene::{Color, Primitive, Rect, Size, TextAlign};
use std::collections::HashMap;
use support::{Driven, act, labelled};

const ROOT: Size = Size::new(900.0, 500.0);
/// The padding of a cell.
const PAD: f32 = 6.0;
/// A colour no theme has.
const RED: Color = Color(220, 38, 38, 255);

struct Prices {
    columns: Vec<GridColumn>,
    aligns: [TextAlign; 3],
    styles: HashMap<(usize, usize), CellStyle>,
    texts: HashMap<(usize, usize), String>,
    /// What `row_revision` answers, if it answers.
    revisions: Option<Vec<u64>>,
}

impl ListModel for Prices {
    fn len(&self) -> usize {
        20
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        Some(id.0 as usize).filter(|index| *index < 20)
    }
    fn label(&self, index: usize) -> String {
        format!("name {index}")
    }
    fn row_revision(&self, index: usize) -> Option<u64> {
        self.revisions.as_ref().map(|revisions| revisions[index])
    }
}

impl GridModel for Prices {
    fn columns(&self) -> &[GridColumn] {
        &self.columns
    }
    fn cell(&self, row: usize, column: usize) -> String {
        self.texts
            .get(&(row, column))
            .cloned()
            .unwrap_or_else(|| match column {
                0 => format!("name {row}"),
                1 => format!("{}", 100 + row),
                _ => format!("note {row}"),
            })
    }
    fn sort(&mut self, _: usize, _: SortDirection) -> bool {
        false
    }
    fn footer(&self) -> Vec<Vec<String>> {
        vec![vec!["Total".into(), "9999".into(), "end".into()]]
    }
    fn column_align(&self, column: usize) -> TextAlign {
        self.aligns[column]
    }
    fn cell_style(&self, row: usize, column: usize) -> CellStyle {
        self.styles.get(&(row, column)).cloned().unwrap_or_default()
    }
}

struct Table {
    model: Prices,
    grid: GridState,
}

fn grid_msg(message: GridMsg) -> Message<Table> {
    act(move |s: &mut Table| s.grid.apply(&message))
}

fn view(state: &Table, ui: &mut Ui<'_, Message<Table>>) {
    ui.keyed("grid", |ui| {
        ui.data_grid(
            &state.model,
            &state.grid,
            VirtualListOptions::default(),
            grid_msg,
        );
    });
}

fn table() -> Table {
    Table {
        model: Prices {
            columns: vec![
                GridColumn::new("Name", 140.0).editor(CellEditor::Text),
                GridColumn::new("Qty", 120.0).editor(CellEditor::Text),
                GridColumn::new("Note", 140.0),
            ],
            aligns: [TextAlign::Start, TextAlign::End, TextAlign::Center],
            styles: HashMap::new(),
            texts: HashMap::new(),
            revisions: None,
        },
        grid: GridState::default(),
    }
}

struct App {
    driven: Driven<Table>,
}

impl App {
    fn new() -> Self {
        Self::with(Context::new(), table())
    }

    fn with(context: Context, table: Table) -> Self {
        let mut driven = Driven::in_context(context, ROOT, table, view);
        // The first declaration learned the width, the second uses it.
        for _ in 0..2 {
            driven.state_mut();
            driven.frame();
        }
        Self { driven }
    }

    /// Declares until a model giving revisions is kept rows of. What a row is
    /// declared from includes where its model is, so it must stay where it is:
    /// call this on the app that the test keeps.
    fn settle(&mut self) {
        for _ in 0..3 {
            self.state();
            self.driven.frame();
        }
    }

    fn state(&mut self) -> &mut Table {
        self.driven.state_mut()
    }

    fn frame(&mut self) {
        self.driven.frame();
        self.driven.frame();
    }

    fn apply(&mut self, message: GridMsg) {
        self.state().grid.apply(&message);
        self.frame();
    }

    /// Selects `row`, gives the rows the keyboard and puts the cursor on `column`.
    fn select(&mut self, row: u64, column: usize) {
        let rows = self.driven.context.find(&["grid", "$rows"]).unwrap();
        self.driven.context.action(rows, Action::Focus);
        self.state().grid.rows.select(Some(ItemId(row)));
        self.frame();
        for _ in 0..column {
            self.key(Key::ArrowRight);
        }
    }

    fn key(&mut self, key: Key) {
        self.driven.context.event(Event::KeyDown {
            key,
            modifiers: Modifiers::default(),
            repeat: false,
        });
        self.frame();
    }

    /// Where the text `text` is drawn: its start, its end and the colour.
    fn text(&self, text: &str) -> (f32, f32, Color) {
        let drawn = self
            .driven
            .context
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::Text {
                    rect,
                    text: shown,
                    font_size,
                    color,
                } if shown == text => Some((rect, *font_size, *color)),
                Primitive::StyledText {
                    rect,
                    text: shown,
                    style,
                    color,
                } if shown == text => Some((rect, style.font_size, *color)),
                _ => None,
            });
        let (rect, size, color) = drawn.unwrap_or_else(|| panic!("{text:?} is not drawn"));
        let width = text.chars().count() as f32 * size * 0.6;
        (rect.x, rect.x + width, color)
    }

    /// The bounds of the body cell that says `text`.
    fn cell(&self, text: &str) -> Rect {
        labelled(&self.driven.context, Role::Cell, text)
    }

    /// The quads drawn exactly over `rect`.
    fn fills(&self, rect: Rect) -> Vec<(usize, Color)> {
        self.driven
            .context
            .scene()
            .primitives
            .iter()
            .enumerate()
            .filter_map(|(at, primitive)| match primitive {
                Primitive::Quad {
                    rect: quad, color, ..
                } if *quad == rect => Some((at, *color)),
                _ => None,
            })
            .collect()
    }

    /// The colour a body cell is filled with, if it is.
    fn fill(&self, text: &str) -> Option<Color> {
        self.fills(self.cell(text)).last().map(|(_, color)| *color)
    }
}

fn near(a: f32, b: f32, what: &str) {
    assert!((a - b).abs() < 0.01, "{what}: {a} against {b}");
}

/// Checks that each column's header, body and footer text share an edge: the
/// start of the first, the end of the second and the middle of the third.
fn lined_up(app: &App, labels: [&str; 3]) {
    let [name, qty, note] = labels;

    let body = app.cell("name 0");
    let at = |text| app.text(text);
    near(at(name).0, body.x + PAD, "the header of a start column");
    near(at("name 0").0, body.x + PAD, "the body of a start column");
    near(at("Total").0, body.x + PAD, "the footer of a start column");

    let body = app.cell("100");
    near(
        at(qty).1,
        body.x + body.width - PAD,
        "the header of an end column",
    );
    near(
        at("100").1,
        body.x + body.width - PAD,
        "the body of an end column",
    );
    near(
        at("9999").1,
        body.x + body.width - PAD,
        "the footer of an end column",
    );

    let body = app.cell("note 0");
    let middle = |text| (at(text).0 + at(text).1) / 2.0;
    near(
        middle(note),
        body.x + body.width / 2.0,
        "the header of a centred column",
    );
    near(
        middle("note 0"),
        body.x + body.width / 2.0,
        "the body of a centred column",
    );
    near(
        middle("end"),
        body.x + body.width / 2.0,
        "the footer of a centred column",
    );
}

#[test]
fn text_lines_up_in_the_header_body_and_footer_of_a_column() {
    let app = App::new();
    lined_up(&app, ["Name", "Qty", "Note"]);
}

#[test]
fn a_sort_arrow_does_not_move_the_end_of_the_label() {
    let mut app = App::new();
    app.apply(GridMsg::Sort(1, SortDirection::Ascending));
    lined_up(&app, ["Name", "↑ Qty", "Note"]);
    app.apply(GridMsg::Sort(1, SortDirection::Descending));
    lined_up(&app, ["Name", "↓ Qty", "Note"]);
    // A start column keeps its arrow after the label.
    app.apply(GridMsg::Sort(0, SortDirection::Ascending));
    lined_up(&app, ["Name ↑", "Qty", "Note"]);
}

#[test]
fn text_lines_up_in_frozen_columns_after_a_resize_and_after_a_move() {
    let mut app = App::new();
    app.state().grid.columns.frozen = 2;
    app.frame();
    lined_up(&app, ["Name", "Qty", "Note"]);

    app.apply(GridMsg::ResizeColumn(1, 200.0));
    assert_eq!(app.cell("100").width, 200.0);
    lined_up(&app, ["Name", "Qty", "Note"]);

    app.apply(GridMsg::MoveColumn(vec![2, 1, 0]));
    assert!(app.cell("note 0").x < app.cell("100").x);
    lined_up(&app, ["Name", "Qty", "Note"]);
}

#[test]
fn the_resize_handle_stays_at_the_end_of_an_aligned_header() {
    let app = App::new();
    let context = &app.driven.context;
    for (column, key) in [(0, "0"), (1, "1")] {
        let sizer = context
            .find(&[
                "grid",
                "$header",
                "$scrolling",
                "$strip",
                key,
                "$cell",
                "$size",
            ])
            .unwrap();
        let sizer = context.node(sizer).unwrap().bounds;
        let body = app.cell(["name 0", "100"][column]);
        near(sizer.x + sizer.width, body.x + body.width, "the handle");
        assert_eq!(sizer.width, 5.0);
    }
}

#[test]
fn an_end_column_mirrors_in_a_right_to_left_window() {
    let mut context = Context::new();
    context.set_direction(Direction::Rtl);
    let app = App::with(context, table());
    // The end is the left edge, the start the right, the middle the middle.
    let qty = app.cell("100");
    for text in ["Qty", "100", "9999"] {
        near(app.text(text).0, qty.x + PAD, text);
    }
    let name = app.cell("name 0");
    for text in ["Name", "name 0", "Total"] {
        near(app.text(text).1, name.x + name.width - PAD, text);
    }
    let note = app.cell("note 0");
    for text in ["Note", "note 0", "end"] {
        let (start, end, _) = app.text(text);
        near((start + end) / 2.0, note.x + note.width / 2.0, text);
    }
}

#[test]
fn a_text_too_long_for_an_aligned_cell_still_ends_in_an_ellipsis() {
    let mut app = App::new();
    app.state()
        .model
        .texts
        .insert((0, 1), "a quantity that is far too long".into());
    app.frame();
    let body = app.cell("a quantity that is far too long");
    let shown = app
        .driven
        .context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Text { text, rect, .. } if text.starts_with("a quantity") => {
                Some((text.clone(), rect.x))
            }
            Primitive::StyledText { text, rect, .. } if text.starts_with("a quantity") => {
                Some((text.clone(), rect.x))
            }
            _ => None,
        })
        .unwrap();
    assert!(shown.0.ends_with('…'), "{:?}", shown.0);
    near(shown.1, body.x + PAD, "an overlong text starts at the edge");
}

#[test]
fn a_cell_aligns_itself_over_its_columns_alignment() {
    let mut app = App::new();
    let look = CellStyle::default().align(TextAlign::End);
    app.state().model.styles.insert((0, 0), look);
    let look = CellStyle::default().align(TextAlign::Start);
    app.state().model.styles.insert((1, 1), look);
    app.frame();
    let body = app.cell("name 0");
    near(
        app.text("name 0").1,
        body.x + body.width - PAD,
        "an end cell",
    );
    let body = app.cell("101");
    near(app.text("101").0, body.x + PAD, "a start cell");
    // The others are as their column says.
    let body = app.cell("102");
    near(
        app.text("102").1,
        body.x + body.width - PAD,
        "a column's cell",
    );
}

/// The colour `a` moves to when it is mixed half way with `b`.
fn halfway(a: Color, b: Color) -> Color {
    let mix = |a: u8, b: u8| (u32::from(a) + u32::from(b)).div_ceil(2) as u8;
    Color(mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2), mix(a.3, b.3))
}

fn themed(theme: Theme) -> Context {
    let mut context = Context::new();
    context.set_theme(theme);
    context
}

#[test]
fn a_background_is_drawn_over_the_row_and_the_selection_bar_over_it() {
    for theme in [Theme::light(), Theme::dark()] {
        let mut table = table();
        let look = CellStyle::default().background(RED);
        table.model.styles.insert((3, 1), look.clone());
        table.model.styles.insert((4, 1), look);
        let mut app = App::with(themed(theme.clone()), table);
        // A cell on a row that is not selected has the colour it was given,
        // over the row's own fill.
        assert_eq!(app.fill("104"), Some(RED), "{}", theme.name);
        let row = app.cell("103");
        assert_eq!(app.fill("103"), Some(RED));

        // On the selected row it is moved half way to the selection's fill, so
        // that the selection reads, and the bar is drawn after the fill.
        app.select(3, 0);
        let selected = halfway(RED, theme.selection);
        assert_eq!(app.fill("103"), Some(selected), "{}", theme.name);
        assert_eq!(app.fill("104"), Some(RED));
        let bar = app
            .driven
            .context
            .scene()
            .primitives
            .iter()
            .position(|primitive| {
                matches!(primitive, Primitive::Quad { rect, color, .. }
                    if *color == theme.accent && rect.width == 2.0
                        && rect.y > row.y && rect.y < row.y + row.height)
            })
            .expect("the selected row has its bar");
        let fill = app.fills(app.cell("103"))[0].0;
        assert!(bar > fill, "the bar is drawn over the cell's fill");
    }
}

#[test]
fn the_current_cell_stays_visible_over_a_background() {
    let theme = Theme::dark();
    let mut table = table();
    table
        .model
        .styles
        .insert((3, 0), CellStyle::default().background(RED));
    let mut app = App::with(themed(theme.clone()), table);
    app.select(3, 0);
    assert_eq!(
        app.fill("name 3"),
        Some(halfway(RED, theme.control_hover)),
        "a cell with a fill of its own"
    );
    // One without has the cursor's fill, as it always had.
    app.key(Key::ArrowRight);
    assert_eq!(app.fill("103"), Some(theme.control_hover));
    assert_eq!(
        app.fill("name 3"),
        Some(halfway(RED, theme.selection)),
        "and the one that was is as on any selected row"
    );
}

#[test]
fn a_cell_background_with_some_transparency_leaves_the_row_visible() {
    let theme = Theme::dark();
    let tint = Color(220, 38, 38, 64);
    let mut table = table();
    table
        .model
        .styles
        .insert((2, 1), CellStyle::default().background(tint));
    let mut app = App::with(themed(theme.clone()), table);
    let row = labelled(&app.driven.context, Role::Row, "name 2");
    let lit = |app: &App| app.fills(row).last().map(|(_, color)| *color);
    assert_eq!(lit(&app), Some(theme.row));
    app.driven
        .context
        .event(Event::pointer_moved(glassmere_scene::Point {
            x: row.x + 10.0,
            y: row.y + row.height / 2.0,
        }));
    app.frame();
    assert_ne!(lit(&app), Some(theme.row), "the hovered row is lit");
    assert_eq!(app.fill("102"), Some(tint), "and the tint is over it");
}

#[test]
fn a_text_colour_is_kept_when_it_can_be_read_and_moved_when_it_cannot() {
    for theme in [Theme::light(), Theme::dark()] {
        let mut table = table();
        // Too dim for either theme's rows, and the theme's own text.
        let dim = Color(128, 128, 128, 255);
        table
            .model
            .styles
            .insert((3, 0), CellStyle::default().foreground(dim));
        table
            .model
            .styles
            .insert((3, 1), CellStyle::default().foreground(theme.text));
        table
            .model
            .styles
            .insert((3, 2), CellStyle::default().foreground(dim).background(RED));
        let mut app = App::with(themed(theme.clone()), table);
        let readable = |app: &App, text: &str, fill: Color| {
            let ink = app.text(text).2;
            let ratio = ink.contrast_ratio(fill);
            assert!(
                ratio >= MIN_TEXT_CONTRAST,
                "{}: {text} is {ink:?} on {fill:?}: {ratio}",
                theme.name
            );
        };
        readable(&app, "name 3", theme.row_alternate);
        assert_eq!(app.text("103").2, theme.text);
        readable(&app, "note 3", RED);
        // And on the selected row, where the first cell is the current one and
        // has the cursor's fill, and another has the selection's.
        app.select(3, 0);
        readable(&app, "name 3", theme.control_hover);
        assert_eq!(app.text("103").2, theme.text);
        readable(&app, "note 3", halfway(RED, theme.selection));
    }
}

#[test]
fn rows_with_a_revision_keep_their_style_until_it_changes() {
    let mut table = table();
    table.model.revisions = Some(vec![0; 20]);
    let mut app = App::with(Context::new(), table);
    app.settle();
    assert_eq!(app.fill("102"), None);
    let look = CellStyle::default().background(RED);
    app.state().model.styles.insert((2, 1), look);
    app.frame();
    assert_eq!(
        app.fill("102"),
        None,
        "a row that says nothing changed is kept"
    );
    app.state().model.revisions.as_mut().unwrap()[2] = 1;
    app.frame();
    assert_eq!(
        app.fill("102"),
        Some(RED),
        "and drawn again when it says so"
    );

    // A model that gives no revisions is asked on every frame.
    let mut app = App::new();
    app.state()
        .model
        .styles
        .insert((2, 1), CellStyle::default().background(RED));
    app.frame();
    assert_eq!(app.fill("102"), Some(RED));
}

#[test]
fn a_changed_column_alignment_reaches_kept_rows_and_the_kept_header() {
    let mut table = table();
    table.model.revisions = Some(vec![0; 20]);
    let mut app = App::with(Context::new(), table);
    app.settle();
    lined_up(&app, ["Name", "Qty", "Note"]);

    // Revisions did not change; the alignment of the column did.
    app.state().model.aligns[1] = TextAlign::Start;
    app.frame();
    let body = app.cell("100");
    for text in ["Qty", "100", "9999"] {
        near(app.text(text).0, body.x + PAD, text);
    }
    app.state().model.aligns[1] = TextAlign::End;
    app.frame();
    lined_up(&app, ["Name", "Qty", "Note"]);
}

#[test]
fn a_cell_in_an_aligned_column_can_be_edited() {
    let mut app = App::new();
    app.select(0, 1);
    let cell = app.cell("100");
    app.key(Key::F2);
    let context = &app.driven.context;
    let cells = ["grid", "$rows", "item-0", "$cells"];
    let editor = context
        .find(&[&cells[..], &["$scrolling", "$strip", "$edit"]].concat())
        .or_else(|| context.find(&[&cells[..], &["$edit"]].concat()))
        .expect("the editor replaces the cell");
    assert_eq!(context.focused(), Some(editor));
    assert_eq!(context.node(editor).unwrap().bounds, cell);
    app.key(Key::Escape);
    assert_eq!(app.cell("100"), cell);
    near(
        app.text("100").1,
        cell.x + cell.width - PAD,
        "the text again",
    );
}
