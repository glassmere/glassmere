//! How an image is sized by its options, and what its alternative text does to what assistive technology sees.
use glassmere_core::{Context, ImageOptions, Length, MonospaceMeasurer, Style};
use glassmere_scene::{Image, Primitive, Size};

/// Pins what the `ImageOptions::style` docs say: with only a height given the
/// width follows the image's aspect ratio, and `opacity` fades the image
/// through a group layer.
#[test]
fn a_given_height_sets_the_width_and_opacity_fades_the_image() {
    let image = Image::from_rgba8(200, 100, vec![255; 200 * 100 * 4]).unwrap();
    let mut context = Context::new();
    context.run(Size::new(600.0, 400.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("tall", |ui| {
            ui.image(
                &image,
                ImageOptions::new("").style(Style::default().height(Length::Px(30.0)).opacity(0.5)),
            );
        });
    });
    let bounds = context
        .node(context.find(&["tall"]).unwrap())
        .unwrap()
        .bounds;
    assert_eq!((bounds.width, bounds.height), (60.0, 30.0));
    assert!(context.scene().primitives.iter().any(
        |primitive| matches!(primitive, Primitive::PushLayer { opacity, .. } if *opacity == 0.5)
    ));
    // The style's own aspect ratio wins over the image's.
    context.run(Size::new(600.0, 400.0), &mut MonospaceMeasurer, |ui| {
        ui.keyed("square", |ui| {
            ui.image(
                &image,
                ImageOptions::new("").style(Style {
                    width: Length::Px(80.0),
                    aspect_ratio: Some(1.0),
                    ..Style::default()
                }),
            );
        });
    });
    let bounds = context
        .node(context.find(&["square"]).unwrap())
        .unwrap()
        .bounds;
    assert_eq!((bounds.width, bounds.height), (80.0, 80.0));
}
