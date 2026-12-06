//! A widget declared through `UiWidgets` is identified by the line that
//! calls the trait's method, as an inherent method of `Ui` would be: the
//! caller's location reaches the kernel through the trait.

use glassmere_core::{Context, MonospaceMeasurer, Style, Ui};
use glassmere_scene::Size;
use glassmere_widgets::UiWidgets;

fn view(first: bool) -> impl FnOnce(&mut Ui<'_>) {
    move |ui: &mut Ui<'_>| {
        ui.column(Style::default(), |ui| {
            if first {
                ui.switch("First", false, |_| ());
            }
            ui.switch("Second", false, |_| ());
        });
    }
}

/// The id of the node whose accessible name is `name`.
fn named(context: &Context, name: &str) -> glassmere_core::NodeId {
    let mut pending = vec![context.root()];
    while let Some(id) = pending.pop() {
        let node = context.node(id).expect("a node of the tree");
        if node.semantics.label == name {
            return id;
        }
        pending.extend(node.children.iter().copied());
    }
    panic!("no node is named {name}");
}

#[test]
fn a_widget_keeps_its_node_when_one_declared_on_another_line_goes() {
    let mut context = Context::new();
    let size = Size::new(400.0, 300.0);
    context.run(size, &mut MonospaceMeasurer, view(true));
    let second = named(&context, "Second");
    context.run(size, &mut MonospaceMeasurer, view(false));
    assert_eq!(named(&context, "Second"), second);
}
