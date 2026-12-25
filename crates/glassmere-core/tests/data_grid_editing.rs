mod support;

use glassmere_core::app::Action as Message;
use glassmere_core::{
    Action, Button, CellEditor, CellValue, Command, CoreError, DialogOptions, Event, GridColumn,
    GridModel, GridMsg, GridState, ItemId, Key, ListModel, MIN_TEXT_CONTRAST, MenuItem, Modifiers,
    NodeId, NumberOptions, Shortcut, SortDirection, Style, TextEdit, Theme, Ui, VirtualListOptions,
};
use glassmere_scene::{Point, Primitive, Size};
use support::{Driven, act};

const ROOT: Size = Size::new(900.0, 500.0);
const CITIES: [&str; 3] = ["Brno", "Prague", "Vienna"];

struct Person {
    name: String,
    city: usize,
    age: f64,
    active: bool,
}

struct People {
    columns: Vec<GridColumn>,
    rows: Vec<Person>,
}

impl ListModel for People {
    fn len(&self) -> usize {
        self.rows.len()
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        Some(id.0 as usize).filter(|index| *index < self.rows.len())
    }
    fn label(&self, index: usize) -> String {
        self.rows[index].name.clone()
    }
}

impl GridModel for People {
    fn columns(&self) -> &[GridColumn] {
        &self.columns
    }
    fn cell(&self, row: usize, column: usize) -> String {
        let person = &self.rows[row];
        match column {
            0 => person.name.clone(),
            1 => CITIES[person.city].into(),
            2 => format!("{} y", person.age),
            3 => if person.active { "yes" } else { "no" }.into(),
            _ => format!("#{row}"),
        }
    }
    fn sort(&mut self, _: usize, _: SortDirection) -> bool {
        false
    }
    fn value(&self, row: usize, column: usize) -> CellValue {
        let person = &self.rows[row];
        match column {
            1 => CellValue::Choice(person.city),
            2 => CellValue::Number(person.age),
            3 => CellValue::Bool(person.active),
            _ => CellValue::Text(self.cell(row, column)),
        }
    }
    fn set_cell(&mut self, row: usize, column: usize, value: CellValue) -> Result<(), CoreError> {
        let person = &mut self.rows[row];
        match (column, value) {
            (0, CellValue::Text(name)) if name.trim().is_empty() => {
                return Err(CoreError::Cell("A name is required.".into()));
            }
            (0, CellValue::Text(name)) => person.name = name,
            (1, CellValue::Choice(city)) => person.city = city,
            (2, CellValue::Number(age)) => person.age = age,
            (3, CellValue::Bool(active)) => person.active = active,
            (column, value) => {
                return Err(CoreError::Cell(format!(
                    "column {column} cannot take {value:?}"
                )));
            }
        }
        Ok(())
    }
}

/// What the application owns: the model, the grid's state, and every value
/// the model stored, in order.
struct Table {
    model: People,
    grid: GridState,
    edited: Vec<(ItemId, usize)>,
    refused: usize,
    activated: Vec<ItemId>,
}

fn grid_msg(message: GridMsg) -> Message<Table> {
    act(move |s: &mut Table| {
        s.grid.apply(&message);
        if let GridMsg::Activate(row) = &message {
            s.activated.push(*row);
        }
        if let GridMsg::Edit { row, column, value } = &message
            && let Some(index) = s.model.index_of(*row)
        {
            match s.model.set_cell(index, *column, value.clone()) {
                Ok(()) => s.edited.push((*row, *column)),
                Err(error) => {
                    s.refused += 1;
                    s.grid.refuse_edit(*row, *column, error.to_string());
                }
            }
        }
    })
}

fn table_view(state: &Table, ui: &mut Ui<'_, Message<Table>>) {
    ui.keyed("grid", |ui| {
        ui.data_grid(
            &state.model,
            &state.grid,
            VirtualListOptions::default(),
            grid_msg,
        );
    });
    ui.button("after");
}

/// Twenty people in a grid whose age column edits with `age`.
fn table(age: NumberOptions) -> Table {
    Table {
        model: People {
            columns: vec![
                GridColumn::new("Name", 160.0).editor(CellEditor::Text),
                GridColumn::new("City", 120.0)
                    .editor(CellEditor::Choice(CITIES.map(String::from).to_vec())),
                GridColumn::new("Age", 100.0).editor(CellEditor::number(age)),
                GridColumn::new("Active", 80.0).editor(CellEditor::Bool),
                GridColumn::new("Id", 80.0),
            ],
            rows: (0..20)
                .map(|row| Person {
                    name: format!("Person {row}"),
                    city: row % 3,
                    age: 30.0 + row as f64,
                    active: false,
                })
                .collect(),
        },
        grid: GridState::default(),
        edited: Vec::new(),
        refused: 0,
        activated: Vec::new(),
    }
}

struct App {
    driven: Driven<Table>,
}

impl App {
    fn new() -> Self {
        Self::with_age(NumberOptions::default().range(0.0, 150.0).suffix(" y"))
    }

    fn with_age(age: NumberOptions) -> Self {
        Self::with_view(age, table_view)
    }

