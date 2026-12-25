//! Unit tests for the parent module, kept in their own file so the module itself stays short.

use super::*;
use glassmere_scene::{
    Color, Image, Path, Point, Primitive, Rect, Scene, Size, Stroke, VectorImage,
};

fn renderer() -> CpuRenderer {
    CpuRenderer::with_text_system(TextSystem::with_fonts([include_bytes!(
        "../fonts/FiraMono-Regular.ttf"
    )
    .to_vec()]))
}

/// White where `x + y` is even, black elsewhere.
fn checker(side: u32) -> Image {
    let mut rgba = Vec::new();
    for y in 0..side {
        for x in 0..side {
            let shade = if (x + y) % 2 == 0 { 255 } else { 0 };
            rgba.extend([shade, shade, shade, 255]);
        }
    }
    Image::from_rgba8(side, side, rgba).unwrap()
}

/// Opaque white at whatever size it is asked for.
struct Flat;

impl VectorImage for Flat {
    fn size(&self) -> Size {
        Size::new(8.0, 8.0)
    }
    fn rasterize(&self, width: u32, height: u32) -> Vec<u8> {
        [255; 4].repeat((width * height) as usize)
    }
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn draw(image: &Image, rect: Rect) -> Primitive {
    let size = image.size();
    Primitive::Image {
        rect,
        image: image.clone(),
        source: Rect {
            x: 0.0,
            y: 0.0,
            width: size.width,
            height: size.height,
        },
        tint: None,
        radius: 0.0,
    }
}

fn scene(primitives: Vec<Primitive>) -> Scene {
    Scene {
        size: Size::new(64.0, 64.0),
        primitives,
    }
}

const SQUARE: Rect = Rect {
    x: 40.0,
    y: 40.0,
    width: 16.0,
    height: 16.0,
};

fn quad() -> Primitive {
    Primitive::Quad {
        rect: SQUARE,
        color: Color(200, 0, 0, 255),
        radius: 0.0,
    }
}

#[test]
fn a_filtered_photo_survives_frames_that_do_not_draw_it() {
    let photo = checker(256);
    let thumbnail = rect(0.0, 0.0, 32.0, 32.0);
    let key = (photo.id(), [32, 32]);
    let page = scene(vec![draw(&photo, thumbnail), quad()]);
    let elsewhere = scene(vec![quad()]);

    let mut renderer = renderer();
    let first = renderer.render([64, 64], 1.0, &page, Color::WHITE).to_vec();
    assert!(renderer.rasters.contains_key(&key));
    for _ in 0..10 {
        renderer.render([64, 64], 1.0, &elsewhere, Color::WHITE);
    }
    assert!(renderer.rasters.contains_key(&key));
    let again = renderer.render([64, 64], 1.0, &page, Color::WHITE).to_vec();
    assert_eq!(again, first);
    assert_eq!(renderer.rasters.len(), 1);

    // What an application does: whole frame, then frames of damage on
    // something else, then damage over the photo.
    let mut renderer = self::renderer();
    renderer.render([64, 64], 1.0, &page, Color::WHITE);
    for _ in 0..5 {
        renderer.render_damaged([64, 64], 1.0, &page, Color::WHITE, &[SQUARE]);
    }
    assert!(renderer.rasters.contains_key(&key));
    let hovered = renderer
        .render_damaged([64, 64], 1.0, &page, Color::WHITE, &[thumbnail])
        .to_vec();
    assert_eq!(hovered, first);
    assert_eq!(renderer.rasters.len(), 1);

    // A vector image is rasterized again after two frames without it.
    let flat = Image::from_vector(Flat);
    let flat_key = (flat.id(), [8, 8]);
    let mut renderer = self::renderer();
    renderer.render(
        [64, 64],
        1.0,
        &scene(vec![draw(&flat, rect(0.0, 0.0, 8.0, 8.0))]),
        Color::WHITE,
    );
    assert!(renderer.rasters.contains_key(&flat_key));
    renderer.render([64, 64], 1.0, &elsewhere, Color::WHITE);
    assert!(renderer.rasters.contains_key(&flat_key));
    renderer.render([64, 64], 1.0, &elsewhere, Color::WHITE);
    assert!(!renderer.rasters.contains_key(&flat_key));
}

#[test]
fn idle_limit_and_budget_drop_the_least_recently_drawn_photos() {
    assert_eq!(renderer().photo_budget, 64 << 20);
    let nothing = scene(Vec::new());
    // 64 texels in 16 pixels: 16 by 16 texels of four bytes, 1,024 bytes.
    let thumbnail = rect(0.0, 0.0, 16.0, 16.0);
    let photo = checker(64);
    let flat = Image::from_vector(Flat);
    let photo_key = (photo.id(), [16, 16]);
    let flat_key = (flat.id(), [8, 8]);

    // Whole frames, and frames painted over the last one in the damage
    // alone, which is what an application mostly renders.
    for partial in [false, true] {
        let render = |renderer: &mut CpuRenderer, page: &Scene, damage: Rect| {
            let damage = if partial { vec![damage] } else { Vec::new() };
            renderer.render_damaged([64, 64], 1.0, page, Color::WHITE, &damage);
        };

        // A photo goes on the 120th frame without it, a vector image on
        // the second.
        let mut renderer = renderer();
        let both = scene(vec![
            draw(&photo, thumbnail),
            draw(&flat, rect(32.0, 0.0, 8.0, 8.0)),
        ]);
        render(&mut renderer, &both, thumbnail);
        for idle in 1..=119 {
            render(&mut renderer, &nothing, SQUARE);
            let flat_kept = renderer.rasters.contains_key(&flat_key);
            assert_eq!(flat_kept, idle < 2, "{partial} {idle}");
            let photo_kept = renderer.rasters.contains_key(&photo_key);
            assert!(photo_kept, "{partial} {idle}");
        }
        render(&mut renderer, &nothing, SQUARE);
        assert!(!renderer.rasters.contains_key(&photo_key), "{partial}");

        // Four photos drawn in turn do not fit three entries: the first
        // goes.
        let photos: Vec<Image> = (0..4).map(|_| checker(64)).collect();
        let mut renderer = self::renderer();
        renderer.photo_budget = 3 * 1024;
        for photo in &photos {
            let page = scene(vec![draw(photo, thumbnail)]);
            render(&mut renderer, &page, thumbnail);
        }
        let alive: Vec<bool> = photos
            .iter()
            .map(|photo| renderer.rasters.contains_key(&(photo.id(), [16, 16])))
            .collect();
        assert_eq!(alive, [false, true, true, true], "{partial}");

        // What a frame drew is kept whatever the budget, whether it
        // filtered the photo or found it, and goes after.
        let mut renderer = self::renderer();
        renderer.photo_budget = 1;
        let page = scene(vec![draw(&photo, thumbnail)]);
        for _ in 0..2 {
            render(&mut renderer, &page, thumbnail);
            assert!(renderer.rasters.contains_key(&photo_key), "{partial}");
        }
        render(&mut renderer, &nothing, SQUARE);
        assert!(!renderer.rasters.contains_key(&photo_key), "{partial}");
    }
}

/// A vector image that panics when it is rasterized, which happens while a
/// frame is being painted.
struct Panics;

impl VectorImage for Panics {
    fn size(&self) -> Size {
        Size::new(8.0, 8.0)
    }
    fn rasterize(&self, _: u32, _: u32) -> Vec<u8> {
        panic!("a vector image that cannot be drawn");
    }
}

#[test]
fn a_frame_that_panics_leaves_the_next_damaged_frame_to_paint_whole() {
    let page = scene(vec![quad()]);
    let breaks = scene(vec![
        quad(),
        draw(&Image::from_vector(Panics), rect(0.0, 0.0, 8.0, 8.0)),
    ]);
    let whole = renderer()
        .render([64, 64], 1.0, &page, Color::WHITE)
        .to_vec();

    let mut renderer = renderer();
    renderer.render([64, 64], 1.0, &page, Color::WHITE);
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        renderer.render_damaged(
            [64, 64],
            1.0,
            &breaks,
            Color::WHITE,
            &[rect(0.0, 0.0, 8.0, 8.0)],
        );
    }));
    assert!(caught.is_err());

    // The target went with the frame that panicked: a frame of damage alone
    // would paint a corner of a blank one.
    let after = renderer
        .render_damaged(
            [64, 64],
            1.0,
            &page,
            Color::WHITE,
            &[rect(0.0, 0.0, 8.0, 8.0)],
        )
        .to_vec();
    assert_eq!(after, whole);
    assert_eq!(renderer.stats().redrawn, 64 * 64);
}

