//! A resize brings what a virtualised widget declares up to date by itself:
//! one more frame, asked for without input, and then no other.
use glassmere_core::{
    App, CodeEditorOptions, Effects, GridColumn, GridModel, GridMsg, GridState, ItemId, Length,
    ListModel, SortDirection, Style, TextDocument, TextOp, Ui, VirtualListOptions,
};
use glassmere_scene::{Primitive, Size};
use glassmere_testing::Harness;

struct Wide(Vec<GridColumn>);
impl ListModel for Wide {
    fn len(&self) -> usize {
        100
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
impl GridModel for Wide {
    fn columns(&self) -> &[GridColumn] {
        &self.0
    }
    fn cell(&self, row: usize, column: usize) -> String {
        format!("r{row}c{column}")
    }
    fn sort(&mut self, _: usize, _: SortDirection) -> bool {
        false
    }
}

struct Grid {
    rows: Wide,
    state: GridState,
}
impl App for Grid {
    type Message = GridMsg;
    fn update(&mut self, message: GridMsg, _: &mut Effects<'_, GridMsg>) {
        self.state.apply(&message);
    }
    fn view(&self, ui: &mut Ui<'_, GridMsg>) {
        ui.data_grid(
            &self.rows,
            &self.state,
            VirtualListOptions::default().filling(),
            |message| message,
        );
    }
}

struct Editor(TextDocument);
impl App for Editor {
    type Message = TextOp;
    fn update(&mut self, _: TextOp, _: &mut Effects<'_, TextOp>) {}
    fn view(&self, ui: &mut Ui<'_, TextOp>) {
        let options = CodeEditorOptions {
            style: Style::default()
                .width(Length::Percent(1.0))
                .height(Length::Percent(1.0)),
            ..CodeEditorOptions::default()
        };
        ui.code_editor(&self.0, options, |op| op);
    }
}

/// Runs the frames the context asks for, as a host does.
fn settle<S>(ui: &mut Harness<S>) {
    for _ in 0..3 {
        if !ui.context().animating() {
            return;
        }
        ui.run();
    }
    panic!("still asking for frames");
}

fn shows<S>(ui: &Harness<S>, wanted: &str) -> bool {
    ui.context()
        .scene()
        .primitives
        .iter()
        .any(|primitive| match primitive {
            Primitive::RichText { spans, .. } => {
                spans
                    .iter()
                    .map(|span| span.text.as_str())
                    .collect::<String>()
                    == wanted
            }
            Primitive::Text { text, .. } | Primitive::StyledText { text, .. } => &**text == wanted,
            _ => false,
        })
}

#[test]
fn a_wider_window_declares_the_columns_it_now_shows() {
    let columns = (0..30)
        .map(|column| GridColumn::new(format!("C{column}"), 100.0))
        .collect();
    let grid = Grid {
        rows: Wide(columns),
        state: GridState::default(),
    };
    let mut ui = Harness::app(Size::new(400.0, 300.0), grid);
    settle(&mut ui);
    assert!(!shows(&ui, "C12"));

    ui.resize(Size::new(1600.0, 900.0));
    settle(&mut ui);
    assert!(shows(&ui, "C12"), "the header of a column now in view");
    assert!(shows(&ui, "r0c12"), "its cell");

    ui.resize(Size::new(400.0, 300.0));
    settle(&mut ui);
    assert!(!shows(&ui, "C12"));
}

#[test]
fn a_taller_window_declares_the_lines_an_editor_now_shows() {
    let text: String = (0..500).map(|line| format!("line{line}\n")).collect();
    let mut ui = Harness::app(
        Size::new(500.0, 300.0),
        Editor(TextDocument::from_text(&text)),
    );
    settle(&mut ui);
    assert!(!shows(&ui, "line60"));

    ui.resize(Size::new(500.0, 1400.0));
    settle(&mut ui);
    assert!(shows(&ui, "line60"), "a line now in view");
}