    fn with_view(age: NumberOptions, view: fn(&Table, &mut Ui<'_, Message<Table>>)) -> Self {
        let mut driven = Driven::new(ROOT, table(age), view);
        let rows = driven.context.find(&["grid", "$rows"]).unwrap();
        driven.context.action(rows, Action::Focus);
        driven.state_mut().grid.rows.select(Some(ItemId(0)));
        driven.frame();
        Self { driven }
    }

    fn frame(&mut self) {
        self.driven.frame();
    }

    fn rows(&self) -> NodeId {
        self.driven.context.find(&["grid", "$rows"]).unwrap()
    }

    fn key(&mut self, key: Key) {
        self.key_with(key, false);
    }

    /// A key, then the batches it takes to settle: a commit's `Edit` goes out
    /// in the first, the kernel sees the stored value in the second, and the
    /// follow-up move (the `Select` after Enter) comes after that.
    fn key_with(&mut self, key: Key, shift: bool) {
        self.driven.context.event(Event::KeyDown {
            key,
            modifiers: Modifiers {
                shift,
                ..Modifiers::default()
            },
            repeat: false,
        });
        self.frame();
        self.frame();
        self.frame();
    }

    fn editor(&self, row: usize) -> Option<NodeId> {
        self.cell(row, "$edit")
    }

    /// The node keyed `key` in `row`'s cells: in the scrolling strip, or
    /// among the frozen cells.
    fn cell(&self, row: usize, key: &str) -> Option<NodeId> {
        let item = format!("item-{row}");
        let cells = ["grid", "$rows", &item, "$cells"];
        let context = &self.driven.context;
        context
            .find(&[&cells[..], &["$scrolling", "$strip", key]].concat())
            .or_else(|| context.find(&[&cells[..], &[key]].concat()))
    }

    /// The column label of the editor open on `row`: the column it edits.
    fn editing_label(&self, row: usize) -> Option<String> {
        let editor = self.editor(row)?;
        Some(
            self.driven
                .context
                .node(editor)
                .unwrap()
                .semantics
                .label
                .clone(),
        )
    }

    /// The reason the open editor's tooltip gives, if any.
    fn error_text(&self) -> Option<String> {
        let editor = self.editor(0)?;
        self.driven.context.node(editor)?.description.clone()
    }

    fn retype(&mut self, text: &str) {
        self.driven.context.event(Event::Text(TextEdit::SelectAll));
        self.driven
            .context
            .event(Event::Text(TextEdit::Insert(text.into())));
        self.frame();
    }

    fn cell_centre(&self, row: usize, column: usize) -> Point {
        let id = self.cell(row, &column.to_string()).unwrap();
        let bounds = self.driven.context.node(id).unwrap().bounds;
        Point {
            x: bounds.x + bounds.width / 2.0,
            y: bounds.y + bounds.height / 2.0,
        }
    }

    fn click(&mut self, at: Point) {
        self.driven.context.event(Event::pointer_moved(at));
        self.driven.context.event(Event::pointer_down());
        self.driven.context.event(Event::pointer_up());
        self.frame();
        self.frame();
    }

    fn model(&self) -> &People {
        &self.driven.state().model
    }

    fn selected(&self) -> Option<ItemId> {
        self.driven.state().grid.rows.selected()
    }
}

#[test]
fn f2_and_enter_edit_a_text_cell_and_enter_stores_it_and_moves_down() {
    let mut app = App::new();
    app.key(Key::F2);
    assert_eq!(app.editing_label(0).as_deref(), Some("Name"));
    let editor = app.editor(0).expect("the editor replaces the cell");
    assert_eq!(
        app.driven.context.focused(),
        Some(editor),
        "and takes the keyboard"
    );
    let node = app.driven.context.node(editor).unwrap();
    assert_eq!(node.semantics.label, "Name");
    assert_eq!(node.value.as_deref(), Some("Person 0"));

    app.retype("Ada");
    assert_eq!(
        app.model().rows[0].name,
        "Person 0",
        "a draft until committed"
    );
    app.key(Key::Enter);
    assert_eq!(app.model().rows[0].name, "Ada");
    assert_eq!(app.driven.state().edited, [(ItemId(0), 0)]);
    assert!(app.editor(0).is_none());
    assert_eq!(app.selected(), Some(ItemId(1)), "Enter moves down");
    assert_eq!(
        app.driven.context.focused(),
        Some(app.rows()),
        "the grid has the keys back"
    );

    // Enter on an editable cell edits, and does not activate the row.
    app.key(Key::Enter);
    assert!(app.driven.state().activated.is_empty());
    assert_eq!(app.editing_label(1).as_deref(), Some("Name"));
    // Escape drops the draft.
    app.retype("Nobody");
    app.key(Key::Escape);
    assert!(app.editor(1).is_none());
    assert_eq!(app.model().rows[1].name, "Person 1");
    assert_eq!(app.driven.context.focused(), Some(app.rows()));
}

/// The dialog opens in the frame in which the grid takes the keyboard back
/// from its editor.
#[test]
fn a_dialog_that_an_edit_opens_has_the_keyboard_and_the_grid_after_it() {
    let mut app = App::with_view(NumberOptions::default(), |state, ui| {
        table_view(state, ui);
        let options = DialogOptions::new("Rename the others too?");
        let answer = |_| act(|state: &mut Table| state.edited.clear());
        ui.dialog("ask", !state.edited.is_empty(), options, answer, |ui| {
            ui.keyed("no", |ui| {
                ui.button(Button::new("No").on_click(answer(false)))
            });
        });
    });
    app.key(Key::F2);
    app.retype("Ada");
    app.driven.context.event(Event::KeyDown {
        key: Key::Enter,
        modifiers: Modifiers::default(),
        repeat: false,
    });
    while app.driven.state().edited.is_empty() {
        app.frame();
    }
    let no = app.driven.context.find(&["$dialog:ask", "$panel", "no"]);
    assert!(no.is_some(), "the edit opened the dialog");
    assert_eq!(app.driven.context.focused(), no);
    app.key(Key::Escape);
    assert!(app.driven.state().edited.is_empty(), "Escape answers it");
    assert_eq!(app.driven.context.focused(), Some(app.rows()));
}

#[test]
fn enter_on_a_read_only_cell_activates_the_row() {
    let mut app = App::new();
    for _ in 0..4 {
        app.key(Key::ArrowRight);
    }
    app.key(Key::Enter);
    assert!(app.editor(0).is_none(), "the Id column has no editor");
    assert_eq!(app.driven.state().activated, [ItemId(0)]);
    app.key(Key::ArrowDown);
    app.key(Key::Enter);
    assert_eq!(app.driven.state().activated, [ItemId(0), ItemId(1)]);
}

#[test]
fn a_refused_edit_keeps_the_editor_open_shows_why_and_can_be_committed_again() {
    let mut app = App::new();
    app.key(Key::F2);
    app.retype("   ");
    app.key(Key::Enter);
    assert_eq!(app.model().rows[0].name, "Person 0");
    assert!(app.editor(0).is_some(), "the editor stays");
    assert_eq!(
        app.error_text().as_deref(),
        Some("A name is required."),
        "and says why"
    );
    app.retype("Grace");
    app.key(Key::Enter);
    assert_eq!(app.model().rows[0].name, "Grace");
    assert!(app.editor(0).is_none());
    assert_eq!(app.selected(), Some(ItemId(1)));
    assert_eq!(app.error_text(), None);
}

#[test]
fn a_refused_edit_is_painted_in_the_themes_danger_and_can_be_read() {
    for theme in [Theme::light(), Theme::dark()] {
        let mut app = App::new();
        app.driven.context.set_theme(theme.clone());
        app.frame();
        app.key(Key::F2);
        app.retype("   ");
        app.key(Key::Enter);
        let editor = app.editor(0).expect("the editor stays");
        let bounds = app.driven.context.node(editor).unwrap().bounds;
        let primitives = &app.driven.context.scene().primitives;
        let fill = primitives
            .iter()
            .rev()
            .find_map(|primitive| match primitive {
                Primitive::Quad { rect, color, .. } if *rect == bounds => Some(*color),
                _ => None,
            })
            .expect("a fill under the editor");
        let text = primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::StyledText { rect, color, .. }
                    if bounds.contains(Point {
                        x: rect.x,
                        y: rect.y,
                    }) =>
                {
                    Some(*color)
                }
                _ => None,
            })
            .expect("the draft is painted");
        assert_eq!(fill, theme.danger, "{}", theme.name);
        let ratio = text.contrast_ratio(fill);
        assert!(ratio >= MIN_TEXT_CONTRAST, "{}: {ratio:.2}", theme.name);
        // The caret is in the colour of the text, so that it shows on the fill.
        let caret = primitives
            .iter()
            .find_map(|primitive| match primitive {
                // Not the bars of the field's edge, which are as tall as it is.
                Primitive::Quad { rect, color, .. }
                    if rect.width < 4.0
                        && rect.height < bounds.height
                        && bounds.contains(Point {
                            x: rect.x,
                            y: rect.y,
                        }) =>
                {
                    Some(*color)
                }
                _ => None,
            })
            .expect("a caret");
        assert_eq!(caret, text, "{}", theme.name);
        // Selecting the draft to retype it paints the selection in the
        // theme's `highlight`. No colour is read on `highlight` and on
        // `danger`, so the selected text is not at 4.5:1 there.
        app.driven.context.event(Event::Text(TextEdit::SelectAll));
        app.frame();
        let selected = app.driven.context.scene().primitives.iter().any(
            |primitive| matches!(primitive, Primitive::Quad { rect, color, .. } if *color == theme.highlight && bounds.contains(Point { x: rect.x, y: rect.y })),
        );
        assert!(selected, "{}: the selection is painted", theme.name);
    }
}

