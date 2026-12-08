//! A window with no room, or less than none, still declares, lays out and
//! paints: nothing panics and every box and primitive stays finite.
use glassmere_core::{
    Button, CodeEditorOptions, Context, Label, Length, MonospaceMeasurer, Style, TextDocument, Ui,
};
use glassmere_scene::{Primitive, Size};
use glassmere_widgets::UiWidgets;

fn view(ui: &mut Ui<'_>) {
    let document = TextDocument::from_text("let x = 1;\nlet y = 2;\n");
    ui.keyed("column", |ui| {
        ui.column(Style::default(), |ui| {
            ui.label(Label::new("A label of some length"));
            ui.button(Button::new("Button"));
            ui.switch("Wi-Fi", true, |_| ());
            ui.text_input("Name", "Ada", |_| ());
            ui.slider("Volume", 5.0, 0.0..=10.0, 1.0, |_| ());
            ui.scroll(
                Style::default()
                    .width(Length::Px(80.0))
                    .height(Length::Px(40.0)),
                |ui| {
                    for index in 0..6 {
                        ui.keyed(index.to_string(), |ui| ui.label(format!("Item {index}")));
                    }
                },
            );
            ui.text_area(&document, CodeEditorOptions::default(), |_| ());
        });
    });
}

#[test]
fn a_window_of_no_size_or_a_negative_one_paints_without_panicking_and_stays_finite() {
    for (width, height) in [
        (0.0, 0.0),
        (1.0, 1.0),
        (0.0, 300.0),
        (400.0, 0.0),
        (-5.0, -5.0),
        (-1.0, 300.0),
    ] {
        let mut context = Context::new();
        // A real size first, so the sizes after it change a tree that exists.
        for size in [Size::new(400.0, 300.0), Size::new(width, height)] {
            context.run(size, &mut MonospaceMeasurer, view);
            for node in context.snapshots() {
                let b = node.bounds;
                let at = format!("{width}x{height}, {:?}", node.semantics.role);
                assert!(
                    [b.x, b.y, b.width, b.height].iter().all(|v| v.is_finite()),
                    "{at}: {b:?}"
                );
                assert!(b.width >= 0.0 && b.height >= 0.0, "{at}: {b:?}");
            }
            for primitive in &context.scene().primitives {
                if let Primitive::Quad { rect, .. }
                | Primitive::Text { rect, .. }
                | Primitive::StyledText { rect, .. } = primitive
                {
                    assert!(
                        [rect.x, rect.y, rect.width, rect.height]
                            .iter()
                            .all(|v| v.is_finite()),
                        "{width}x{height}: {rect:?}"
                    );
                }
            }
        }
    }
}
