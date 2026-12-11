//! `Align::Baseline` lines the children of a row up by the baseline of their
//! text. It does nothing in a column, where it used to move the children over
//! one another.
use glassmere_core::{Align, Context, Label, MonospaceMeasurer, NodeId, Style};
use glassmere_scene::Size;

fn bounds(context: &Context, path: &[&str]) -> glassmere_scene::Rect {
    let id: NodeId = context.find(path).expect("the node");
    context.node(id).unwrap().bounds
}

fn text(size: f32) -> Label {
    Label::new("Text").style(Style::default().font_size(size))
}

#[test]
fn a_column_with_baseline_alignment_stacks_its_children_as_it_does_without() {
    let mut context = Context::new();
    context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("column", |ui| {
            ui.column(
                Style::default().align_items(Align::Baseline).gap(0.0),
                |ui| {
                    ui.keyed("a", |ui| ui.label(text(12.0)));
                    ui.keyed("b", |ui| ui.label(text(32.0)));
                },
            );
        });
    });
    let a = bounds(&context, &["column", "a"]);
    let b = bounds(&context, &["column", "b"]);
    // One under the other, in the order declared, touching and not overlapping.
    assert!(a.y < b.y, "{a:?} {b:?}");
    assert!((a.y + a.height - b.y).abs() < 0.01, "{a:?} {b:?}");
}

#[test]
fn a_row_with_baseline_alignment_still_lines_its_text_up() {
    let mut context = Context::new();
    context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("row", |ui| {
            ui.row(
                Style::default().align_items(Align::Baseline).gap(0.0),
                |ui| {
                    ui.keyed("a", |ui| ui.label(text(12.0)));
                    ui.keyed("b", |ui| ui.label(text(32.0)));
                },
            );
        });
    });
    let a = bounds(&context, &["row", "a"]);
    let b = bounds(&context, &["row", "b"]);
    // The small text sits lower than the top of the large one: the baselines
    // meet, so the bottoms of the two boxes are not what lines up.
    assert!(a.y > b.y, "{a:?} {b:?}");
}