#[test]
fn arrows_move_the_cell_cursor_typing_replaces_and_tab_moves_sideways() {
    let mut app = App::new();
    app.key(Key::ArrowRight);
    app.key(Key::ArrowRight);
    app.key(Key::F2);
    assert_eq!(
        app.editing_label(0).as_deref(),
        Some("Age"),
        "the cursor is on Age"
    );
    app.key(Key::Escape);
    app.key(Key::ArrowLeft);
    app.key(Key::ArrowLeft);
    app.key(Key::ArrowLeft);

    // Typing on the grid opens the cell at the first column with what was typed.
    app.driven
        .context
        .event(Event::Text(TextEdit::Insert("Z".into())));
    app.frame();
    let editor = app.editor(0).unwrap();
    assert_eq!(
        app.driven.context.node(editor).unwrap().value.as_deref(),
        Some("Z")
    );
    // Tab stores it and moves one column on, staying in the grid.
    app.key(Key::Tab);
    assert_eq!(app.model().rows[0].name, "Z");
    assert!(app.editor(0).is_none());
    assert_eq!(app.driven.context.focused(), Some(app.rows()));
    assert_eq!(app.selected(), Some(ItemId(0)));
    app.key_with(Key::ArrowRight, false);
    app.key(Key::F2);
    app.key_with(Key::Tab, true);
    app.key(Key::F2);
    assert_eq!(
        app.editing_label(0).as_deref(),
        Some("City"),
        "Shift+Tab moves back"
    );
    app.key(Key::Escape);

    // A read-only column: F2 does nothing.
    app.key(Key::ArrowRight);
    app.key(Key::ArrowRight);
    app.key(Key::ArrowRight);
    app.key(Key::F2);
    assert!(app.editor(0).is_none());
}

#[test]
fn pasted_text_on_the_grid_opens_the_cell_as_typed_text_does() {
    let mut app = App::new();
    app.driven
        .context
        .event(Event::Text(TextEdit::Paste("Z".into())));
    app.frame();
    let editor = app.editor(0).unwrap();
    assert_eq!(
        app.driven.context.node(editor).unwrap().value.as_deref(),
        Some("Z")
    );
}

#[test]
fn numbers_parse_clamp_and_refuse_what_is_not_a_number() {
    let mut app = App::new();
    app.key(Key::ArrowRight);
    app.key(Key::ArrowRight);
    app.key(Key::F2);
    let editor = app.editor(0).unwrap();
    // The draft is the bare number; the unit is shown, not typed.
    assert_eq!(
        app.driven.context.node(editor).unwrap().value.as_deref(),
        Some("30")
    );
    app.retype("abc");
    app.key(Key::Enter);
    assert!(app.editor(0).is_some(), "the editor stays open");
    let editor = app.editor(0).unwrap();
    assert_eq!(
        app.driven
            .context
            .node(editor)
            .unwrap()
            .description
            .as_deref(),
        Some("Enter a number.")
    );
    assert_eq!(app.selected(), Some(ItemId(0)), "and the cursor stays");
    app.retype("41,5");
    app.key(Key::Enter);
    assert_eq!(
        app.model().rows[0].age,
        42.0,
        "a decimal comma, snapped to whole years"
    );
    app.key(Key::ArrowUp);
    app.key(Key::F2);
    app.retype("999");
    app.key(Key::Enter);
    assert_eq!(app.model().rows[0].age, 150.0);
}

#[test]
fn a_draft_that_parses_to_the_value_the_cell_holds_ends_the_edit_without_a_message() {
    let mut app = App::new();
    app.edit_age();
    app.retype("30.0");
    app.key(Key::Enter);
    assert!(app.editor(0).is_none(), "the editor closes");
    assert_eq!(app.selected(), Some(ItemId(1)), "and Enter moves on");
    assert!(app.driven.state().edited.is_empty(), "nothing was sent");

    // A value clamped to the maximum the cell already holds.
    app.driven.state_mut().model.rows[1].age = 150.0;
    app.key(Key::F2);
    app.retype("999");
    app.key(Key::Enter);
    assert!(app.editor(1).is_none(), "the editor closes");
    assert!(app.driven.state().edited.is_empty(), "nothing was sent");
}

#[test]
fn typing_on_a_bool_cell_toggles_nothing() {
    let mut app = App::new();
    for _ in 0..3 {
        app.key(Key::ArrowRight);
    }
    app.driven
        .context
        .event(Event::Text(TextEdit::Insert("yes".into())));
    app.frame();
    app.frame();
    assert!(!app.model().rows[0].active);
    assert!(app.driven.state().edited.is_empty());
    assert!(app.editor(0).is_none());
}

impl App {
    /// The draft the open editor on row 0 shows.
    fn draft(&self) -> String {
        let editor = self.editor(0).expect("an editor is open");
        self.driven
            .context
            .node(editor)
            .unwrap()
            .value
            .clone()
            .unwrap()
    }

    /// Opens the Age cell of row 0.
    fn edit_age(&mut self) {
        self.key(Key::ArrowRight);
        self.key(Key::ArrowRight);
        self.key(Key::F2);
    }
}

#[test]
fn up_down_and_page_keys_step_a_number_draft_and_enter_stores_it() {
    let mut app = App::new();
    app.edit_age();
    assert_eq!(app.draft(), "30");
    app.key(Key::ArrowUp);
    assert_eq!(app.draft(), "31");
    assert_eq!(app.model().rows[0].age, 30.0, "a step is a draft too");
    app.key(Key::ArrowDown);
    app.key(Key::ArrowDown);
    app.key(Key::ArrowDown);
    assert_eq!(app.draft(), "28");
    app.key(Key::PageUp);
    assert_eq!(app.draft(), "38");
    app.key(Key::PageDown);
    app.key(Key::PageDown);
    assert_eq!(app.draft(), "18");
    assert!(app.editor(0).is_some(), "the keys stay in the editor");
    assert_eq!(app.selected(), Some(ItemId(0)), "and the cursor stays");

    // Escape drops the stepped draft.
    app.key(Key::Escape);
    assert!(app.editor(0).is_none());
    assert_eq!(app.model().rows[0].age, 30.0);

    app.key(Key::F2);
    app.key(Key::ArrowUp);
    app.key(Key::Enter);
    assert_eq!(app.model().rows[0].age, 31.0);
    assert!(app.editor(0).is_none());
}

