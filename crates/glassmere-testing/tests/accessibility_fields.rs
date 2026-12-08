//! `snapshot_accessibility` prints what only some nodes have: the live region
//! of a toast, the description, invalid and required marks of a form field,
//! the axis of a splitter, the place of a list row, a grid cell or a tree row,
//! a drag source's state, a text field's selection and a modal dialog. A
//! regression in any of them shows in the line of the node.
use glassmere_core::{
    App, Axis, DialogOptions, DragPayload, DragSourceBuilder, Effects, FormField, GridColumn,
    GridModel, GridMsg, GridState, ItemId, ListModel, ListState, SortDirection, SplitOptions,
    Style, TextInput, Toast, TreeItem, TreeModel, Ui, VirtualListOptions,
};
use glassmere_scene::Size;
use glassmere_testing::Harness;

#[derive(Clone, Debug)]
enum Msg {
    Toast,
    Text(String),
    Ratio(f32),
    Dialog(bool),
    Grid(GridMsg),
    Tree(GridMsg),
}

/// Two rows of two columns, the first one sortable.
struct Names {
    columns: Vec<GridColumn>,
}

impl ListModel for Names {
    fn len(&self) -> usize {
        2
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        usize::try_from(id.0).ok()
    }
    fn label(&self, index: usize) -> String {
        ["Ada", "Grace"][index].into()
    }
}

impl GridModel for Names {
    fn columns(&self) -> &[GridColumn] {
        &self.columns
    }
    fn cell(&self, row: usize, column: usize) -> String {
        format!("{}{column}", self.label(row))
    }
    fn sort(&mut self, _: usize, _: SortDirection) -> bool {
        true
    }
}

struct Page {
    text: String,
    ratio: f32,
    dialog: bool,
    names: Names,
    grid: GridState,
    tree: TreeModel,
    rows: ListState,
}

impl App for Page {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Toast => {
                effects.toast(Toast::success("Saved"));
            }
            Msg::Text(text) => self.text = text,
            Msg::Ratio(ratio) => self.ratio = ratio,
            Msg::Dialog(open) => self.dialog = open,
            Msg::Grid(message) => self.grid.apply(&message),
            Msg::Tree(GridMsg::Expand { row, open }) => {
                self.tree.set_expanded(row, open);
            }
            Msg::Tree(_) => {}
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.form_field(
            FormField::new("Email")
                .required(true)
                .error("Not an address".to_owned()),
            |ui| {
                ui.text_input(TextInput::new("Email"), &self.text, Msg::Text);
            },
        );
        ui.split(
            self.ratio,
            Axis::Horizontal,
            SplitOptions::default(),
            Msg::Ratio,
            |ui| ui.label("Left"),
            |ui| ui.label("Right"),
        );
        ui.data_grid(
            &self.names,
            &self.grid,
            VirtualListOptions::default(),
            Msg::Grid,
        );
        ui.tree_view(
            &self.tree,
            &self.rows,
            VirtualListOptions::default(),
            Msg::Tree,
        );
        ui.drag_source(
            Style::default(),
            DragSourceBuilder::new("Card", DragPayload::Text("card".into())),
            |ui| ui.label("Card"),
        );
        ui.dialog(
            "confirm",
            self.dialog,
            DialogOptions::new("Delete?"),
            Msg::Dialog,
            |ui| {
                ui.label("Sure?");
            },
        );
    }
}

fn harness() -> Harness<Page> {
    let item = |id, parent: Option<u64>, label: &str| TreeItem {
        id: ItemId(id),
        parent: parent.map(ItemId),
        label: label.into(),
        ..TreeItem::default()
    };
    Harness::app(
        Size::new(500.0, 900.0),
        Page {
            text: String::new(),
            ratio: 0.5,
            dialog: false,
            names: Names {
                columns: vec![
                    GridColumn::new("Name", 100.0).sortable(true),
                    GridColumn::new("Score", 100.0),
                ],
            },
            grid: GridState::default(),
            tree: TreeModel::new(vec![item(1, None, "Folder"), item(2, Some(1), "Child")]).unwrap(),
            rows: ListState::default(),
        },
    )
}

#[test]
fn a_toast_is_a_live_region() {
    let mut harness = harness();
    harness.send(Msg::Toast);
    assert!(
        harness
            .snapshot_accessibility()
            .contains("Status \"Saved\" live=Polite\n"),
        "{}",
        harness.snapshot_accessibility()
    );
}

#[test]
fn a_form_fields_control_shows_its_description_marks_and_selection() {
    let mut harness = harness();
    harness.focus(harness.by_label("Email"));
    harness.type_text("ab");
    assert!(
        harness.snapshot_accessibility().contains(
            "TextInput \"Email\" value=\"ab\" description=\"Not an address\" selection=2..2 \
             [focused] [invalid] [required]\n"
        ),
        "{}",
        harness.snapshot_accessibility()
    );
}

#[test]
fn a_splitter_reports_its_axis() {
    let harness = harness();
    assert!(
        harness
            .snapshot_accessibility()
            .contains("Splitter \"Splitter\" number=50.0 orientation=Horizontal\n"),
        "{}",
        harness.snapshot_accessibility()
    );
}

#[test]
fn grid_cells_and_tree_rows_report_their_place() {
    let mut harness = harness();
    harness.send(Msg::Grid(GridMsg::Sort(0, SortDirection::Ascending)));
    harness.send(Msg::Tree(GridMsg::Expand {
        row: ItemId(1),
        open: true,
    }));
    let text = harness.snapshot_accessibility();
    for line in [
        "Grid \"Items\" collection=0/2 columns=2\n",
        "ColumnHeader \"Name ↑\" collection=0/0 column=0 sort=Ascending\n",
        "Cell \"Grace1\" collection=1/0 column=1\n",
        "Row \"Grace\" selected=false collection=1/2\n",
        "TreeItem \"Folder\" selected=false expanded=true collection=0/2\n",
        "TreeItem \"Child\" selected=false collection=1/2 level=2\n",
    ] {
        assert!(text.contains(line), "{line}\n{text}");
    }
}

#[test]
fn a_drag_source_reports_that_it_is_one() {
    let harness = harness();
    assert!(
        harness
            .snapshot_accessibility()
            .contains("Group \"Card\" drag=source\n"),
        "{}",
        harness.snapshot_accessibility()
    );
}

#[test]
fn an_open_dialog_is_modal() {
    let mut harness = harness();
    harness.send(Msg::Dialog(true));
    assert!(
        harness
            .snapshot_accessibility()
            .contains("Dialog \"Delete?\" [modal]\n"),
        "{}",
        harness.snapshot_accessibility()
    );
}
