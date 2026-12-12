//! A password field with a reveal button takes the place the plain field would have had: the row
//! around the field and its button carries what positions, sizes and hides the control, and the
//! field keeps what styles it. Each test lays the same `Style` out as a plain password field and
//! as one with a reveal button, and compares the node keyed "f".

use glassmere_core::{
    Align, AutoEdges, Context, Edges, Label, Length, MonospaceMeasurer, Style, TextInput,
    Transform, Ui,
};
use glassmere_scene::{Affine, Point, Primitive, Rect, Size};

/// A 600 by 400 column holding the field, and a label drawn over it when `cover` is set.
fn lay_out(style: &Style, reveal: bool, cover: bool) -> Context {
    let mut context = Context::new();
    context.run(
        Size::new(800.0, 600.0),
        &mut MonospaceMeasurer,
        |ui: &mut Ui<'_>| {
            ui.keyed("page", |ui| {
                let size = Style::default()
                    .width(Length::Px(600.0))
                    .height(Length::Px(400.0));
                ui.column(size, |ui| {
                    let input = TextInput::new("Password").style(style.clone());
                    let input = if reveal {
                        input.password_with_reveal()
                    } else {
                        input.password()
                    };
                    ui.keyed("f", |ui| {
                        ui.text_input(input, "abc", |_| ());
                    });
                    if cover {
                        let over = Style {
                            offset: Some((5.0, 5.0)),
                            ..Style::default()
                        };
                        ui.keyed("cover", |ui| ui.label(Label::new("COVER").style(over)));
                    }
                });
            });
        },
    );
    context
}

fn bounds(context: &Context, path: &[&str]) -> Rect {
    context.node(context.find(path).unwrap()).unwrap().bounds
}

/// The box of the plain field and of the row around the field and its button.
fn both(style: &Style) -> (Rect, Rect) {
    let outer = |reveal| bounds(&lay_out(style, reveal, false), &["page", "f"]);
    (outer(false), outer(true))
}

/// What `Ui::field_style` gives, with the given changes.
fn field(change: impl FnOnce(&mut Style)) -> Style {
    let mut style = Style {
        width: Length::Px(280.0),
        height: Length::Px(44.0),
        padding: 10.0,
        ..Style::button()
    };
    change(&mut style);
    style
}

fn assert_same_box(style: &Style) {
    let (plain, row) = both(style);
    assert_eq!(row, plain);
    // What placed the row stays off the field inside it, which starts where
    // the row does.
    let field = bounds(&lay_out(style, true, false), &["page", "f", "$field"]);
    assert_eq!((field.x, field.y), (row.x, row.y));
}

#[test]
fn a_margin_moves_the_row_like_the_plain_field() {
    let style = field(|s| {
        s.margin = Edges {
            top: 20.0,
            right: 0.0,
            bottom: 0.0,
            left: 30.0,
        };
    });
    assert_eq!(both(&style).0.x, 30.0);
    assert_same_box(&style);
}

#[test]
fn align_self_places_the_row_like_the_plain_field() {
    let style = field(|s| s.align_self = Some(Align::End));
    assert_eq!(both(&style).0.x, 600.0 - 280.0);
    assert_same_box(&style);
}

#[test]
fn an_auto_margin_places_the_row_like_the_plain_field() {
    let style = field(|s| {
        s.margin_auto = AutoEdges {
            left: true,
            ..AutoEdges::NONE
        }
    });
    assert_eq!(both(&style).0.x, 600.0 - 280.0);
    assert_same_box(&style);
}

#[test]
fn a_maximum_width_limits_the_row_like_the_plain_field() {
    let style = field(|s| s.max_width = Length::Px(120.0));
    assert_eq!(both(&style).0.width, 120.0);
    assert_same_box(&style);
}

#[test]
fn a_minimum_width_widens_the_row_like_the_plain_field() {
    let style = field(|s| {
        s.width = Length::Px(100.0);
        s.min_width = Length::Px(200.0);
    });
    assert_eq!(both(&style).0.width, 200.0);
    assert_same_box(&style);
}

#[test]
fn a_maximum_height_limits_the_row_like_the_plain_field() {
    let style = field(|s| s.max_height = Length::Px(30.0));
    assert_eq!(both(&style).0.height, 30.0);
    assert_same_box(&style);
}

