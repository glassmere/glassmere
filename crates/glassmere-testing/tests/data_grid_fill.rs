use glassmere_core::{
    App, Effects, GridColumn, GridModel, GridMsg, GridState, ItemId, Length, ListModel,
    SortDirection, Style, Ui, VirtualListOptions,
};
use glassmere_scene::Size;
use glassmere_testing::Harness;

struct Rows {
    cols: Vec<GridColumn>,
}
impl ListModel for Rows {
    fn len(&self) -> usize {
        1000
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(index as u64)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        Some(id.0 as usize)
    }
    fn label(&self, index: usize) -> String {
        format!("row {index}")
    }
}
impl GridModel for Rows {
    fn columns(&self) -> &[GridColumn] {
        &self.cols
    }
    fn cell(&self, row: usize, column: usize) -> String {
        format!("{row}/{column}")
    }
    fn sort(&mut self, _: usize, _: SortDirection) -> bool {
        false
    }
}
struct Page {
    rows: Rows,
    state: GridState,
}
#[derive(Clone)]
enum Msg {
    Grid(GridMsg),
}
impl App for Page {
    type Message = Msg;
    fn update(&mut self, Msg::Grid(m): Msg, _: &mut Effects<'_, Msg>) {
        self.state.apply(&m);
    }
    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.keyed("page", |ui| {
            ui.column(
                Style::default()
                    .width(Length::Percent(1.0))
                    .height(Length::Percent(1.0)),
                |ui| {
                    ui.label("header");
                    ui.keyed("grid", |ui| {
                        ui.data_grid(
                            &self.rows,
                            &self.state,
                            VirtualListOptions::default().filling(),
                            Msg::Grid,
                        );
                    });
                },
            );
        });
    }
}
/// A grid that fills what its parent leaves, under a label, is as tall as
/// that room and shows rows in it, as a list does.
#[test]
fn a_filling_grid_takes_the_room_its_parent_leaves() {
    let page = Page {
        rows: Rows {
            cols: vec![GridColumn::new("A", 100.0)],
        },
        state: GridState::default(),
    };
    let mut ui = Harness::app(Size::new(400.0, 600.0), page);
    ui.run();

    let grid = ui
        .context()
        .node(ui.find(&["page", "grid"]))
        .unwrap()
        .bounds;
    // Whatever the label and the gap leave of the window.
    let room = 600.0 - grid.y;
    assert!(
        (grid.height - room).abs() < 1.0,
        "the grid is {} tall where {room} is left",
        grid.height
    );

    // The rows area shares it with the header, and is not empty.
    let rows = ui
        .context()
        .node(ui.find(&["page", "grid", "$rows"]))
        .unwrap()
        .bounds;
    assert!(
        rows.height > room - 80.0,
        "the rows are {} tall",
        rows.height
    );
}
