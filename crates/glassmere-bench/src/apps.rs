//! The applications whose frames are measured: a form, a table, an outline,
//! a source editor, a picker, a list, a wall of animated cells, an article, tabs,
//! split panes and a sidebar. Each is a small `App`; what is done to it each step is in
//! `scenarios`.

use glassmere_core::{
    App, Axis, Button, CodeEditorOptions, Context, Easing, Effects, GridColumn, GridModel, GridMsg,
    GridState, ItemId, Label, Length, ListModel, ListState, SortDirection, SplitOptions, Style,
    Tab, TextDocument, TextOp, Transition, TreeItem, TreeModel, Ui, VirtualListOptions,
};
use glassmere_scene::{Color, Rect, TextWrap};
use glassmere_widgets::UiWidgets;
use std::collections::HashMap;

/// What a frame of the form changes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// One label at the top: everything is declared again and found the same.
    Heading,
    /// Every row's colour: nothing is laid out, everything is painted.
    Colours,
    /// Every row's text: everything is measured, laid out and painted.
    Texts,
    /// The text of one row, a different one each frame; the one before
    /// keeps what it was given.
    OneRow,
}

/// How many rows of the form fit the window, for the scenarios that act on
/// rows that can be seen and the ones `Change::OneRow` changes.
pub const SHOWN: usize = 10;

/// Rows of a label, a field, a checkbox and a button, as a settings page or
/// a long form has them. Unless `memo` is set, `Ui::memo` is deliberately
/// not used: this is what the tree costs when the view declares all of it.
pub struct Form {
    pub rows: usize,
    pub change: Change,
    /// Each row is declared through `Ui::memo`, keyed on what it shows.
    memo: bool,
    tick: usize,
    /// The text of each of the first `SHOWN` rows under `Change::OneRow`.
    texts: Vec<String>,
    names: Vec<String>,
    checks: Vec<bool>,
    presses: usize,
}

#[derive(Clone)]
pub enum FormMsg {
    Tick,
    Name(usize, String),
    Check(usize, bool),
    Press(usize),
}

impl Form {
    #[must_use]
    pub fn new(rows: usize, change: Change) -> Self {
        Self {
            rows,
            change,
            memo: false,
            tick: 0,
            texts: (0..SHOWN).map(|row| format!("Row {row}")).collect(),
            names: (0..rows).map(|row| format!("name {row}")).collect(),
            checks: (0..rows).map(|row| row % 2 == 0).collect(),
            presses: 0,
        }
    }

    /// A form whose rows are each behind `Ui::memo`, which only holds when a
    /// frame changes none of what a row shows: `Change::Heading`.
    #[must_use]
    pub fn memoized(rows: usize) -> Self {
        Self {
            memo: true,
            ..Self::new(rows, Change::Heading)
        }
    }

    fn row(&self, ui: &mut Ui<'_, FormMsg>, row: usize) {
        let tick = self.tick;
        let text = match self.change {
            Change::Texts => format!("Row {row} at {}", tick + row),
            Change::OneRow if row < SHOWN => self.texts[row].clone(),
            _ => format!("Row {row}"),
        };
        let mut style = Style::default().gap(8.0);
        if self.change == Change::Colours {
            let shade = ((tick + row) % 2 * 20) as u8;
            style = style.background(Color::rgb(40 + shade, 44, 52));
        }
        ui.row(style, |ui| {
            ui.label(Label::new(text).style(Style::default().width(Length::Px(220.0))));
            ui.text_input("Name", &self.names[row], move |name| {
                FormMsg::Name(row, name)
            });
            ui.checkbox("Enabled", self.checks[row], move |on| {
                FormMsg::Check(row, on)
            });
            ui.button(Button::new("Apply").on_click(FormMsg::Press(row)));
        });
    }
}

impl App for Form {
    type Message = FormMsg;