#[test]
fn stepping_starts_from_what_was_typed_clamps_and_clears_a_refusal() {
    let mut app = App::new();
    app.edit_age();
    app.retype("41,5");
    app.key(Key::ArrowUp);
    assert_eq!(
        app.draft(),
        "43",
        "from the typed number, snapped to the step"
    );

    app.retype("abc");
    app.key(Key::Enter);
    assert_eq!(app.error_text().as_deref(), Some("Enter a number."));
    // Text that is not a number steps from the number the cell held.
    app.key(Key::ArrowUp);
    assert_eq!(app.draft(), "31");
    assert_eq!(app.error_text(), None, "a number again, so nothing to say");

    app.retype("149");
    app.key(Key::PageUp);
    assert_eq!(app.draft(), "150", "clamped to the range");
    app.key(Key::ArrowUp);
    assert_eq!(app.draft(), "150");
    app.retype("2");
    app.key(Key::PageDown);
    assert_eq!(app.draft(), "0");
    app.key(Key::Enter);
    assert_eq!(app.model().rows[0].age, 0.0);
}

#[test]
fn a_column_steps_by_its_own_step_and_shows_its_decimals() {
    let mut app = App::with_age(NumberOptions::default().range(0.0, 150.0).step(0.5));
    app.edit_age();
    assert_eq!(app.draft(), "30.0");
    app.key(Key::ArrowUp);
    assert_eq!(app.draft(), "30.5");
    app.key(Key::PageUp);
    assert_eq!(app.draft(), "35.5");
    app.key(Key::Enter);
    assert_eq!(app.model().rows[0].age, 35.5);

    // A column without a usable step moves by one.
    let mut app = App::with_age(NumberOptions::default().step(0.0));
    app.edit_age();
    app.key(Key::ArrowDown);
    assert_eq!(app.draft(), "29");
}

#[test]
fn a_number_editor_tells_assistive_technology_its_range_and_steps_on_request() {
    let mut app = App::new();
    app.edit_age();
    let editor = app.editor(0).unwrap();
    let node = app.driven.context.node(editor).unwrap();
    assert_eq!(node.semantics.role, glassmere_core::Role::SpinButton);
    let numeric = node.numeric.expect("a number cell reports its range");
    assert_eq!(
        (numeric.value, numeric.min, numeric.max, numeric.step),
        (30.0, 0.0, 150.0, 1.0)
    );
    assert!(app.driven.context.action(editor, Action::Increment));
    app.frame();
    assert_eq!(app.draft(), "31");
    let numeric = app.driven.context.node(editor).unwrap().numeric.unwrap();
    assert_eq!(numeric.value, 31.0);
    assert!(app.driven.context.action(editor, Action::Decrement));
    assert!(app.driven.context.action(editor, Action::Decrement));
    app.frame();
    assert_eq!(app.draft(), "29");
}

#[test]
fn text_and_choice_editors_do_not_take_the_step_keys() {
    let mut app = App::new();
    app.key(Key::F2);
    let name = app.editor(0).unwrap();
    assert_eq!(
        app.driven.context.node(name).unwrap().semantics.role,
        glassmere_core::Role::TextInput
    );
    assert!(app.driven.context.node(name).unwrap().numeric.is_none());
    app.key(Key::ArrowUp);
    app.key(Key::PageDown);
    assert_eq!(app.draft(), "Person 0");
    assert!(app.editor(0).is_some());
    app.key(Key::Escape);

    // A choice still opens its list with Down.
    app.key(Key::ArrowRight);
    app.key(Key::F2);
    app.key(Key::ArrowDown);
    assert!(
        app.driven
            .context
            .node(app.editor(0).unwrap())
            .unwrap()
            .expanded
            == Some(true)
    );
}

#[test]
fn bools_toggle_in_place_and_choices_store_the_moment_one_is_picked() {
    let mut app = App::new();
    for _ in 0..3 {
        app.key(Key::ArrowRight);
    }
    app.key(Key::Space);
    assert!(app.model().rows[0].active);
    assert!(app.editor(0).is_none(), "no editor opens for a bool");
    app.key(Key::Enter);
    assert!(!app.model().rows[0].active);
    assert_eq!(app.driven.state().edited, [(ItemId(0), 3), (ItemId(0), 3)]);

    app.key(Key::ArrowLeft);
    app.key(Key::ArrowLeft);
    app.key(Key::F2);
    let editor = app.editor(0).unwrap();
    assert_eq!(app.driven.context.focused(), Some(editor));
    // Open the list and take "Vienna".
    app.key(Key::ArrowDown);
    app.key(Key::ArrowDown);
    app.key(Key::ArrowDown);
    app.key(Key::Enter);
    app.frame();
    assert_eq!(CITIES[app.model().rows[0].city], "Vienna");
    assert!(app.editor(0).is_none());
    assert_eq!(app.driven.context.focused(), Some(app.rows()));
}

#[test]
fn a_second_click_on_the_current_cell_opens_it_and_clicking_away_stores_it() {
    let mut app = App::new();
    let name = app.cell_centre(2, 0);
    app.click(name);
    assert_eq!(app.selected(), Some(ItemId(2)));
    assert!(app.editor(2).is_none());
    app.click(name);
    assert_eq!(app.editing_label(2).as_deref(), Some("Name"));
    app.retype("Linus");
    // Clicking another row leaves the editor, which stores the draft.
    let other = app.cell_centre(5, 2);
    app.click(other);
    assert_eq!(app.model().rows[2].name, "Linus");
    assert!(app.editor(2).is_none());
    assert_eq!(app.selected(), Some(ItemId(5)));
    // The click landed in column 2, so F2 edits Age.
    app.key(Key::F2);
    assert_eq!(app.editing_label(5).as_deref(), Some("Age"));
}

impl App {
    fn offset(&self) -> f32 {
        let rows = self.driven.context.node(self.rows()).unwrap();
        rows.scroll.unwrap().offset
    }

    fn scroll_to(&mut self, offset: f32) {
        let rows = self.rows();
        self.driven.context.action(rows, Action::ScrollTo(offset));
        self.frame();
        assert_eq!(self.offset(), offset);
    }

    /// Whether the editor open on `row` lies wholly inside the body's view.
    fn editor_shows(&self, row: usize) -> bool {
        let view = self.driven.context.node(self.rows()).unwrap().clip;
        let editor = self.driven.context.node(self.editor(row).unwrap()).unwrap();
        let bounds = editor.bounds;
        bounds.y >= view.y - 0.5 && bounds.y + bounds.height <= view.y + view.height + 0.5
    }
}

