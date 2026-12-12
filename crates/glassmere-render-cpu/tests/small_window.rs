//! Pixel snapshots of a window of 320 by 240 and of 400 by 300 with a split
//! whose minimums are wider than the window, a button and labels too long for
//! their panes, and a confirm dialog over them: everything stays inside the
//! window, and what does not fit ends with `…`. The pixels are compared as in
//! `visual_gallery.rs`; `UPDATE_SNAPSHOTS=1` writes them afresh.
use glassmere_core::{Axis, Context, DialogOptions, Length, SplitOptions, Style, Ui};
use glassmere_render_cpu::CpuRenderer;
use glassmere_scene::Size;
use glassmere_text::TextSystem;
use std::path::PathBuf;

/// A pixel counts as different when a channel is more than this many levels
/// off. The rasterizer gives the same bytes on Windows and on Linux, so this
/// is only room for rounding on another CPU.
const LEVELS: u8 = 8;
/// A snapshot matches when no more pixels than this differ: fewer than a
/// text caret, a check mark or a three-dot ellipsis, which are all that
/// changes when one of them is lost.
const ALLOWED: usize = 8;

fn fonts() -> TextSystem {
    TextSystem::with_fonts([include_bytes!("../fonts/FiraMono-Regular.ttf").to_vec()])
}

fn view(ui: &mut Ui<'_>, dialog: bool) {
    let theme = ui.theme().clone();
    let area = Style::default()
        .width(Length::Percent(1.0))
        .height(Length::Percent(1.0))
        .padding(12.0)
        .background(theme.surface);
    ui.split(
        0.5,
        Axis::Horizontal,
        SplitOptions {
            min_first: 320.0,
            min_second: 240.0,
            ..SplitOptions::default()
        },
        |_| (),
        |ui| {
            ui.container(area.clone(), |ui| {
                ui.label("Editor for tab 1: right-click anywhere in this area.");
                ui.button("A focusable control inside the area");
            });
        },
        |ui| {
            ui.container(area.clone(), |ui| {
                ui.label("Output panel, drag the divider to the left");
                ui.button("Clear");
            });
        },
    );
    ui.dialog(
        "confirm",
        dialog,
        DialogOptions::new("Delete the file report-final.pdf?"),
        |_| (),
        |ui| {
            ui.label("The file will be removed permanently.");
            ui.button("Delete");
        },
    );
}

fn render(size: Size, dialog: bool) -> Vec<u8> {
    let mut text = fonts();
    let mut context = Context::new();
    // A split takes its size from the declaration before.
    for _ in 0..2 {
        context.run(size, &mut text, |ui| view(ui, dialog));
    }
    CpuRenderer::with_text_system(fonts())
        .render(
            [size.width as u32, size.height as u32],
            1.0,
            context.scene(),
            context.theme().window,
        )
        .to_vec()
}

fn snapshot(name: &str, size: Size, pixels: &[u8]) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    let path = dir.join(format!("{name}.png"));
    let (width, height) = (size.width as u32, size.height as u32);
    let write = |path: &PathBuf| {
        let file = std::fs::File::create(path).unwrap();
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(pixels)
            .unwrap();
    };
    let updating = std::env::var_os("UPDATE_SNAPSHOTS").is_some_and(|value| {
        !(value.is_empty() || value == "0" || value.eq_ignore_ascii_case("false"))
    });
    if updating || !path.exists() {
        let missing = !path.exists();
        write(&path);
        assert!(
            !missing,
            "{name}: wrote a new snapshot, review it and run again"
        );
        return;
    }
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut expected = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut expected).unwrap();
    expected.truncate(info.buffer_size());
    assert_eq!((info.width, info.height), (width, height), "{name}: size");
    let off = expected
        .as_chunks::<4>()
        .0
        .iter()
        .zip(pixels.as_chunks::<4>().0)
        .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > LEVELS))
        .count();
    if off > ALLOWED {
        write(&dir.join(format!("{name}.actual.png")));
        panic!("{name}: {off} pixels differ (at most {ALLOWED}); see {name}.actual.png");
    }
}

#[test]
fn a_small_window_keeps_panes_buttons_and_a_dialog_inside_it() {
    for size in [Size::new(320.0, 240.0), Size::new(400.0, 300.0)] {
        let name = format!("small-window-{}x{}", size.width, size.height);
        snapshot(&name, size, &render(size, false));
        snapshot(&format!("{name}-dialog"), size, &render(size, true));
    }
}