    fn update(&mut self, message: FormMsg, _: &mut Effects<'_, FormMsg>) {
        match message {
            FormMsg::Tick => {
                self.tick += 1;
                if self.change == Change::OneRow {
                    let row = self.tick % SHOWN;
                    self.texts[row] = format!("Row {row} at {}", self.tick);
                }
            }
            FormMsg::Name(row, name) => self.names[row] = name,
            FormMsg::Check(row, on) => self.checks[row] = on,
            FormMsg::Press(_) => self.presses += 1,
        }
    }

    fn view(&self, ui: &mut Ui<'_, FormMsg>) {
        ui.keyed("form", |ui| {
            ui.scroll(
                Style::default()
                    .width(Length::Percent(1.0))
                    .height(Length::Percent(1.0)),
                |ui| {
                    ui.label(format!("Frame {}, {} presses", self.tick, self.presses));
                    for row in 0..self.rows {
                        ui.keyed(row.to_string(), |ui| {
                            if self.memo {
                                let shown = (row, &self.names[row], self.checks[row]);
                                ui.memo(&shown, Style::default(), |ui| self.row(ui, row));
                            } else {
                                self.row(ui, row);
                            }
                        });
                    }
                },
            );
        });
    }
}

/// The box of one part of a row of the form: 0 the label, 1 the field,
/// 2 the checkbox, 3 the button.
///
/// # Panics
///
/// Panics when the row is not declared, which a `Form` of that many rows
/// that has had a frame does.
pub fn part(context: &Context, row: usize, part: usize) -> Rect {
    let row = context
        .find(&["form", &row.to_string()])
        .expect("the row is declared");
    let id = context.node(row).expect("the row").children[part];
    context.node(id).expect("the part").bounds
}

/// Rows of a label, a switch, three radio buttons, a progress bar, a
/// spinner and a closed collapsible section: the widgets a settings page is
/// made of that `Form` has none of.
pub struct Controls {
    pub rows: usize,
    tick: usize,
    switches: Vec<bool>,
    picks: Vec<usize>,
    open: Vec<bool>,
}

#[derive(Clone)]
pub enum ControlsMsg {
    Tick,
    Switch(usize, bool),
    Pick(usize, usize),
    Open(usize, bool),
}

impl Controls {
    #[must_use]
    pub fn new(rows: usize) -> Self {
        Self {
            rows,
            tick: 0,
            switches: (0..rows).map(|row| row % 2 == 0).collect(),
            picks: (0..rows).map(|row| row % 3).collect(),
            open: vec![false; rows],
        }
    }

    fn row(&self, ui: &mut Ui<'_, ControlsMsg>, row: usize) {
        ui.row(Style::default().gap(8.0), |ui| {
            ui.label(
                Label::new(format!("Row {row}")).style(Style::default().width(Length::Px(80.0))),
            );
            ui.switch("Enabled", self.switches[row], move |on| {
                ControlsMsg::Switch(row, on)
            });
            for option in 0..3 {
                ui.radio(
                    format!("Option {option}"),
                    self.picks[row],
                    option,
                    move |pick| ControlsMsg::Pick(row, pick),
                );
            }
            ui.progress("Done", Some(0.25 * (row % 4) as f64));
            ui.spinner("Working");
            ui.keyed("section", |ui| {
                ui.collapsible(
                    "Details",
                    self.open[row],
                    move |open| ControlsMsg::Open(row, open),
                    |ui| ui.label("Body"),
                );
            });
        });
    }
}

impl App for Controls {
    type Message = ControlsMsg;

    fn update(&mut self, message: ControlsMsg, _: &mut Effects<'_, ControlsMsg>) {
        match message {
            ControlsMsg::Tick => self.tick += 1,
            ControlsMsg::Switch(row, on) => self.switches[row] = on,
            ControlsMsg::Pick(row, pick) => self.picks[row] = pick,
            ControlsMsg::Open(row, open) => self.open[row] = open,
        }
    }

