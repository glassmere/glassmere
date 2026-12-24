//! The data grid: typed in-place editing with a cell cursor, and columns the
//! user resizes, reorders and hides. F2, Enter, a second click or typing opens
//! a cell; Enter stores and moves down, Tab stores and moves sideways, Escape
//! cancels. Right-click a header, or press Shift+F10 on it, for its menu,
//! which also freezes columns. Name and City can be filtered. A totals row stays
//! under the body. The grid is wider than its window: Id and Name stay while
//! the rest scrolls sideways. Numbers are right-aligned with their headings and
//! totals, and a loss is red.
use glassmere::{
    App, AppOptions, CellEditor, CellStyle, CellValue, Color, CoreError, Effects, GridColumn,
    GridModel, GridMsg, GridState, ItemId, Label, Length, ListModel, NumberOptions, Size,
    SortDirection, Style, TextAlign, TextWrap, Ui, VirtualListOptions, run, text_matches,
};

const CITIES: [&str; 6] = ["Berlin", "Brno", "Lisbon", "Prague", "Vienna", "Zagreb"];
const FIRST: [&str; 8] = [
    "Ada", "Alan", "Edsger", "Grace", "Ken", "Linus", "Margaret", "Niklaus",
];
const LAST: [&str; 7] = [
    "Hopper", "Kay", "Lamport", "Liskov", "Ritchie", "Turing", "Wirth",
];

struct Person {
    id: u64,
    name: String,
    city: usize,
    age: f64,
    salary: f64,
    active: bool,
    /// How much the salary changed in the last year, in percent.
    change: f64,
    /// How many times a cell of this row was edited.
    edits: u64,
}

struct People {
    columns: Vec<GridColumn>,
    /// Everyone; `rows` is the part the filters let through.
    everyone: Vec<Person>,
    rows: Vec<usize>,
}

impl People {
    fn new(count: u64) -> Self {
        let money = NumberOptions::default()
            .range(0.0, 500_000.0)
            .step(100.0)
            .suffix(" €");
        let age = NumberOptions::default().range(18.0, 99.0);
        Self {
            columns: vec![
                GridColumn::new("Id", 70.0).sortable(true),
                GridColumn::new("Name", 190.0)
                    .sortable(true)
                    .filterable(true)
                    .editor(CellEditor::Text),
                GridColumn::new("City", 130.0)
                    .sortable(true)
                    .filterable(true)
                    .editor(CellEditor::Choice(CITIES.map(String::from).to_vec())),
                GridColumn::new("Age", 80.0)
                    .sortable(true)
                    .editor(CellEditor::number(age)),
                GridColumn::new("Salary", 130.0)
                    .sortable(true)
                    .editor(CellEditor::number(money)),
                GridColumn::new("Active", 80.0).editor(CellEditor::Bool),
                GridColumn::new("Email", 260.0),
                GridColumn::new("Department", 170.0),
                GridColumn::new("Badge", 150.0),
                GridColumn::new("Change", 100.0),
            ],
            rows: (0..count as usize).collect(),
            everyone: (0..count)
                .map(|id| Person {
                    id,
                    name: format!(
                        "{} {}",
                        FIRST[(id * 5 % 8) as usize],
                        LAST[(id * 3 % 7) as usize]
                    ),
                    city: (id * 7 % 6) as usize,
                    age: 22.0 + (id * 13 % 40) as f64,
                    salary: 32_000.0 + (id * 7919 % 900) as f64 * 100.0,
                    active: id % 4 != 0,
                    change: ((id * 37 % 21) as f64 - 6.0) / 2.0,
                    edits: 0,
                })
                .collect(),
        }
    }

    fn person(&self, row: usize) -> &Person {
        &self.everyone[self.rows[row]]
    }
}

impl ListModel for People {
    fn len(&self) -> usize {
        self.rows.len()
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(self.person(index).id)
    }
    // A linear search; keep an id-to-row map once there are more than a few thousand rows.
    fn index_of(&self, id: ItemId) -> Option<usize> {
        self.rows
            .iter()
            .position(|person| self.everyone[*person].id == id.0)
    }
    fn label(&self, index: usize) -> String {
        self.person(index).name.clone()
    }
    // A row is declared again only after an edit to it, not on every frame.
    fn row_revision(&self, index: usize) -> Option<u64> {
        Some(self.person(index).edits)
    }
}

