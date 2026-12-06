//! Pins what `CpuStats::glyphs` counts: the glyph images looked up while a
//! block of text is laid over a region, whether or not their pixels fall
//! inside the clip, again for each damaged region the block reaches.
use glassmere_render_cpu::CpuRenderer;
use glassmere_scene::{Color, Primitive, Rect, Scene, Size, TextMeasurer, TextStyle, TextWrap};
use glassmere_text::TextSystem;

const SIDE: u32 = 128;

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn glyphs_count_images_looked_up_per_region_even_outside_the_clip() {
    let mut renderer = CpuRenderer::with_text_system(TextSystem::with_fonts([include_bytes!(
        "../../glassmere-render-wgpu/fonts/FiraMono-Regular.ttf"
    )
    .to_vec()]));
    let style = TextStyle {
        font_size: 16.0,
        wrap: TextWrap::None,
        ..TextStyle::default()
    };
    let measured = renderer
        .text_system()
        .measure_styled("HHHHHHHHHH", &style, None);
    let text = |clip: Rect| Scene {
        size: Size::new(SIDE as f32, SIDE as f32),
        primitives: vec![
            Primitive::PushClip(clip),
            Primitive::StyledText {
                rect: rect(2.0, 2.0, measured.width, measured.height),
                text: "HHHHHHHHHH".into(),
                style: style.clone(),
                color: Color(0, 0, 0, 255),
            },
        ],
    };
    let whole = rect(0.0, 0.0, SIDE as f32, SIDE as f32);
    renderer.render([SIDE; 2], 1.0, &text(whole), Color::WHITE);
    let all = renderer.stats().glyphs;
    assert_eq!(all, 10);

    // Only the first letter shows, and all ten are still looked up.
    renderer.render(
        [SIDE; 2],
        1.0,
        &text(rect(0.0, 0.0, 8.0, 30.0)),
        Color::WHITE,
    );
    assert_eq!(renderer.stats().glyphs, all);

    // Two regions far apart over the same block: it is laid over each.
    let scene = text(whole);
    renderer.render([SIDE; 2], 1.0, &scene, Color::WHITE);
    renderer.render_damaged(
        [SIDE; 2],
        1.0,
        &scene,
        Color::WHITE,
        &[rect(0.0, 0.0, 6.0, 30.0), rect(80.0, 0.0, 6.0, 30.0)],
    );
    assert_eq!(renderer.stats().glyphs, 2 * all);
}