    fn view(&self, ui: &mut Ui<'_, ControlsMsg>) {
        ui.keyed("controls", |ui| {
            ui.scroll(
                Style::default()
                    .width(Length::Percent(1.0))
                    .height(Length::Percent(1.0)),
                |ui| {
                    ui.label(format!("Frame {}", self.tick));
                    for row in 0..self.rows {
                        ui.keyed(row.to_string(), |ui| self.row(ui, row));
                    }
                },
            );
        });
    }
}

/// The box of one part of a row of the controls: 0 the label, 1 the switch,
/// 2 to 4 the radio buttons, 5 the progress bar, 6 the spinner, 7 the
/// collapsible section.
///
/// # Panics
///
/// Panics when the row is not declared, which a `Controls` of that many rows
/// that has had a frame does.
pub fn controls_part(context: &Context, row: usize, part: usize) -> Rect {
    let row = context
        .find(&["controls", &row.to_string()])
        .expect("the row is declared");
    let id = context.node(row).expect("the row").children[part];
    context.node(id).expect("the part").bounds
}

/// A million rows that are computed, not stored.
struct Rows {
    columns: Vec<GridColumn>,
    /// The cells the application has set, which show in place of the computed
    /// ones: `(row, column)` to text.
    set: HashMap<(usize, usize), String>,
    /// How many times a cell of each row was set. With `revised`, it is the
    /// row's revision, as an application with a large table would give one:
    /// a row is declared again only once a cell of it is set. Without, every
    /// row is declared on every frame.
    changes: HashMap<usize, u64>,
    revised: bool,
}

/// Rows of the table, which are computed and not stored.
pub const ROWS: usize = 1_000_000;

impl ListModel for Rows {
    fn len(&self) -> usize {
        ROWS
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        ((id.0 as usize) < ROWS).then_some(id.0 as usize)
    }
    fn label(&self, index: usize) -> String {
        format!("Row {index}")
    }
    fn row_revision(&self, index: usize) -> Option<u64> {
        self.revised
            .then(|| self.changes.get(&index).copied().unwrap_or(0))
    }
}

impl GridModel for Rows {
    fn columns(&self) -> &[GridColumn] {
        &self.columns
    }
    fn cell(&self, row: usize, column: usize) -> String {
        if let Some(text) = self.set.get(&(row, column)) {
            return text.clone();
        }
        match column {
            0 => format!("{row:07}"),
            1 => ["open", "triaged", "closed"][row % 3].to_owned(),
            _ => format!("{}.{:02}", row % 97, column * 7 % 100),
        }
    }
    fn sort(&mut self, _: usize, _: SortDirection) -> bool {
        false
    }
}

fn viewport() -> VirtualListOptions {
    VirtualListOptions {
        height: 700.0,
        row_height: 24.0,
        ..VirtualListOptions::default()
    }
}

pub struct Table {
    model: Rows,
    state: GridState,
}

#[derive(Clone)]
pub enum TableMsg {
    Reveal(usize),
    /// Sets the text of the cell at a row and a column.
    Cell(usize, usize, String),
    Grid(GridMsg),
}

impl Table {
    #[must_use]
    pub fn new() -> Self {
        let column = GridColumn::new;
        Self {
            model: Rows {
                columns: vec![
                    column("ID", 120.0),
                    column("Status", 140.0),
                    column("Value", 110.0),
                    column("Margin", 110.0),
                    column("Owner", 160.0),
                    column("Updated", 160.0),
                ],
                set: HashMap::new(),
                changes: HashMap::new(),
                revised: true,
            },
            state: GridState::default(),
        }
    }

    /// The table with a model that gives no row revisions, so that every row
    /// is declared on every frame: what [`Table::new`] is compared with.
    #[must_use]
    pub fn unrevised() -> Self {
        let mut table = Self::new();
        table.model.revised = false;
        table
    }

    /// The selected row.
    #[must_use]
    pub fn selected(&self) -> Option<ItemId> {
        self.state.rows.selected()
    }
}

