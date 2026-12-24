//! A shadow is outside its node's box, and the layer a node is drawn in for
//! opacity, a transform or an exit has to reach as far.

use glassmere_core::{
    Context, Easing, Effect, Label, Length, MonospaceMeasurer, Shadow, Style, Transform,
    Transition, Ui,
};
use glassmere_render_cpu::CpuRenderer;
use glassmere_scene::{Color, Size};
use std::time::Duration;

const WIDTH: u32 = 260;
const HEIGHT: u32 = 200;

/// A 120 by 60 card at (60, 60), shown or leaving.
fn card(ui: &mut Ui<'_>, style: Style, shown: bool) {
    let page = Style::default()
        .width(Length::Px(260.0))
        .height(Length::Px(200.0))
        .padding(60.0);
    ui.keyed("page", |ui| {
        ui.column(page, |ui| {
            if shown {
                ui.keyed("card", |ui| {
                    let style = style
                        .width(Length::Px(120.0))
                        .height(Length::Px(60.0))
                        .background(Color::rgb(255, 255, 255))
                        .shadow(Shadow::new(Color(0, 0, 0, 160), 12.0));
                    ui.label(Label::new("").style(style));
                });
            }
        });
    });
}

/// How dark the pixel at `(x, y)` is on a white window, `0` for none of the
/// shadow, in the frame `millis` after the card was first shown.
fn shade(style: Style, millis: u64, x: u32, y: u32) -> u8 {
    let size = Size::new(WIDTH as f32, HEIGHT as f32);
    let mut context = Context::new();
    context.run(size, &mut MonospaceMeasurer, |ui| {
        card(ui, style.clone(), true);
    });
    context.set_now(Duration::from_millis(millis));
    context.run(size, &mut MonospaceMeasurer, |ui| {
        card(ui, style.clone(), millis == 0);
    });
    let mut renderer = CpuRenderer::new();
    let pixels = renderer.render(
        [WIDTH, HEIGHT],
        1.0,
        context.scene(),
        Color::rgb(255, 255, 255),
    );
    255 - pixels[((y * WIDTH + x) * 4) as usize]
}

/// Just left of the card, half way down.
const BESIDE: (u32, u32) = (54, 90);

#[test]
fn a_transparent_card_keeps_its_shadow() {
    let solid = shade(Style::default(), 0, BESIDE.0, BESIDE.1);
    assert!(solid > 20, "{solid}");
    let faded = shade(Style::default().opacity(0.99), 0, BESIDE.0, BESIDE.1);
    assert!(faded.abs_diff(solid) <= 3, "{faded} for {solid}");
}

#[test]
fn a_moved_or_scaled_card_keeps_its_shadow() {
    let solid = shade(Style::default(), 0, BESIDE.0, BESIDE.1);
    let moved = Style::default().transform(Transform::translate(20.0, 0.0));
    let moved = shade(moved, 0, BESIDE.0 + 20, BESIDE.1);
    assert!(moved.abs_diff(solid) <= 3, "{moved} for {solid}");
    // Half again as large about its middle: its left edge is at 30.
    let scaled = shade(Style::default().transform(Transform::scale(1.5)), 0, 21, 90);
    assert!(scaled > 20, "{scaled}");
}

#[test]
fn the_ghost_of_a_card_keeps_its_shadow() {
    let solid = shade(Style::default(), 0, BESIDE.0, BESIDE.1);
    let leaving = Style::default().exit(Effect {
        transition: Transition::new(1000).easing(Easing::Linear),
        ..Effect::slide(0.0, 10.0, 1000)
    });
    // The frame it is removed on, before it has moved or faded.
    let ghost = shade(leaving, 1, BESIDE.0, BESIDE.1);
    assert!(ghost.abs_diff(solid) <= 3, "{ghost} for {solid}");
}