#[test]
fn opening_an_editor_on_a_row_in_view_leaves_the_body_where_it_is() {
    // At 200 px rows 7 to 14 are whole in the view; at the end, 352 px, rows
    // 11 to 19. Frozen columns put the Name cell outside the scrolling strip.
    let cases = [(200.0, [7, 10, 14]), (352.0, [11, 15, 19])];
    for (second_click, frozen, (offset, rows)) in [false, true]
        .into_iter()
        .flat_map(|click| [0, 2].map(|frozen| (click, frozen)))
        .flat_map(|(click, frozen)| cases.map(|case| (click, frozen, case)))
    {
        let mut app = App::new();
        app.driven.state_mut().grid.columns.frozen = frozen;
        app.frame();
        app.scroll_to(offset);
        for row in rows {
            let name = app.cell_centre(row, 0);
            app.click(name);
            assert_eq!(app.selected(), Some(ItemId(row as u64)));
            assert_eq!(app.offset(), offset, "selecting row {row} scrolls nothing");
            if second_click {
                app.click(name);
            } else {
                app.key(Key::F2);
            }
            assert!(app.editor(row).is_some(), "row {row} is being edited");
            assert_eq!(app.offset(), offset, "opening row {row} scrolls nothing");
            assert!(app.editor_shows(row), "row {row}'s editor is in view");
            assert_eq!(app.driven.context.focused(), app.editor(row));
            app.key(Key::Escape);
            assert!(app.editor(row).is_none());
            assert_eq!(app.offset(), offset, "Escape on row {row} scrolls nothing");
        }
    }
}

#[test]
fn committing_with_enter_or_tab_keeps_the_body_still_until_the_cursor_leaves_the_view() {
    let mut app = App::new();
    app.scroll_to(200.0);
    app.click(app.cell_centre(9, 0));
    app.key(Key::F2);
    app.retype("Ada");
    app.key(Key::Tab);
    assert_eq!(app.model().rows[9].name, "Ada");
    assert_eq!(app.offset(), 200.0, "Tab moves sideways only");
    app.key(Key::F2);
    assert_eq!(app.editing_label(9).as_deref(), Some("City"));
    assert_eq!(app.offset(), 200.0);
    app.key(Key::Escape);
    app.key(Key::ArrowLeft);
    app.key(Key::F2);
    app.retype("Grace");
    app.key(Key::Enter);
    assert_eq!(app.model().rows[9].name, "Grace");
    assert_eq!(app.selected(), Some(ItemId(10)));
    assert_eq!(app.offset(), 200.0, "row 10 is in view already");
    app.key(Key::F2);
    assert!(app.editor_shows(10));
    assert_eq!(app.offset(), 200.0);

    // From the last whole row, Enter moves the cursor to row 15, which is cut
    // by the edge: the body follows it, by as much as shows the row.
    app.key(Key::Escape);
    app.click(app.cell_centre(14, 0));
    app.key(Key::F2);
    app.retype("Hedy");
    app.key(Key::Enter);
    assert_eq!(app.model().rows[14].name, "Hedy");
    assert_eq!(app.selected(), Some(ItemId(15)));
    assert_eq!(app.offset(), 224.0, "row 15 ends at the bottom edge");
    app.key(Key::F2);
    assert!(app.editor_shows(15));
    assert_eq!(app.offset(), 224.0);
}

#[test]
fn an_editor_on_a_row_cut_by_the_edge_scrolls_just_enough_to_show_it() {
    let mut app = App::new();
    // Row 15 starts 280 px into the body, row 6 ends at 224: with the
    // offset at 210 both are cut.
    app.scroll_to(210.0);
    let view = app.driven.context.node(app.rows()).unwrap().clip;
    let cut = view.y + view.height - 4.0;
    let last = app.cell_centre(15, 0);
    app.click(Point { x: last.x, y: cut });
    assert_eq!(app.selected(), Some(ItemId(15)));
    app.key(Key::F2);
    assert!(app.editor(15).is_some());
    assert!(app.editor_shows(15), "the cut row is brought in");
    let bottom = app.offset();
    assert!(bottom > 210.0 && bottom < 250.0, "just enough: {bottom}");
    app.key(Key::Escape);

    app.scroll_to(210.0);
    let first = app.cell_centre(6, 0);
    app.click(Point {
        x: first.x,
        y: view.y + 4.0,
    });
    assert_eq!(app.selected(), Some(ItemId(6)));
    app.key(Key::F2);
    assert!(app.editor_shows(6), "the cut row is brought in");
    assert_eq!(app.offset(), 192.0, "row 6's top is the view's top");
}

#[test]
fn f2_scrolls_to_a_current_cell_that_is_out_of_view() {
    // Sideways: the current column is scrolled away.
    let mut app = App::new();
    for column in 0..5 {
        app.driven.state_mut().grid.columns.set_width(column, 400.0);
    }
    app.frame();
    let rows = app.rows();
    app.driven.context.action(rows, Action::ScrollByX(1.0e6));
    app.frame();
    app.frame();
    assert!(app.cell(0, "0").is_none(), "the Name column is out of view");
    app.key(Key::F2);
    assert_eq!(app.editing_label(0).as_deref(), Some("Name"));
    assert_eq!(app.driven.context.focused(), app.editor(0));

    // Down: the selected row is scrolled away.
    let mut app = App::new();
    app.scroll_to(352.0);
    assert!(app.cell(0, "0").is_none(), "row 0 is out of view");
    app.key(Key::F2);
    assert_eq!(app.editing_label(0).as_deref(), Some("Name"));
    assert_eq!(app.driven.context.focused(), app.editor(0));
    assert!(app.editor_shows(0));
}

#[test]
fn a_refused_draft_left_by_a_click_is_sent_once() {
    let mut app = App::new();
    app.key(Key::F2);
    app.retype("  ");
    app.click(app.cell_centre(3, 2));
    for _ in 0..6 {
        app.frame();
    }
    assert_eq!(app.driven.state().refused, 1);
    // F2 goes back to the editor that is still open.
    app.key(Key::F2);
    assert_eq!(app.driven.context.focused(), app.editor(0));
}

#[test]
fn an_edit_scrolled_out_of_view_ends_when_the_rows_are_used_again() {
    let mut app = App::new();
    app.key(Key::F2);
    app.retype("Ada");
    app.scroll_to(352.0);
    app.click(app.cell_centre(15, 0));
    assert_eq!(app.model().rows[0].name, "Ada");
    app.key(Key::F2);
    assert_eq!(app.editing_label(15).as_deref(), Some("Name"));
}