impl Default for Table {
    fn default() -> Self {
        Self::new()
    }
}

impl App for Table {
    type Message = TableMsg;

    fn update(&mut self, message: TableMsg, _: &mut Effects<'_, TableMsg>) {
        match message {
            TableMsg::Reveal(row) => self.state.rows.reveal(ItemId(row as u64)),
            TableMsg::Cell(row, column, text) => {
                self.model.set.insert((row, column), text);
                *self.model.changes.entry(row).or_default() += 1;
            }
            TableMsg::Grid(message) => self.state.apply(&message),
        }
    }

    fn view(&self, ui: &mut Ui<'_, TableMsg>) {
        ui.keyed("grid", |ui| {
            ui.data_grid(&self.model, &self.state, viewport(), TableMsg::Grid);
        });
    }
}

pub struct Outline {
    model: TreeModel,
    state: ListState,
    /// Whether the rows are declared from the `TreeModel`, which gives them
    /// revisions, or from it without them.
    revised: bool,
}

/// A `TreeModel` without the revisions it gives its rows.
struct Unrevised<'a>(&'a TreeModel);

impl ListModel for Unrevised<'_> {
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
    fn depth(&self, index: usize) -> usize {
        self.0.depth(index)
    }
    fn expanded(&self, index: usize) -> Option<bool> {
        self.0.expanded(index)
    }
    fn parent(&self, id: ItemId) -> Option<ItemId> {
        self.0.parent(id)
    }
}

#[derive(Clone)]
pub enum OutlineMsg {
    Reveal(usize),
    /// Collapses or expands the first branch.
    Collapse(bool),
    Tree(GridMsg),
}

/// Nodes of the outline.
pub const NODES: usize = 100_000;

impl Outline {
    /// The outline of 100,000 rows with every parent open.
    #[must_use]
    pub fn new() -> Self {
        Self::with_nodes(NODES)
    }

    /// An outline of `nodes` rows with every parent open.
    ///
    /// # Panics
    ///
    /// Panics if the generated tree repeats an identity, which it does not.
    #[must_use]
    pub fn with_nodes(nodes: usize) -> Self {
        let branch = 100;
        let items = (0..nodes)
            .map(|index| TreeItem {
                id: ItemId(index as u64),
                parent: (index % branch != 0).then(|| ItemId((index / branch * branch) as u64)),
                label: format!("Node {index}"),
                ..TreeItem::default()
            })
            .collect();
        let mut model = TreeModel::new(items).expect("unique identities");
        model.expand_many((0..nodes).step_by(branch).map(|root| ItemId(root as u64)));
        Self {
            model,
            state: ListState::default(),
            revised: true,
        }
    }

    /// The outline with every row declared on every frame: what
    /// [`Outline::new`] is compared with.
    #[must_use]
    pub fn unrevised() -> Self {
        Self {
            revised: false,
            ..Self::new()
        }
    }
}

impl Outline {
    /// The selected node.
    #[must_use]
    pub fn selected(&self) -> Option<ItemId> {
        self.state.selected()
    }
}

impl Default for Outline {
    fn default() -> Self {
        Self::new()
    }
}

impl App for Outline {
    type Message = OutlineMsg;

    fn update(&mut self, message: OutlineMsg, _: &mut Effects<'_, OutlineMsg>) {
        match message {
            OutlineMsg::Reveal(row) => self.state.reveal(ItemId(row as u64)),
            OutlineMsg::Collapse(open) => {
                self.model.set_expanded(ItemId(0), open);
            }
            OutlineMsg::Tree(GridMsg::Select(id)) => self.state.select(Some(id)),
            OutlineMsg::Tree(GridMsg::Expand { row, open }) => {
                self.model.set_expanded(row, open);
            }
            OutlineMsg::Tree(_) => {}
        }
    }

