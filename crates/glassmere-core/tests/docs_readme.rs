//! The code `crates/glassmere-core/README.md` shows, compiled as written: a
//! `Context` declares a view, lays it out and paints it into a scene.
use glassmere_core::{Context, MonospaceMeasurer, Ui};
use glassmere_scene::Size;

/// The README's example declares one label and leaves something in the scene.
#[test]
fn the_readme_example_paints_a_label() {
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
