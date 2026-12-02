//! `Action::SetText` replaces the text of a field. Selectable text is read
//! only: it can be selected from, and the action is refused.
use glassmere_core::{Action, Context, Label, MonospaceMeasurer};
use glassmere_scene::Size;

#[test]
fn set_text_on_selectable_text_is_refused_and_changes_nothing() {
    let mut context = Context::new();
    context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("label", |ui| ui.label(Label::new("Read only").selectable()));
    });
    let id = context.find(&["label"]).expect("the label");
    assert!(!context.action(id, Action::SetText("Changed".into())));
    assert_eq!(context.details(id).unwrap().text, "Read only");
}