    fn view(&self, ui: &mut Ui<'_, OutlineMsg>) {
        ui.keyed("tree", |ui| {
            if !self.revised {
                let model = Unrevised(&self.model);
                ui.tree_view(&model, &self.state, viewport(), OutlineMsg::Tree);
                return;
            }
            ui.tree_view(&self.model, &self.state, viewport(), OutlineMsg::Tree);
        });
    }
}

pub struct Source {
    document: TextDocument,
}

#[derive(Clone)]
pub enum SourceMsg {
    Type(String),
    Erase,
    Edit(TextOp),
}

impl Source {
    #[must_use]
    pub fn new(lines: usize) -> Self {
        let line = "let value = compute(index, offset) + adjust(previous, 3.14159); // a line";
        let text: String = (0..lines)
            .map(|index| format!("{line} {index}\n"))
            .collect();
        Self {
            document: TextDocument::from_text(&text),
        }
    }

    /// The document, with the caret and selection the input left in it.
    #[must_use]
    pub fn document(&self) -> &TextDocument {
        &self.document
    }
}

impl App for Source {
    type Message = SourceMsg;

    fn update(&mut self, message: SourceMsg, _: &mut Effects<'_, SourceMsg>) {
        match message {
            SourceMsg::Type(text) => {
                self.document.insert(&text);
            }
            SourceMsg::Erase => {
                self.document.backspace(false);
            }
            SourceMsg::Edit(op) => self.document.apply(op),
        }
    }

    fn view(&self, ui: &mut Ui<'_, SourceMsg>) {
        ui.keyed("editor", |ui| {
            ui.code_editor(
                &self.document,
                CodeEditorOptions {
                    line_numbers: true,
                    ..CodeEditorOptions::default()
                },
                SourceMsg::Edit,
            );
        });
    }
}

/// A combo box over thirty choices, on a page with something else on it.
pub struct Picker {
    selected: usize,
    items: Vec<String>,
}

#[derive(Clone)]
pub enum PickerMsg {
    Choose(usize),
}

impl Picker {
    #[must_use]
    pub fn new() -> Self {
        Self {
            selected: 0,
            items: (0..30).map(|item| format!("Choice {item}")).collect(),
        }
    }
}

impl Default for Picker {
    fn default() -> Self {
        Self::new()
    }
}

impl App for Picker {
    type Message = PickerMsg;

    fn update(&mut self, message: PickerMsg, _: &mut Effects<'_, PickerMsg>) {
        let PickerMsg::Choose(item) = message;
        self.selected = item;
    }

    fn view(&self, ui: &mut Ui<'_, PickerMsg>) {
        let items: Vec<&str> = self.items.iter().map(String::as_str).collect();
        ui.keyed("page", |ui| {
            ui.column(Style::default().padding(24.0), |ui| {
                ui.label(format!("Chosen: {}", self.items[self.selected]));
                ui.keyed("pick", |ui| {
                    ui.combo_box("Choice", self.selected, &items, PickerMsg::Choose)
                });
                for line in 0..40 {
                    ui.label(format!("Line {line} of the page under the popup"));
                }
            });
        });
    }
}

/// Labels in columns of a hundred, and one more in the first column that
/// comes and goes: one keyed child added to or removed from a long list.
pub struct List {
    labels: usize,
    extra: bool,
}

#[derive(Clone)]
pub enum ListMsg {
    Toggle,
}

impl List {
    #[must_use]
    pub fn new(labels: usize) -> Self {
        Self {
            labels,
            extra: false,
        }
    }
}

impl App for List {
    type Message = ListMsg;

    fn update(&mut self, ListMsg::Toggle: ListMsg, _: &mut Effects<'_, ListMsg>) {
        self.extra = !self.extra;
    }