/// A refused draft waits in its cell for as long as there is a cell to go
/// back to.
#[test]
fn a_refused_edit_ends_once_its_row_or_column_is_gone() {
    let removed: fn(&mut Table) = |table| table.model.rows.truncate(19);
    let hidden: fn(&mut Table) = |table| assert!(table.grid.columns.hide(5, 0));
    for (gone, label) in [(removed, "Name"), (hidden, "City")] {
        let mut app = App::new();
        app.driven.state_mut().grid.rows.select(Some(ItemId(19)));
        app.frame();
        app.key(Key::F2);
        app.retype("  ");
        app.click(app.cell_centre(18, if label == "Name" { 0 } else { 1 }));
        assert_eq!(app.driven.state().refused, 1);
        gone(app.driven.state_mut());
        app.frame();
        app.key(Key::F2);
        assert_eq!(app.editing_label(18).as_deref(), Some(label));
        assert_eq!(app.driven.context.focused(), app.editor(18));
        assert!(!app.driven.context.animating(), "{label}: the grid rests");
    }
}

#[test]
fn an_editor_whose_row_is_removed_leaves_the_keyboard_to_the_rows() {
    let mut app = App::new();
    app.driven.state_mut().grid.rows.select(Some(ItemId(19)));
    app.frame();
    app.key(Key::F2);
    assert!(app.editor(19).is_some());
    assert_eq!(app.driven.context.focused(), app.editor(19));
    app.driven.state_mut().model.rows.truncate(19);
    app.frame();
    app.frame();
    assert_eq!(app.driven.context.focused(), Some(app.rows()));
    app.key(Key::Home);
    app.key(Key::F2);
    assert_eq!(app.editing_label(0).as_deref(), Some("Name"));
}

mod filtering {
    use super::support::{Driven, act};
    use glassmere_core::app::Action as Message;
    use glassmere_core::{
        Action, Event, FILTER_DELAY, GridColumn, GridModel, GridMsg, GridState, ItemId, ListModel,
        SortDirection, TextEdit, Ui, VirtualListOptions, text_matches,
    };
    use glassmere_scene::Size;
    use std::time::Duration;

    struct Fruit {
        columns: Vec<GridColumn>,
        all: Vec<(&'static str, &'static str)>,
        shown: Vec<usize>,
        calls: Vec<Vec<(usize, String)>>,
    }

    impl ListModel for Fruit {
        fn len(&self) -> usize {
            self.shown.len()
        }
        fn item_id(&self, index: usize) -> ItemId {
            ItemId(self.shown[index] as u64)
        }
        fn index_of(&self, id: ItemId) -> Option<usize> {
            self.shown.iter().position(|row| *row as u64 == id.0)
        }
        fn label(&self, index: usize) -> String {
            self.all[self.shown[index]].0.into()
        }
    }

    impl GridModel for Fruit {
        fn columns(&self) -> &[GridColumn] {
            &self.columns
        }
        fn cell(&self, row: usize, column: usize) -> String {
            let fruit = self.all[self.shown[row]];
            [fruit.0, fruit.1, "-"][column].into()
        }
        fn sort(&mut self, _: usize, _: SortDirection) -> bool {
            false
        }
        fn filter(&mut self, filters: &[(usize, &str)]) -> bool {
            self.calls.push(
                filters
                    .iter()
                    .map(|(column, text)| (*column, (*text).to_owned()))
                    .collect(),
            );
            self.shown = (0..self.all.len())
                .filter(|row| {
                    let fruit = self.all[*row];
                    filters
                        .iter()
                        .all(|(column, text)| text_matches([fruit.0, fruit.1][*column], text))
                })
                .collect();
            true
        }
    }

    struct Fruits {
        model: Fruit,
        grid: GridState,
    }

    fn fruit_msg(message: GridMsg) -> Message<Fruits> {
        act(move |s: &mut Fruits| {
            s.grid.apply(&message);
            if let GridMsg::FiltersApplied = &message {
                let filters: Vec<(usize, String)> = s.grid.applied_filters().to_vec();
                let pairs: Vec<(usize, &str)> = filters
                    .iter()
                    .map(|(column, text)| (*column, text.as_str()))
                    .collect();
                s.model.filter(&pairs);
            }
        })
    }

    fn fruit_view(state: &Fruits, ui: &mut Ui<'_, Message<Fruits>>) {
        ui.keyed("grid", |ui| {
            ui.data_grid(
                &state.model,
                &state.grid,
                VirtualListOptions::default(),
                fruit_msg,
            );
        });
    }

    fn driven(at: u64) -> Driven<Fruits> {
        let model = Fruit {
            columns: vec![
                GridColumn::new("Name", 160.0).filterable(true),
                GridColumn::new("Colour", 160.0).filterable(true),
                GridColumn::new("Notes", 100.0),
            ],
            all: vec![
                ("Apple", "red"),
                ("Apricot", "orange"),
                ("Banana", "yellow"),
                ("Blood orange", "red"),
            ],
            shown: (0..4).collect(),
            calls: Vec::new(),
        };
        let mut driven = Driven::new(
            Size::new(700.0, 400.0),
            Fruits {
                model,
                grid: GridState::default(),
            },
            fruit_view,
        );
        driven.state_mut().grid.rows.select(Some(ItemId(2)));
        driven.context.set_now(Duration::from_millis(at));
        driven.frame();
        driven
    }

    #[test]
    fn the_model_filters_once_typing_pauses_and_at_once_when_the_app_sets_the_text() {
        let mut driven = driven(0);

        // One field per filterable column, named for assistive technology; none for Notes.
        let name = driven
            .context
            .find(&["grid", "$filters", "$scrolling", "$strip", "0"])
            .unwrap();
        assert_eq!(
            driven.context.node(name).unwrap().semantics.label,
            "Filter Name"
        );
        let notes = driven
            .context
            .find(&["grid", "$filters", "$scrolling", "$strip", "2"])
            .unwrap();
        assert!(!driven.context.node(notes).unwrap().semantics.focusable);

        // Typing a word filters once, after the pause.
        driven.context.action(name, Action::Focus);
        for (at, letter) in [(10, "a"), (60, "p")] {
            driven
                .context
                .event(Event::Text(TextEdit::Insert(letter.into())));
            driven.context.set_now(Duration::from_millis(at));
            driven.frame();
        }
        assert!(driven.state().model.calls.is_empty(), "still typing");
        assert!(
            driven.context.animating(),
            "and frames keep coming until it is due"
        );
        driven
            .context
            .set_now(Duration::from_millis(60 + FILTER_DELAY.as_millis() as u64));
        driven.frame();
        assert_eq!(driven.state().model.calls, [vec![(0, "ap".to_owned())]]);
        driven.context.set_now(Duration::from_millis(400));
        driven.frame();
        assert_eq!(driven.state().model.len(), 2);
        let info = driven
            .context
            .node(driven.context.find(&["grid"]).unwrap())
            .unwrap();
        assert_eq!(info.collection.unwrap().total, 2);
        driven.context.set_now(Duration::from_millis(500));
        driven.frame();
        assert_eq!(
            driven.state().grid.rows.selected(),
            None,
            "the filtered-away selection is cleared by a message"
        );
        assert_eq!(
            driven.state().model.calls.len(),
            1,
            "unchanged text does not filter again"
        );
        assert!(!driven.context.animating());

        // Text the app sets applies at the next declaration; filters combine; spaces are trimmed.
        driven.state_mut().grid.filters.insert(1, "  RED ".into());
        driven.context.set_now(Duration::from_millis(600));
        driven.frame();
        // The grid sends FiltersApplied from this declaration; it arrives in the next batch.
        driven.frame();
        assert_eq!(
            driven.state().model.calls.last().unwrap(),
            &vec![(0, "ap".to_owned()), (1, "RED".to_owned())]
        );
        assert_eq!(driven.state().model.shown, [0]);
        // Clearing everything asks for all rows with an empty slice.
        driven.state_mut().grid.filters.clear();
        driven.context.set_now(Duration::from_millis(700));
        driven.frame();
        driven.frame();
        assert_eq!(driven.state().model.calls.last().unwrap(), &Vec::new());
        assert_eq!(driven.state().model.len(), 4);
    }