impl GridModel for People {
    fn columns(&self) -> &[GridColumn] {
        &self.columns
    }
    fn cell(&self, row: usize, column: usize) -> String {
        let person = self.person(row);
        match column {
            0 => format!("#{}", person.id),
            1 => person.name.clone(),
            2 => CITIES[person.city].into(),
            3 => person.age.to_string(),
            4 => format!("{} €", person.salary),
            5 => if person.active { "✓" } else { "" }.into(),
            6 => format!(
                "{}@example.test",
                person.name.to_lowercase().replace(' ', ".")
            ),
            7 => ["Research", "Design", "Support", "Sales"][(person.id % 4) as usize].into(),
            8 => format!("B-{:05}", person.id * 37 % 100_000),
            _ => format!("{:+.1} %", person.change),
        }
    }
    // Numbers end where their heading and their total do; a tick is centred.
    fn column_align(&self, column: usize) -> TextAlign {
        match column {
            3 | 4 | 9 => TextAlign::End,
            5 => TextAlign::Center,
            _ => TextAlign::Start,
        }
    }
    // What a cell shows is what makes a row new, so a row is restyled when it
    // is edited and not otherwise: `row_revision` below is the edit count.
    fn cell_style(&self, row: usize, column: usize) -> CellStyle {
        let person = self.person(row);
        match column {
            5 if person.active => CellStyle::default().foreground(Color::rgb(22, 163, 74)),
            9 if person.change < 0.0 => CellStyle::default()
                .foreground(Color::rgb(220, 38, 38))
                .background(Color(220, 38, 38, 36)),
            9 => CellStyle::default().foreground(Color::rgb(22, 163, 74)),
            _ => CellStyle::default(),
        }
    }
    fn value(&self, row: usize, column: usize) -> CellValue {
        let person = self.person(row);
        match column {
            2 => CellValue::Choice(person.city),
            3 => CellValue::Number(person.age),
            4 => CellValue::Number(person.salary),
            5 => CellValue::Bool(person.active),
            _ => CellValue::Text(self.cell(row, column)),
        }
    }
    fn set_cell(&mut self, row: usize, column: usize, value: CellValue) -> Result<(), CoreError> {
        let person = &mut self.everyone[self.rows[row]];
        match (column, value) {
            (1, CellValue::Text(name)) if name.trim().is_empty() => {
                return Err(CoreError::Cell("A name is required.".into()));
            }
            (1, CellValue::Text(name)) => person.name = name.trim().into(),
            (2, CellValue::Choice(city)) => person.city = city,
            (3, CellValue::Number(age)) => person.age = age,
            (4, CellValue::Number(salary)) => person.salary = salary,
            (5, CellValue::Bool(active)) => person.active = active,
            _ => return Err(CoreError::Cell("This cell cannot be edited.".into())),
        }
        person.edits += 1;
        Ok(())
    }
    fn sort(&mut self, column: usize, direction: SortDirection) -> bool {
        let everyone = &self.everyone;
        self.rows.sort_by(|a, b| {
            let (a, b) = (&everyone[*a], &everyone[*b]);
            let by_column = match column {
                1 => a.name.cmp(&b.name),
                2 => CITIES[a.city].cmp(CITIES[b.city]),
                3 => a.age.total_cmp(&b.age),
                4 => a.salary.total_cmp(&b.salary),
                _ => std::cmp::Ordering::Equal,
            };
            // Equal rows keep one order however often they are sorted.
            by_column.then(a.id.cmp(&b.id))
        });
        if direction == SortDirection::Descending {
            self.rows.reverse();
        }
        true
    }
    fn filter(&mut self, filters: &[(usize, &str)]) -> bool {
        // Sorting is kept: the rows that pass stay in their current order,
        // and the ones that come back are appended in id order.
        let passes = |person: &Person| {
            filters.iter().all(|(column, text)| match column {
                1 => text_matches(&person.name, text),
                _ => text_matches(CITIES[person.city], text),
            })
        };
        let mut rows: Vec<usize> = self
            .rows
            .iter()
            .copied()
            .filter(|row| passes(&self.everyone[*row]))
            .collect();
        for (row, person) in self.everyone.iter().enumerate() {
            if passes(person) && !rows.contains(&row) {
                rows.push(row);
            }
        }
        self.rows = rows;
        true
    }
    /// A totals row over the people the filters let through.
    fn footer(&self) -> Vec<Vec<String>> {
        let (age, salary, change) = self.rows.iter().map(|row| &self.everyone[*row]).fold(
            (0.0, 0.0, 0.0),
            |(age, salary, change), person| {
                (
                    age + person.age,
                    salary + person.salary,
                    change + person.change,
                )
            },
        );
        let count = self.rows.len();
        let mut totals = vec![
            "Total".into(),
            format!("{count} people"),
            String::new(),
            format!("avg {:.1}", age / count.max(1) as f64),
            format!("{salary} €"),
        ];
        totals.resize(9, String::new());
        totals.push(format!("avg {:+.1} %", change / count.max(1) as f64));
        vec![totals]
    }
}

