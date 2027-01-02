//! What a scroll view scrolls fades into a colour at the edge that hides more
//! of it, drawn by the real CPU renderer.
use glassmere_core::{Context, Length, MonospaceMeasurer, ScrollFade, Style, Ui};
use glassmere_render_cpu::CpuRenderer;
use glassmere_scene::{Color, Size};

const SIDE: u32 = 100;
const PAPER: Color = Color::rgb(20, 40, 60);

/// The red of a red page of 300 in a view of 100, down the middle of the view.
fn reds(view: Style) -> Vec<u8> {
    let view = view
        .width(Length::Px(SIDE as f32))
        .height(Length::Px(SIDE as f32))
        .background(PAPER);
    let page = Style::default()
        .width(Length::Px(SIDE as f32))
        .height(Length::Px(300.0))
        .background(Color::rgb(255, 0, 0));
    let mut context = Context::new();
    context.run(
        Size::new(SIDE as f32, SIDE as f32),
        &mut MonospaceMeasurer,
        |ui: &mut Ui<'_>| {
            ui.scroll(view, |ui| {
                ui.container(page, |_| {});
            });
        },
    );
    let pixels = CpuRenderer::new()
        .render([SIDE, SIDE], 1.0, context.scene(), Color::WHITE)
        .to_vec();
    let middle = (0..SIDE).map(|y| pixels[((y * SIDE + SIDE / 2) * 4) as usize]);
    middle.collect()
}

#[test]
fn the_content_goes_over_into_the_colour_without_a_step() {
    let plain = reds(Style::default());
    assert!(plain.iter().all(|&red| red == 255), "{plain:?}");
    let faded = reds(Style::default().scroll_fade(ScrollFade::new(PAPER, 40.0)));
    // All there up to where the fade starts, and gone at the edge: the middle of
    // the last pixel is one level of alpha short of it, which is 7 of red this
    // dark, as colours are mixed in linear light.
    assert!(faded[..59].iter().all(|&red| red == 255), "{faded:?}");
    assert!(faded[99].abs_diff(PAPER.0) <= 7, "{faded:?}");
    let steps = faded.windows(2).map(|two| two[0].abs_diff(two[1]));
    assert!(steps.max().unwrap() <= 16, "{faded:?}");
    assert!(
        faded.is_sorted_by(|above, below| above >= below),
        "{faded:?}"
    );
}