#[test]
fn a_mitre_reaching_into_the_frame_from_outside_is_drawn_with_a_large_limit() {
    // A sharp corner left of the frame with its legs going further left, so
    // that its mitre points into the frame. The legs are 6 to 1 apart, so the
    // mitre is 6.1 widths long: its tip is 30 from the vertex at x = -25, 5
    // pixels in.
    let mut path = Path::new();
    path.move_to(Point { x: -85.0, y: 22.0 })
        .line_to(Point { x: -25.0, y: 32.0 })
        .line_to(Point { x: -85.0, y: 42.0 });
    let drawn = |miter_limit| {
        let stroke = Stroke {
            width: 10.0,
            miter_limit,
            ..Stroke::default()
        };
        let page = scene(vec![Primitive::Path {
            path: path.clone(),
            fill: None,
            stroke: Some(stroke),
        }]);
        let mut renderer = renderer();
        let pixels = renderer.render([64, 64], 1.0, &page, Color::WHITE);
        // The two pixels either side of the tip's axis, inside the frame.
        [31, 32].map(|row| pixels[(row * 64 + 1) * 4])
    };
    // A limit under 6.1 bevels the corner, and nothing of it is in the frame.
    assert!(
        drawn(10.0).iter().all(|red| *red < 200),
        "{:?}",
        drawn(10.0)
    );
    assert_eq!(drawn(4.0), [255, 255]);
}

