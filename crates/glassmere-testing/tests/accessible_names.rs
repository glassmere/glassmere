//! What assistive technology calls a node: a popup is named by what opens
//! it, a shortcut is reported beside a name rather than in it, and a data
//! grid's name is not repeated on its rows.
use glassmere_core::{
    App, Command, Effects, GridColumn, GridModel, GridMsg, GridState, ItemId, ListModel, MenuItem,
    Shortcut, SortDirection, Ui, VirtualListOptions,
};
use glassmere_scene::Size;
use glassmere_testing::Harness;

#[derive(Clone, Debug)]
enum Msg {
    Pick,
    Save,
    Grid(GridMsg),
}

struct Names {
    columns: Vec<GridColumn>,
}

impl ListModel for Names {
    fn len(&self) -> usize {
        1
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        usize::try_from(id.0).ok()
    }
    fn label(&self, _: usize) -> String {
        "Ada".into()
    }
}

impl GridModel for Names {
    fn columns(&self) -> &[GridColumn] {
        &self.columns
    }
    fn cell(&self, row: usize, _: usize) -> String {
        self.label(row)
    }
    fn sort(&mut self, _: usize, _: SortDirection) -> bool {
        true
    }
}

struct Page {
    names: Names,
    grid: GridState,
}

impl App for Page {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        if let Msg::Grid(message) = message {
            self.grid.apply(&message);
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.combo_box("Theme", 0, &["Light", "Dark"], |_| Msg::Pick);
        ui.menu(
            "File",
            &[MenuItem {
                hint: "Ctrl+S".into(),
                ..MenuItem::new("Save")
            }],
            |_| Msg::Pick,
        );
        ui.command_button(
            &Command::new("Save file", Some(Shortcut::primary('s'))),
            Msg::Save,
        );
        ui.data_grid(
            &self.names,
            &self.grid,
            VirtualListOptions {
                label: "People".into(),
                ..VirtualListOptions::default()
            },
            Msg::Grid,
        );
    }
}

fn harness() -> Harness<Page> {
    Harness::app(
        Size::new(500.0, 600.0),
        Page {
            names: Names {
                columns: vec![GridColumn::new("Name", 100.0)],
            },
            grid: GridState::default(),
        },
    )
}

fn assert_lines(text: &str, lines: &[&str]) {
    for line in lines {
        assert!(text.contains(line), "{line}\n{text}");
    }
}

#[test]
fn a_combo_boxs_open_list_is_named_by_the_combo_box() {
    let mut harness = harness();
    harness.click(harness.by_label("Theme"));
    assert_lines(&harness.snapshot_accessibility(), &["ListBox \"Theme\"\n"]);
}

#[test]
fn an_open_menu_is_named_by_its_button_and_its_items_by_their_text() {
    let mut harness = harness();
    harness.click(harness.by_label("File"));
    assert_lines(
        &harness.snapshot_accessibility(),
        &[
            "Menu \"File\"\n",
            "MenuItem \"Save\" description=\"Ctrl+S\" shortcut=\"Ctrl+S\"",
        ],
    );
}

#[test]
fn a_command_buttons_shortcut_is_beside_its_name() {
    let harness = harness();
    let shortcut = Shortcut::primary('s').describe();
    assert_lines(
        &harness.snapshot_accessibility(),
        &[&format!(
            "Button \"Save file\" description={shortcut:?} shortcut={shortcut:?}"
        )],
    );
}

#[test]
fn a_data_grids_rows_do_not_repeat_its_name() {
    let harness = harness();
    let text = harness.snapshot_accessibility();
    assert_lines(&text, &["Grid \"People\"", "RowGroup \"\""]);
    assert_eq!(text.matches("\"People\"").count(), 1, "{text}");
}