    fn view(&self, ui: &mut Ui<'_, ListMsg>) {
        for group in 0..self.labels.div_ceil(100) {
            ui.keyed(format!("group-{group}"), |ui| {
                ui.column(Style::default().width(Length::Px(400.0)), |ui| {
                    for item in group * 100..((group + 1) * 100).min(self.labels) {
                        ui.keyed(item.to_string(), |ui| ui.label(format!("Item {item:05}")));
                    }
                    if self.extra && group == 0 {
                        ui.keyed("extra", |ui| ui.label("Temporary row"));
                    }
                });
            });
        }
    }
}

/// Cells of the wall of `animation/transitions`.
pub const CELLS: usize = 400;

/// Cells whose colour is retargeted every twentieth frame. The frames between
/// are interpolation over the retained tree.
pub struct Wall {
    pub lit: bool,
    pub cells: usize,
}

impl Wall {
    /// A wall of `cells` cells, lit.
    #[must_use]
    pub fn new(cells: usize) -> Self {
        Self { lit: true, cells }
    }
}

#[derive(Clone)]
pub enum WallMsg {
    Retarget(bool),
}

impl App for Wall {
    type Message = WallMsg;

    fn update(&mut self, message: WallMsg, _: &mut Effects<'_, WallMsg>) {
        let WallMsg::Retarget(lit) = message;
        self.lit = lit;
    }

    fn view(&self, ui: &mut Ui<'_, WallMsg>) {
        ui.keyed("wall", |ui| {
            ui.row(Style::default(), |ui| {
                for index in 0..self.cells {
                    let shade = (index % 8) as u8 * 24;
                    ui.keyed(format!("cell{index}"), |ui| {
                        ui.label(
                            Label::new("*").style(
                                Style::default()
                                    .width(Length::Px(20.0))
                                    .background(if self.lit {
                                        Color::rgb(220, 40 + shade, 60)
                                    } else {
                                        Color::rgb(40, 60 + shade, 220)
                                    })
                                    .transition(Transition::new(300).easing(Easing::EaseInOut)),
                            ),
                        );
                    });
                }
            });
        });
    }
}

/// Paragraphs that wrap to the width of the window.
pub struct Article {
    paragraphs: Vec<String>,
}

impl Article {
    #[must_use]
    pub fn new() -> Self {
        let sentence = "The quick brown fox jumps over the lazy dog, and the dog, \
                        being lazy, lets it; ";
        Self {
            paragraphs: (0..40)
                .map(|paragraph| format!("Paragraph {paragraph}. {}", sentence.repeat(5)))
                .collect(),
        }
    }
}

impl Default for Article {
    fn default() -> Self {
        Self::new()
    }
}

impl App for Article {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Effects<'_, ()>) {}

    fn view(&self, ui: &mut Ui<'_, ()>) {
        ui.keyed("article", |ui| {
            ui.scroll(
                Style::default()
                    .width(Length::Percent(1.0))
                    .height(Length::Percent(1.0))
                    .padding(16.0),
                |ui| {
                    for paragraph in &self.paragraphs {
                        ui.label(
                            Label::new(paragraph.as_str()).style(
                                Style::default()
                                    .width(Length::Percent(1.0))
                                    .wrap(TextWrap::Word),
                            ),
                        );
                    }
                },
            );
        });
    }
}

/// `rows` rows of a label, a field, a checkbox and a button, keyed under
/// `tag` so that two pages share no node, and answering every input with
/// `idle`: what a tab or a pane of an application holds.
fn page<M: Clone + 'static>(ui: &mut Ui<'_, M>, tag: usize, rows: usize, idle: &M) {
    for row in 0..rows {
        ui.keyed(format!("{tag}-{row}"), |ui| {
            ui.row(Style::default().gap(8.0), |ui| {
                ui.label(
                    Label::new(format!("Row {row}"))
                        .style(Style::default().width(Length::Px(220.0))),
                );
                let (field, check) = (idle.clone(), idle.clone());
                ui.text_input("Name", "", move |_| field.clone());
                ui.checkbox("Enabled", false, move |_| check.clone());
                ui.button(Button::new("Apply").on_click(idle.clone()));
            });
        });
    }
}