    #[test]
    fn filters_the_app_never_applies_do_not_keep_the_view_declaring() {
        let mut driven = driven(0);
        driven.set_view(|state: &Fruits, ui| {
            ui.keyed("grid", |ui| {
                ui.data_grid(
                    &state.model,
                    &state.grid,
                    VirtualListOptions::default(),
                    |_| act(|_: &mut Fruits| {}),
                );
            });
        });
        driven.state_mut().grid.filters.insert(1, "red".into());
        driven.context.set_now(Duration::from_millis(600));
        let declared = (0..6).filter(|_| driven.frame().declared).count();
        assert!(
            declared <= 2,
            "the view declared {declared} times in 6 batches"
        );
    }
}

#[test]
fn typing_while_a_context_menu_is_open_over_the_grid_edits_nothing() {
    let view = |state: &Table, ui: &mut Ui<'_, Message<Table>>| {
        ui.keyed("area", |ui| {
            ui.context_menu(
                &[MenuItem::new("Delete")],
                Style::default(),
                |_| act(|_: &mut Table| {}),
                |ui| table_view(state, ui),
            );
        });
    };
    let mut driven = Driven::new(ROOT, table(NumberOptions::default()), view);
    let rows = driven.context.find(&["area", "grid", "$rows"]).unwrap();
    driven.context.action(rows, Action::Focus);
    let at = driven.context.node(rows).unwrap().bounds;
    driven.context.event(Event::ContextMenu(Point {
        x: at.x + 20.0,
        y: at.y + 10.0,
    }));
    driven.frame();
    assert!(driven.context.find(&["area", "$popup"]).is_some());
    assert!(
        !driven
            .context
            .event(Event::Text(TextEdit::Insert("Z".into())))
    );
}

#[test]
fn an_edit_typed_into_a_cell_is_sent_when_the_keyboard_leaves_it() {
    let mut app = App::new();
    app.driven
        .context
        .event(Event::Text(TextEdit::Insert("Ada".into())));
    // A host draws while the context asks for frames, and no longer.
    app.frame();
    while app.driven.context.animating() {
        app.frame();
    }
    app.frame();
    let after = support::labelled(&app.driven.context, glassmere_core::Role::Button, "after");
    let after = Point {
        x: after.x + 5.0,
        y: after.y + 5.0,
    };
    support::click(&mut app.driven.context, after);
    app.frame();
    app.frame();
    assert_eq!(app.driven.state().model.rows[0].name, "Ada");
}

/// After a click no input need follow, so the grid asks for the frame that
/// shows what leaving the cell changed.
#[test]
fn leaving_an_editor_shows_what_became_of_it_without_more_input() {
    for typed in [None, Some("abc")] {
        let mut app = App::new();
        app.edit_age();
        if let Some(typed) = typed {
            app.retype(typed);
        }
        let context = &mut app.driven.context;
        let after = support::labelled(context, glassmere_core::Role::Button, "after");
        let after = Point {
            x: after.x + 5.0,
            y: after.y + 5.0,
        };
        support::click(context, after);
        app.frame();
        while app.driven.context.animating() {
            app.frame();
        }
        if typed.is_some() {
            assert_eq!(app.error_text().as_deref(), Some("Enter a number."));
        } else {
            assert_eq!(app.editor(0), None, "nothing to send: the cell is back");
        }
    }
}

/// The rows have the keyboard back only once they are declared.
#[test]
fn the_current_cell_shows_as_soon_as_its_editor_closes() {
    for (open, close, column) in [("✎", "⎋", 0), ("✎", "⇥", 1), ("✎⎋", "", 0), ("✎⇥", "", 1)]
    {
        let mut app = App::new();
        app.types(open);
        app.settle();
        app.types(close);
        app.settle();
        assert_eq!(app.driven.context.focused(), Some(app.rows()));
        assert!(app.marks(0, column), "{open} {close}: its fill");
    }
}

/// Picking the row gives the rows the keyboard, and the declaration that
/// shows the picked row opens the dialog, which takes it.
#[test]
fn the_current_cell_is_not_marked_once_a_dialog_has_the_keyboard() {
    let mut app = App::with_view(NumberOptions::default(), |state, ui| {
        table_view(state, ui);
        let open = state.grid.rows.selected() == Some(ItemId(2));
        let answer = |_| act(|state: &mut Table| state.grid.rows.select(None));
        ui.dialog("ask", open, DialogOptions::new("This one?"), answer, |ui| {
            ui.keyed("no", |ui| ui.button("No"));
        });
    });
    assert!(app.marks(0, 0), "the rows have the keyboard");
    let after = support::labelled(&app.driven.context, glassmere_core::Role::Button, "after");
    app.click(Point {
        x: after.x + 5.0,
        y: after.y + 5.0,
    });
    assert!(!app.marks(0, 0), "the button has it");
    app.click(app.cell_centre(2, 0));
    app.settle();
    let no = app.driven.context.find(&["$dialog:ask", "$panel", "no"]);
    assert!(no.is_some(), "the row opened the dialog");
    assert_eq!(app.driven.context.focused(), no);
    assert!(!app.marks(2, 0), "the dialog has it");
}

/// What a hand does to the grid: a key by its symbol, or a press on the cell
/// of a row and a column.
#[derive(Clone, Copy, Debug)]
enum Hand {
    Key(char),
    Press(usize, usize),
}

impl App {
    /// Whether the cell has the fill of the one that the keys act on.
    fn marks(&self, row: usize, column: usize) -> bool {
        let cell = self.cell_centre(row, column);
        let context = &self.driven.context;
        let current = context.theme().control_hover;
        context.scene().primitives.iter().any(|primitive| {
            matches!(primitive, Primitive::Quad { rect, color, .. }
                if rect.contains(cell) && *color == current)
        })
    }