#[test]
fn an_image_found_to_be_opaque_is_not_read_through_again() {
    let opaque = checker(8);
    let clear_and_opaque = Image::from_rgba8(2, 1, vec![9, 9, 9, 0, 1, 2, 3, 255]).unwrap();
    let translucent = Image::from_rgba8(1, 1, vec![200, 100, 50, 128]).unwrap();
    let page = |image: &Image| scene(vec![draw(image, rect(0.0, 0.0, 8.0, 8.0))]);

    let mut renderer = renderer();
    renderer.render([64, 64], 1.0, &page(&opaque), Color::WHITE);
    renderer.render([64, 64], 1.0, &page(&clear_and_opaque), Color::WHITE);
    renderer.render([64, 64], 1.0, &page(&translucent), Color::WHITE);
    assert!(renderer.settled.contains_key(&opaque.id()));
    assert!(renderer.settled.contains_key(&clear_and_opaque.id()));
    // A translucent image is converted, and its texels are kept instead.
    assert!(!renderer.settled.contains_key(&translucent.id()));
    assert!(renderer.rasters.contains_key(&(translucent.id(), [1, 1])));

    // What is known of an image is taken as it is, without a look at its
    // texels: told that a translucent one is settled, a frame leaves it be.
    let mut renderer = self::renderer();
    renderer.settled.insert(translucent.id(), 0);
    renderer.render([64, 64], 1.0, &page(&translucent), Color::WHITE);
    assert!(renderer.rasters.is_empty());

    // And forgotten once it has gone unused for as long as a photo is kept.
    let mut renderer = self::renderer();
    renderer.render([64, 64], 1.0, &page(&opaque), Color::WHITE);
    for _ in 0..photo::PHOTO_IDLE_FRAMES {
        assert!(renderer.settled.contains_key(&opaque.id()));
        renderer.render([64, 64], 1.0, &scene(Vec::new()), Color::WHITE);
    }
    assert!(renderer.settled.is_empty());
}

#[test]
fn glyph_images_do_not_pile_up_without_bound() {
    let mut renderer = renderer();
    // A size that animates: every frame needs glyph images of its own.
    for frame in 0..1200 {
        let page = scene(vec![Primitive::Text {
            rect: rect(0.0, 0.0, 64.0, 64.0),
            text: "abcdefghijklmnopqrst".into(),
            font_size: 8.0 + frame as f32 / 100.0,
            color: Color(0, 0, 0, 255),
        }]);
        renderer.render([64, 64], 1.0, &page, Color::WHITE);
    }
    let held = renderer.swash.image_cache.len();
    assert!(held <= GLYPH_IMAGES + 64, "{held} glyph images held");
}