#[test]
fn a_minimum_height_lifts_the_row_the_field_and_the_button_alike() {
    let style = field(|s| {
        s.height = Length::Auto;
        s.min_height = Length::Px(60.0);
    });
    let plain = both(&style).0;
    assert_eq!(plain.height, 60.0);
    let context = lay_out(&style, true, false);
    for path in [
        &["page", "f"][..],
        &["page", "f", "$field"],
        &["page", "f", "$reveal"],
    ] {
        assert_eq!(bounds(&context, path).height, 60.0, "{path:?}");
    }
}

#[test]
fn an_aspect_ratio_sizes_the_row_like_the_plain_field() {
    let style = field(|s| {
        s.height = Length::Auto;
        s.aspect_ratio = Some(4.0);
    });
    assert_eq!(both(&style).0.height, 70.0);
    assert_same_box(&style);
}

#[test]
fn a_basis_sizes_the_row_like_the_plain_field() {
    let style = field(|s| {
        s.height = Length::Auto;
        s.basis = Length::Px(100.0);
    });
    assert_eq!(both(&style).0.height, 100.0);
    assert_same_box(&style);
}

#[test]
fn an_offset_places_the_row_like_the_plain_field() {
    let style = field(|s| s.offset = Some((100.0, 50.0)));
    assert_eq!((both(&style).0.x, both(&style).0.y), (100.0, 50.0));
    assert_same_box(&style);
}

#[test]
fn an_end_offset_pins_the_row_like_the_plain_field() {
    let style = field(|s| s.offset_end = Some((10.0, 20.0)));
    assert_eq!(
        (both(&style).0.x, both(&style).0.y),
        (600.0 - 10.0 - 280.0, 400.0 - 20.0 - 44.0)
    );
    assert_same_box(&style);
}

/// The layers (opacity, transform) around the first text in the scene that contains `text`.
fn layers_around(context: &Context, text: &str) -> Vec<(f32, Affine)> {
    let mut layers = Vec::new();
    for primitive in &context.scene().primitives {
        match primitive {
            Primitive::PushLayer {
                opacity, transform, ..
            } => layers.push((*opacity, *transform)),
            Primitive::PopLayer => {
                layers.pop();
            }
            Primitive::Text { text: t, .. } | Primitive::StyledText { text: t, .. }
                if t.contains(text) =>
            {
                return layers;
            }
            _ => {}
        }
    }
    panic!("no text {text:?} in the scene");
}

#[test]
fn opacity_dims_the_reveal_button_with_the_field() {
    let context = lay_out(&field(|s| s.opacity = 0.5), true, false);
    let shown = |text| {
        layers_around(&context, text)
            .iter()
            .map(|(opacity, _)| opacity)
            .product::<f32>()
    };
    assert_eq!((shown("\u{2022}"), shown("Show")), (0.5, 0.5));
}

#[test]
fn a_transform_moves_the_reveal_button_with_the_field() {
    let style = field(|s| {
        s.transform = Transform {
            translate: (40.0, 0.0),
            ..Transform::IDENTITY
        }
    });
    let context = lay_out(&style, true, false);
    // Where the layers around the text take the origin: the translation, once.
    let moved = |text| {
        let origin = Point { x: 0.0, y: 0.0 };
        layers_around(&context, text)
            .iter()
            .fold(origin, |at, (_, transform)| transform.apply(at))
    };
    let at = Point { x: 40.0, y: 0.0 };
    assert_eq!((moved("\u{2022}"), moved("Show")), (at, at));
}

#[test]
fn a_z_index_raises_the_row_over_a_later_sibling() {
    let paint_index = |context: &Context, text: &str| {
        context
            .scene()
            .primitives
            .iter()
            .position(|primitive| {
                matches!(primitive, Primitive::Text { text: t, .. } | Primitive::StyledText { text: t, .. } if t.contains(text))
            })
            .unwrap()
    };
    let context = lay_out(&field(|s| s.z_index = 1), true, true);
    assert!(paint_index(&context, "COVER") < paint_index(&context, "\u{2022}"));
}

#[test]
fn a_hidden_field_hides_the_reveal_button_too() {
    let context = lay_out(&field(|s| s.hidden = true), true, false);
    for path in [&["page", "f"][..], &["page", "f", "$reveal"]] {
        let clip = context.node(context.find(path).unwrap()).unwrap().clip;
        assert!(clip.width <= 0.0 || clip.height <= 0.0, "{path:?} is drawn");
    }
}