/// The application: the people, the grid's state, and what the status line
/// shows. The grid sends `GridMsg`s; `update` applies them to its state and
/// calls the model for the changes that are the model's to make.
struct Directory {
    people: People,
    grid: GridState,
    last: String,
    /// Why the model refused the last edit, until one is stored.
    error: Option<String>,
}

impl App for Directory {
    type Message = GridMsg;

    fn update(&mut self, message: GridMsg, _: &mut Effects<'_, GridMsg>) {
        self.grid.apply(&message);
        match message {
            GridMsg::Sort(column, direction) => {
                self.people.sort(column, direction);
            }
            GridMsg::FiltersApplied => {
                let filters: Vec<(usize, &str)> = self
                    .grid
                    .applied_filters()
                    .iter()
                    .map(|(column, text)| (*column, text.as_str()))
                    .collect();
                self.people.filter(&filters);
                // The rows that came back are still unsorted.
                if let Some((column, direction)) = self.grid.sort {
                    self.people.sort(column, direction);
                }
            }
            GridMsg::Edit { row, column, value } => {
                if let Some(index) = self.people.index_of(row) {
                    match self.people.set_cell(index, column, value) {
                        Ok(()) => {
                            self.error = None;
                            self.last = format!(
                                "stored {} of #{}",
                                self.people.columns[column].label, row.0
                            );
                        }
                        Err(error) => {
                            let error = error.to_string();
                            self.grid.refuse_edit(row, column, error.clone());
                            self.error = Some(error);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn view(&self, ui: &mut Ui<'_, GridMsg>) {
        let page = Style {
            padding: 24.0,
            gap: 12.0,
            width: Length::Percent(1.0),
            height: Length::Percent(1.0),
            ..Style::default()
        };
        // Text that wraps in a narrow window instead of running out of it.
        let wrapped = Style {
            width: Length::Percent(1.0),
            wrap: TextWrap::Word,
            ..Style::default()
        };
        // A scroll view, so that a window shorter than the grid can reach its
        // footer and its sideways scrollbar.
        ui.scroll(page, |ui| {
            ui.label(
                Label::new(format!(
                    "People · {} of {} rows",
                    self.people.rows.len(),
                    self.people.everyone.len()
                ))
                .style(Style {
                    font_size: Some(24.0),
                    ..wrapped.clone()
                }),
            );
            ui.label(
                Label::new(
                    "F2, Enter, a second click or typing edits · Enter stores, Tab moves on, Esc \
                     cancels · Shift+wheel scrolls sideways",
                )
                .style(wrapped.clone()),
            );
            let options = VirtualListOptions {
                label: "People".into(),
                height: 460.0,
                ..VirtualListOptions::default()
            };
            ui.data_grid(&self.people, &self.grid, options, |message| message);
            let status = match &self.error {
                Some(error) => format!("Not stored: {error}"),
                None => format!("Last change: {}", self.last),
            };
            ui.label(Label::new(status).style(wrapped));
        });
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    run(
        AppOptions {
            title: "Glassmere / Data grid".into(),
            size: Size::new(860.0, 640.0),
            frame_limit: smoke.then_some(3),
            ..AppOptions::default()
        },
        directory(),
    )?;
    Ok(())
}

fn directory() -> Directory {
    let mut grid = GridState::default();
    // Id and Name stay in place while the other columns scroll sideways.
    grid.columns.frozen = 2;
    Directory {
        people: People::new(2000),
        grid,
        last: String::from("nothing yet"),
        error: None,
    }
}

#[cfg(test)]
#[path = "tests/reachable/mod.rs"]
mod reachable;

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere_testing::Harness;

    fn people(size: Size) -> Harness<Directory> {
        let mut harness = Harness::app(size, directory());
        harness.run();
        harness
    }

    #[test]
    fn the_default_window_shows_the_whole_grid() {
        let harness = people(Size::new(860.0, 640.0));
        assert_eq!(reachable::scroll(harness.context()).maximum_x, 0.0);
        assert_eq!(
            reachable::out_of_reach(harness.context()),
            Vec::<String>::new()
        );
        // The status is under the grid, and in the window.
        let status = harness.bounds(harness.by_label("Last change: nothing yet"));
        assert!(
            status.y + status.height <= 640.0,
            "the status is at {status:?}"
        );
    }

    #[test]
    fn a_small_window_wraps_the_help_and_scrolls_to_the_footer_and_the_status() {
        let mut harness = people(Size::new(400.0, 300.0));
        assert_eq!(
            reachable::out_of_reach(harness.context()),
            Vec::<String>::new()
        );
        let help = harness
            .context()
            .snapshots()
            .into_iter()
            .find(|node| node.semantics.label.starts_with("F2, Enter"))
            .expect("the help line");
        assert!(
            help.bounds.width <= 400.0 - 48.0 + 0.5,
            "the help is {} wide",
            help.bounds.width
        );
        assert!(
            help.bounds.height > 30.0,
            "the help is one line, {} tall",
            help.bounds.height
        );
        reachable::scroll_to_end(&mut harness);
        // The status is the last thing on the page, below the grid's footer
        // and its sideways scrollbar.
        let status = harness.bounds(harness.by_label("Last change: nothing yet"));
        assert!(
            status.y + status.height <= 300.0,
            "the status ends at {}",
            status.y + status.height
        );
        let footer = harness.bounds(harness.by_label("2000 people"));
        assert!(
            footer.y >= 0.0 && footer.y + footer.height <= 300.0,
            "the footer is at {footer:?}"
        );
    }

    #[test]
    fn rows_that_a_filter_gives_back_are_sorted_like_the_rest() {
        let mut harness = people(Size::new(860.0, 640.0));
        harness.send(GridMsg::Sort(1, SortDirection::Ascending));
        let filter = |harness: &mut Harness<Directory>, text: &str| {
            harness.send(GridMsg::Filter {
                column: 1,
                text: text.into(),
            });
            harness.send(GridMsg::FiltersApplied);
        };
        filter(&mut harness, "Ada");
        filter(&mut harness, "");
        let people = &harness.state().people;
        assert_eq!(people.rows.len(), 2000);
        assert!((1..people.rows.len()).all(|row| people.cell(row - 1, 1) <= people.cell(row, 1)));
    }

    #[test]
    fn a_descending_sort_stays_put_when_it_is_made_again() {
        let mut harness = people(Size::new(860.0, 640.0));
        harness.send(GridMsg::Sort(2, SortDirection::Descending));
        let sorted = harness.state().people.rows.clone();
        harness.send(GridMsg::FiltersApplied);
        assert!(harness.state().people.rows == sorted);
    }

    #[test]
    fn the_heading_writes_both_row_counts_alike() {
        let harness = people(Size::new(860.0, 640.0));
        harness.by_label("People · 2000 of 2000 rows");
    }
}