/// Tabs in a strip, each over a page of its own.
pub const TABS: usize = 10;

/// Rows of a page of the tabs or of a pane, four widgets each.
pub const PAGE_ROWS: usize = 25;

/// Ten tabs, each over a page of 100 widgets that no other tab shares, so that
/// choosing one declares a new page and drops the one before.
pub struct Tabbed {
    selected: usize,
}

#[derive(Clone)]
pub enum TabbedMsg {
    Select(usize),
    Idle,
}

impl Tabbed {
    #[must_use]
    pub fn new() -> Self {
        Self { selected: 0 }
    }

    /// The tab that is shown.
    #[must_use]
    pub fn selected(&self) -> usize {
        self.selected
    }
}

impl Default for Tabbed {
    fn default() -> Self {
        Self::new()
    }
}

impl App for Tabbed {
    type Message = TabbedMsg;

    fn update(&mut self, message: TabbedMsg, _: &mut Effects<'_, TabbedMsg>) {
        if let TabbedMsg::Select(tab) = message {
            self.selected = tab;
        }
    }

    fn view(&self, ui: &mut Ui<'_, TabbedMsg>) {
        let tabs: Vec<Tab> = (0..TABS)
            .map(|tab| Tab::new(format!("Tab {tab}")))
            .collect();
        ui.keyed("tabs", |ui| {
            ui.tabs(self.selected, &tabs, TabbedMsg::Select, |ui, tab| {
                page(ui, tab, PAGE_ROWS, &TabbedMsg::Idle);
            });
        });
    }
}

/// Two panes of 100 widgets each on either side of a divider that is dragged.
pub struct Panes {
    ratio: f32,
}

#[derive(Clone)]
pub enum PanesMsg {
    Ratio(f32),
    Idle,
}

impl Panes {
    /// Panes of the same width.
    #[must_use]
    pub fn new() -> Self {
        Self { ratio: 0.5 }
    }
}

impl Default for Panes {
    fn default() -> Self {
        Self::new()
    }
}

impl App for Panes {
    type Message = PanesMsg;

    fn update(&mut self, message: PanesMsg, _: &mut Effects<'_, PanesMsg>) {
        if let PanesMsg::Ratio(ratio) = message {
            self.ratio = ratio;
        }
    }

    fn view(&self, ui: &mut Ui<'_, PanesMsg>) {
        ui.keyed("split", |ui| {
            ui.split(
                self.ratio,
                Axis::Horizontal,
                SplitOptions::default(),
                PanesMsg::Ratio,
                |ui| page(ui, 0, PAGE_ROWS, &PanesMsg::Idle),
                |ui| page(ui, 1, PAGE_ROWS, &PanesMsg::Idle),
            );
        });
    }
}

/// Rows of the pane of `Sidebar` that is scrolled.
const SIDE_ROWS: usize = 50;

/// Rows of the pane beside it, four widgets each.
const MAIN_ROWS: usize = 250;

/// A pane of 50 rows beside one of 1,000 widgets, each scrolling on its own:
/// a wheel over the first moves a small part of the window.
pub struct Sidebar;

impl App for Sidebar {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Effects<'_, ()>) {}

    fn view(&self, ui: &mut Ui<'_, ()>) {
        let fill = || {
            Style::default()
                .width(Length::Percent(1.0))
                .height(Length::Percent(1.0))
        };
        ui.keyed("split", |ui| {
            ui.split(
                0.5,
                Axis::Horizontal,
                SplitOptions::default(),
                |_| (),
                |ui| {
                    ui.keyed("side", |ui| {
                        ui.scroll(fill(), |ui| page(ui, 0, SIDE_ROWS, &()));
                    });
                },
                |ui| {
                    ui.keyed("main", |ui| {
                        ui.scroll(fill(), |ui| page(ui, 1, MAIN_ROWS, &()));
                    });
                },
            );
        });
    }
}
