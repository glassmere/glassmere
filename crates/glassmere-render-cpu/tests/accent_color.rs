//! `Style::accent_color` as pixels, drawn by the real CPU renderer: a box, a
//! track and a bar are filled in the colour, and what is drawn on it is seen
//! on it, on the dark and the light theme.
use glassmere_core::{
    Context, ItemId, Length, ListState, Style, Theme, TreeItem, TreeModel, Ui, VirtualListOptions,
};
use glassmere_render_cpu::CpuRenderer;
use glassmere_scene::{Color, Primitive, Rect, Size};
use glassmere_text::TextSystem;
use glassmere_widgets::{Checkbox, Switch, UiWidgets};

const SIZE: Size = Size::new(300.0, 120.0);
/// An accent the dark theme's window is lost on.
const DARK: Color = Color(20, 60, 50, 255);
/// An accent the light theme's window is lost on.
const LIGHT: Color = Color(250, 235, 160, 255);

fn fira() -> TextSystem {
    TextSystem::with_fonts([include_bytes!("../fonts/FiraMono-Regular.ttf").to_vec()])
}

fn drawn(theme: Theme, view: impl FnOnce(&mut Ui<'_>)) -> (Context, Vec<u8>) {
    let mut context = Context::new();
    context.set_theme(theme);
    context.run(SIZE, &mut fira(), view);
    let pixels = CpuRenderer::with_text_system(fira())
        .render(
            [SIZE.width as u32, SIZE.height as u32],
            1.0,
            context.scene(),
            context.theme().window,
        )
        .to_vec();
    (context, pixels)
}

fn pixel(pixels: &[u8], x: f32, y: f32) -> Color {
    let at = (y as usize * SIZE.width as usize + x as usize) * 4;
    Color(pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3])
}

/// The first quad drawn in `color`.
fn quad(context: &Context, color: Color) -> Rect {
    context
        .scene()
        .primitives
        .iter()
        .find_map(|primitive| match primitive {
            Primitive::Quad { rect, color: c, .. } if *c == color => Some(*rect),
            _ => None,
        })
        .unwrap_or_else(|| panic!("nothing drawn in {color:?}"))
}

/// How many pixels inside `rect` can be told from `fill` at 3:1 or more.
fn marks(pixels: &[u8], rect: Rect, fill: Color) -> usize {
    let mut count = 0;
    for y in rect.y as u32..(rect.y + rect.height) as u32 {
        for x in rect.x as u32..(rect.x + rect.width) as u32 {
            if pixel(pixels, x as f32, y as f32).contrast_ratio(fill) >= 3.0 {
                count += 1;
            }
        }
    }
    count
}

fn toggle(accent: Option<Color>) -> Style {
    Style {
        accent_color: accent,
        ..Style::toggle()
    }
}

/// Each theme with an accent it can be told apart from, and one it cannot.
fn cases() -> [(Theme, Option<Color>, Color); 4] {
    let (dark, light) = (Theme::dark(), Theme::light());
    let (dark_accent, light_accent) = (dark.accent, light.accent);
    [
        (dark, None, dark_accent),
        (light, None, light_accent),
        (Theme::dark(), Some(DARK), DARK),
        (Theme::light(), Some(LIGHT), LIGHT),
    ]
}

#[test]
fn a_check_box_is_filled_in_its_accent_and_its_tick_is_seen_on_it() {
    for (theme, accent, fill) in cases() {
        let (context, pixels) = drawn(theme, |ui| {
            ui.checkbox_with(Checkbox::new("Notify").style(toggle(accent)), true, |_| ());
        });
        let rect = quad(&context, fill);
        assert_eq!(pixel(&pixels, rect.x + 2.0, rect.y + 2.0), fill);
        assert!(
            marks(&pixels, rect, fill) >= 8,
            "no tick on {fill:?}: {rect:?}"
        );
    }
}

#[test]
fn a_switch_that_is_on_is_filled_in_its_accent_and_its_knob_is_seen_on_it() {
    for (theme, accent, fill) in cases() {
        let (context, pixels) = drawn(theme, |ui| {
            ui.switch(Switch::new("Wi-Fi").style(toggle(accent)), true, |_| ());
        });
        let rect = quad(&context, fill);
        assert_eq!(
            pixel(&pixels, rect.x + 3.0, rect.y + rect.height / 2.0),
            fill
        );
        assert!(
            marks(&pixels, rect, fill) >= 40,
            "no knob on {fill:?}: {rect:?}"
        );
    }
}

#[test]
fn the_bar_of_a_selected_row_is_in_the_accent_of_the_list_or_not_there() {
    let model = TreeModel::new(
        (0..3)
            .map(|id| TreeItem::new(ItemId(id), format!("Row {id}")))
            .collect(),
    )
    .unwrap();
    let mut state = ListState::default();
    state.select(Some(ItemId(1)));
    for (accent, bar) in [
        (None, Some(Theme::dark().accent)),
        (Some(DARK), Some(DARK)),
        (Some(Color::TRANSPARENT), None),
    ] {
        let theme = Theme::dark();
        let (context, pixels) = drawn(theme.clone(), |ui| {
            ui.virtual_list(
                &model,
                &state,
                VirtualListOptions {
                    style: Style {
                        accent_color: accent,
                        width: Length::Px(200.0),
                        ..Style::default()
                    },
                    ..VirtualListOptions::default()
                },
                |_| (),
            );
        });
        // The bar is 2 px wide and 1 px round, the only quad of that shape.
        let strip = context
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::Quad { rect, radius, .. } if rect.width == 2.0 && *radius == 1.0 => {
                    Some(*rect)
                }
                _ => None,
            });
        match (bar, strip) {
            (Some(color), Some(rect)) => {
                let middle = pixel(&pixels, rect.x + 1.0, rect.y + rect.height / 2.0);
                assert_eq!(middle, color);
            }
            (None, None) => {
                // What is under where the bar would be is the selection's fill.
                let row = quad(&context, theme.selection);
                let middle = pixel(&pixels, row.x + 4.0, row.y + row.height / 2.0);
                assert_eq!(middle, theme.selection);
            }
            (bar, strip) => panic!("wanted {bar:?}, drew {strip:?}"),
        }
    }
}
