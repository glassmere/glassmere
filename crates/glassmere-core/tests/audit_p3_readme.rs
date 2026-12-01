//! Scratch: README snippet compile check (to be deleted).
use glassmere_core::{Context, MonospaceMeasurer, Ui};
use glassmere_scene::Size;

#[test]
fn readme() {
    let mut context = Context::new();
    context.run(
        Size::new(400.0, 300.0),
        &mut MonospaceMeasurer,
        |ui: &mut Ui<'_>| {
            ui.label("Hello");
        },
    );
    let scene = context.scene();
    assert!(!scene.primitives.is_empty());
}
