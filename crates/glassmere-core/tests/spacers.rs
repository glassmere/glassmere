//! `Ui::spacer`, and the spacers the built-in widgets lay out with: they take
//! room but are not reported to assistive technology.

use glassmere_core::{
    Context, ItemId, Length, ListModel, ListState, MonospaceMeasurer, Role, Style, TreeItem,
    TreeModel, Ui, VirtualListOptions,
};
use glassmere_scene::{Point, Size};

const ROOT: Size = Size::new(400.0, 300.0);

/// The nodes a screen reader would meet that say nothing: labels with no
/// text.
fn empty_labels(context: &Context) -> usize {
    context
        .snapshots()
        .iter()
        .filter(|node| node.semantics.role == Role::Label && node.semantics.label.is_empty())
        .count()
}

#[test]
fn a_spacer_pushes_what_follows_to_the_end_and_is_not_reported() {
    let mut context = Context::new();
    context.run(ROOT, &mut MonospaceMeasurer, |ui: &mut Ui<'_>| {
        ui.keyed("row", |ui| {
            ui.row(Style::default().width(Length::Percent(1.0)), |ui| {
                ui.keyed("start", |ui| ui.label("Start"));
                ui.keyed("gap", |ui| ui.spacer(Style::default().grow(1.0)));
                ui.keyed("end", |ui| ui.label("End"));
            });
        });
    });
    let bounds = |key| {
        context
            .node(context.find(&["row", key]).unwrap())
            .unwrap()
            .bounds
    };
    let (start, gap_bounds, end) = (bounds("start"), bounds("gap"), bounds("end"));
    assert_eq!(end.x + end.width, ROOT.width);
    // The spacer takes everything between the two labels but the row's gaps.
    assert!(gap_bounds.x >= start.x + start.width);
    assert!(gap_bounds.x + gap_bounds.width <= end.x);
    assert!(gap_bounds.width > ROOT.width / 2.0);

    let gap = context.find(&["row", "gap"]).unwrap();
    assert!(context.snapshots().iter().all(|node| node.id != gap));
    let middle = Point {
        x: gap_bounds.x + gap_bounds.width / 2.0,
        y: gap_bounds.y + 5.0,
    };
    assert_ne!(context.hit_test(middle), Some(gap));
}

#[test]
fn a_tree_s_indents_and_scroll_room_are_not_empty_labels() {
    let item = |id, parent: Option<u64>| TreeItem {
        id: ItemId(id),
        parent: parent.map(ItemId),
        label: format!("Node {id}"),
        ..TreeItem::default()
    };
    let mut tree = TreeModel::new(vec![item(1, None), item(2, Some(1)), item(3, Some(2))]).unwrap();
    tree.set_expanded(ItemId(1), true);
    tree.set_expanded(ItemId(2), true);
    let list = ListState::default();
    let mut context = Context::new();
    context.run(ROOT, &mut MonospaceMeasurer, |ui: &mut Ui<'_>| {
        let options = VirtualListOptions {
            height: 200.0,
            row_height: 30.0,
            ..VirtualListOptions::default()
        };
        ui.tree_view(&tree, &list, options, |_| ());
    });
    assert_eq!(tree.len(), 3);
    assert_eq!(empty_labels(&context), 0);
    let items = context
        .snapshots()
        .iter()
        .filter(|node| node.semantics.role == Role::TreeItem)
        .count();
    assert_eq!(items, 3);
}