    /// Frames until nothing asks for another.
    fn settle(&mut self) {
        for _ in 0..40 {
            self.frame();
            if !self.driven.context.animating() {
                return;
            }
        }
        panic!("the grid does not come to rest");
    }

    fn types(&mut self, keys: &str) {
        support::types(&mut self.driven.context, keys);
    }

    fn does(&mut self, hand: Hand) {
        match hand {
            Hand::Key(key) => self.types(key.encode_utf8(&mut [0; 4])),
            Hand::Press(row, column) => {
                let at = Point {
                    x: [80.0, 220.0, 330.0, 420.0, 500.0][column],
                    y: 44.0 + 36.0 * row as f32,
                };
                support::click(&mut self.driven.context, at);
            }
        }
    }

    fn names(&self) -> Vec<&str> {
        let rows = self.model().rows.iter();
        rows.map(|row| row.name.as_str()).collect()
    }

    /// Everything that a hand can have changed.
    fn outcome(&self) -> String {
        let state = self.driven.state();
        let rows = (state.model.rows.iter())
            .map(|row| format!("{}|{}|{}|{}", row.name, row.city, row.age, row.active));
        let context = &self.driven.context;
        let focused = context.focused().and_then(|id| context.node(id));
        format!(
            "{:?}\n{:?} {:?} {:?} {:?} {:?}",
            rows.collect::<Vec<_>>(),
            state.grid.rows.selected(),
            state.edited,
            state.activated,
            focused.map(|node| (node.semantics.label.clone(), node.value.clone())),
            (0..20).find_map(|row| self.editing_label(row).map(|label| (row, label))),
        )
    }
}

/// As a barcode scanner does, or anyone while a frame takes long.
#[test]
fn values_typed_within_one_frame_go_each_into_its_row() {
    let mut app = App::new();
    app.types("A 1⏎B 2⏎C 3⏎");
    app.settle();
    assert_eq!(app.names()[..4], ["A 1", "B 2", "C 3", "Person 3"]);
    assert_eq!(app.selected(), Some(ItemId(3)));

    app.types("→→7⏎8⏎");
    app.settle();
    let ages: Vec<f64> = app.model().rows[3..6].iter().map(|row| row.age).collect();
    assert_eq!(ages, [7.0, 8.0, 35.0]);
}

#[test]
fn keys_within_one_frame_do_what_they_do_one_by_one() {
    let scripts = [
        "✎Ada⏎",
        "Ada⏎✎Bo⎋↓Cy⏎",
        " a b ⏎ ",
        "✎⌫⌫7⏎⏎⌫⏎",
        "ab⇥⇥12⇥ ",
        "→→✎↑↑5⏎",
        "→→✎5↑↑⏎",
        "→→5x⏎6⏎",
        "→✎↓⏎→9⏎",
        "→✎⏎↓⏎↑",
        "↓↓x⏎↑↑y⏎",
        "→→→→⏎←← ⏎",
    ];
    for keys in scripts {
        let (mut slow, mut fast) = (App::new(), App::new());
        for key in keys.chars() {
            slow.does(Hand::Key(key));
            slow.settle();
        }
        fast.types(keys);
        fast.settle();
        assert_eq!(fast.outcome(), slow.outcome(), "{keys}");
    }
}

#[test]
fn a_press_within_the_frame_of_other_input_comes_after_it() {
    let mut app = App::new();
    app.types("Ada⏎");
    app.does(Hand::Press(4, 2));
    app.settle();
    assert_eq!(app.names()[0], "Ada");
    assert_eq!(app.selected(), Some(ItemId(4)));

    app.does(Hand::Press(2, 0));
    app.types("Bo⏎");
    app.settle();
    assert_eq!(app.names()[..4], ["Ada", "Person 1", "Bo", "Person 3"]);
    assert_eq!(app.selected(), Some(ItemId(3)));
}

/// Saving right after Enter has to save what Enter stored.
#[test]
fn a_shortcut_within_the_frame_of_an_edit_comes_after_it() {
    let mut app = App::with_view(NumberOptions::default(), |state, ui| {
        table_view(state, ui);
        let mut save = Command::new("Save", Some(Shortcut::primary('s')));
        save.while_editing = true;
        // Notes how many edits it saves.
        let saved = act(|s: &mut Table| s.activated.push(ItemId(s.edited.len() as u64)));
        ui.command_button(&save, saved);
    });
    app.types("Ada⏎");
    let save = Event::Shortcut(Shortcut::primary('s'));
    assert!(app.driven.context.event(save));
    app.settle();
    assert_eq!(app.driven.state().activated, [ItemId(1)]);
}

/// Frames that take long leave no repeats to work off.
#[test]
fn a_held_key_stops_with_its_release_however_slow_the_frames_are() {
    let mut app = App::new();
    let held = |repeat| Event::KeyDown {
        key: Key::Enter,
        modifiers: Modifiers::default(),
        repeat,
    };
    app.driven.context.event(held(false));
    for _ in 0..30 {
        app.driven.context.event(held(true));
    }
    app.driven.context.event(Event::KeyUp(Key::Enter));
    app.settle();
    assert_eq!(app.editing_label(0).as_deref(), Some("Name"));
}

/// A host asks this to tell a pasted text or a space from a key.
#[test]
fn a_grid_takes_text_from_the_key_that_opens_an_editor_for_it() {
    for (column, text) in [(0, true), (1, false), (2, true), (3, false), (4, false)] {
        let mut app = App::new();
        app.types(&"→".repeat(column));
        app.settle();
        assert!(!app.driven.context.accepts_text());
        app.types("✎");
        assert_eq!(app.driven.context.accepts_text(), text, "column {column}");
        app.settle();
        assert_eq!(app.driven.context.accepts_text(), text, "column {column}");
    }
}

#[test]
fn a_number_editor_reads_out_what_was_just_typed() {
    let mut app = App::new();
    app.edit_age();
    app.retype("42");
    let editor = app.editor(0).unwrap();
    let node = app.driven.context.node(editor).unwrap();
    assert_eq!(node.value.as_deref(), Some("42"));
    assert_eq!(node.numeric.unwrap().value, 42.0);
}

/// Keys drawn at random, with none to two frames between them.
#[test]
fn keys_at_any_pace_do_what_they_do_one_by_one() {
    let keys: Vec<char> = "ab12 ⏎⏎⇥⎋↑↓←→⌫✎".chars().collect();
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut random = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 33) as usize % below
    };
    for _ in 0..40 {
        let (mut slow, mut fast) = (App::new(), App::new());
        let mut script = Vec::new();
        for _ in 0..10 {
            let (key, frames) = (keys[random(keys.len())], [0, 0, 0, 1, 2][random(5)]);
            script.push((key, frames));
            slow.does(Hand::Key(key));
            slow.settle();
            fast.does(Hand::Key(key));
            (0..frames).for_each(|_| fast.frame());
        }
        fast.settle();
        assert_eq!(fast.outcome(), slow.outcome(), "{script:?}");
    }
}
