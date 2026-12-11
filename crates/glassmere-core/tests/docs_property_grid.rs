//! The property grid's filter, its name share and its options, as their documentation describes them.
use glassmere_core::{
    Context, MonospaceMeasurer, PropertyGridOptions, PropertyGridState, PropertyMsg,
};
use glassmere_scene::Size;

/// Pins the `PropertyGridOptions` and `PropertyGridState` docs: the label names
/// the filter box (`Filter` and the label, with the built-in English), no
/// filter box is declared when `filter` is false, the share starts at 0.4 and
/// `apply` clamps it to 0..=1 and ignores a value that is not finite.
#[test]
fn the_label_names_the_filter_box_and_the_share_is_clamped() {
    let state = PropertyGridState::default();
    assert_eq!(state.name_share, 0.4);
    let mut context = Context::new();
    context.run(Size::new(600.0, 400.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("grid", |ui| {
            ui.property_grid(
                &state,
                PropertyGridOptions::new("Shape"),
                |_: PropertyMsg| (),
                |_| {},
            );
        });
        ui.keyed("bare", |ui| {
            ui.property_grid(
                &state,
                PropertyGridOptions::new("Shape").filter(false),
                |_: PropertyMsg| (),
                |_| {},
            );
        });
    });
    let filter = context.find(&["grid", "$filter"]).unwrap();
    assert_eq!(
        context.node(filter).unwrap().semantics.label,
        "Filter Shape"
    );
    assert!(context.find(&["bare", "$filter"]).is_none());

    let mut state = PropertyGridState::default();
    state.apply(&PropertyMsg::NameShare(1.5));
    assert_eq!(state.name_share, 1.0);
    state.apply(&PropertyMsg::NameShare(-0.5));
    assert_eq!(state.name_share, 0.0);
    state.apply(&PropertyMsg::NameShare(0.25));
    state.apply(&PropertyMsg::NameShare(f32::NAN));
    assert_eq!(state.name_share, 0.25);
}
