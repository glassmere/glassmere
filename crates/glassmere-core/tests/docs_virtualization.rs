//! Pins what the architecture post says about virtualization: a list over a
//! million rows declares only the rows around the visible range.
use glassmere_core::{
    Action, App, AppDriver, Context, Effects, GridMsg, ItemId, ListModel, ListState,
    MonospaceMeasurer, Ui, VirtualListOptions,
};
use glassmere_scene::{Primitive, Size};

struct Million;

impl ListModel for Million {
    fn len(&self) -> usize {
        1_000_000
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

struct Page {
    state: ListState,
}

impl App for Page {
    type Message = GridMsg;

    fn update(&mut self, _: GridMsg, _: &mut Effects<'_, GridMsg>) {}

    fn view(&self, ui: &mut Ui<'_, GridMsg>) {
        ui.keyed("list", |ui| {
            ui.virtual_list(&Million, &self.state, VirtualListOptions::default(), |m| m);
        });
    }
}

/// A list of a million rows keeps a few dozen nodes, not a million.
#[test]
fn a_million_row_list_keeps_a_few_dozen_nodes() {
    let mut page = Page {
        state: ListState::default(),
    };
    let mut context = Context::new();
    let mut driver = AppDriver::new(|| true);
    let stats = driver.frame(
        &mut page,
        &mut context,
        Size::new(400.0, 400.0),
        &mut MonospaceMeasurer,
    );
    let nodes = context.memory().nodes;
    println!("created {} nodes, tree holds {nodes}", stats.created);
    assert!(nodes < 50, "{nodes} nodes for a million rows");

    // Far down the list the realized range is as small, and it is the rows
    // there.
    let list = context.find(&["list"]).unwrap();
    context.action(list, Action::ScrollTo(10_000_000.0));
    driver.frame(
        &mut page,
        &mut context,
        Size::new(400.0, 400.0),
        &mut MonospaceMeasurer,
    );
    let nodes = context.memory().nodes;
    let rows: Vec<String> = context
        .scene()
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Text { text, .. } | Primitive::StyledText { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert!(nodes < 50, "{nodes} nodes for a million rows, scrolled");
    let first: usize = rows[0].trim_start_matches("row ").parse().unwrap();
    assert!(first > 100_000, "{rows:?} are not far down the list");
}
