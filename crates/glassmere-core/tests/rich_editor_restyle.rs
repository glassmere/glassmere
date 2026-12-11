//! A rich editor whose inherited text style changes between two frames looks like one that was
//! declared with the new style from the start: blocks, caret and hit testing follow the glyphs.

use glassmere_core::{
    App, AppDriver, Block, BlockKind, Context, Effects, Event, FontFamily, Length,
    MonospaceMeasurer, RichDocument, RichEditorOptions, RichOp, RichPosition, Style, TextAlign,
    Theme, Ui,
};
use glassmere_scene::{
    Point, Primitive, Rect, Size, TextGeometry, TextMeasurer, TextSpan, TextStyle,
};

const ROOT: Size = Size::new(640.0, 480.0);

/// The text properties an editor inherits.
#[derive(Clone, Default)]
struct Text {
    line_height: Option<f32>,
    letter_spacing: Option<f32>,
    family: Option<FontFamily>,
    align: Option<TextAlign>,
}

struct Notes {
    document: RichDocument,
    text: Text,
}

impl App for Notes {
    type Message = RichOp;

    fn update(&mut self, op: RichOp, _: &mut Effects<'_, RichOp>) {
        self.document.apply(op);
    }

    fn view(&self, ui: &mut Ui<'_, RichOp>) {
        ui.keyed("editor", |ui| {
            let mut style = Style::default()
                .width(Length::Px(400.0))
                .height(Length::Px(300.0))
                .padding(12.0);
            style.line_height = self.text.line_height;
            style.letter_spacing = self.text.letter_spacing;
            style.font_family.clone_from(&self.text.family);
            style.text_align = self.text.align;
            ui.rich_editor(
                &self.document,
                RichEditorOptions {
                    label: "Notes".into(),
                    style,
                    toolbar: false,
                    ..RichEditorOptions::default()
                },
                |op| op,
            );
        });
    }
}

/// The monospace measurer, made to react to the two properties it ignores, as a real shaper
/// does: a family other than sans-serif has wider glyphs, and a line that is not aligned to the
/// start sits 40 px further right.
struct Shaper;

impl Shaper {
    fn widened(style: &TextStyle) -> TextStyle {
        let mut style = style.clone();
        if style.family != FontFamily::SansSerif {
            style.letter_spacing += 6.0;
        }
        style
    }
}

impl TextMeasurer for Shaper {
    fn measure_styled(&mut self, text: &str, style: &TextStyle, width: Option<f32>) -> Size {
        MonospaceMeasurer.measure_styled(text, &Self::widened(style), width)
    }

    fn geometry(&mut self, text: &str, style: &TextStyle, width: Option<f32>) -> TextGeometry {
        let mut geometry = MonospaceMeasurer.geometry(text, &Self::widened(style), width);
        if style.align != TextAlign::Start {
            for stop in &mut geometry.carets {
                stop.rect.x += 40.0;
            }
            for cluster in &mut geometry.clusters {
                cluster.rect.x += 40.0;
            }
        }
        geometry
    }

    fn geometry_rich(
        &mut self,
        spans: &[TextSpan],
        style: &TextStyle,
        width: Option<f32>,
    ) -> TextGeometry {
        let text: String = spans.iter().map(|span| span.text.as_str()).collect();
        self.geometry(&text, style, width)
    }
}

/// An editor in a window, driven the way a host drives it.
struct Window {
    notes: Notes,
    driver: AppDriver<RichOp>,
    context: Context,
}

/// What the editor shows: the rectangle and line height of every drawn block, and the caret.
#[derive(Debug, PartialEq)]
struct Shape {
    blocks: Vec<(Rect, f32)>,
    caret: Option<Rect>,
}

fn at(block: usize, offset: usize) -> RichPosition {
    RichPosition { block, offset }
}

impl Window {
    /// The editor declared with `text`, focused, with the caret at `cursor`.
    fn new(blocks: &[&str], text: Text, cursor: RichPosition, theme: Option<Theme>) -> Self {
        let blocks = blocks
            .iter()
            .map(|text| Block::new(BlockKind::Paragraph, text))
            .collect();
        let mut window = Window {
            notes: Notes {
                document: RichDocument::from_blocks(blocks),
                text,
            },
            driver: AppDriver::new(|| true),
            context: Context::new(),
        };
        if let Some(theme) = theme {
            window.context.set_theme(theme);
        }
        window.frame();
        window.click(Point { x: 14.0, y: 16.0 });
        window.notes.document.set_cursor(cursor, false);
        window.frame();
        window.frame();
        window
    }

    fn frame(&mut self) {
        self.driver.invalidate();
        self.driver
            .frame(&mut self.notes, &mut self.context, ROOT, &mut Shaper);
    }

    fn click(&mut self, point: Point) {
        self.context.event(Event::pointer_moved(point));
        self.context.event(Event::pointer_down());
        self.context.event(Event::pointer_up());
        self.frame();
        self.frame();
    }

    fn shape(&self) -> Shape {
        let blocks = self
            .context
            .scene()
            .primitives
            .iter()
            .filter_map(|primitive| match primitive {
                Primitive::RichText { rect, style, .. } => Some((*rect, style.line_height)),
                _ => None,
            })
            .collect();
        Shape {
            blocks,
            caret: self.context.ime_cursor_rect(),
        }
    }
}

/// A live editor restyled from the default to `after` must look like one declared with `after`.
fn assert_restyle_matches_fresh(blocks: &[&str], cursor: RichPosition, after: Text) {
    let mut live = Window::new(blocks, Text::default(), cursor, None);
    live.notes.text = after.clone();
    live.frame();
    live.frame();
    let fresh = Window::new(blocks, after, cursor, None);
    assert_eq!(live.shape(), fresh.shape());
}

const SHORT: [&str; 3] = ["alpha", "beta", "gamma"];
const LONG: [&str; 2] = [
    "The quick brown fox jumps over the lazy dog and keeps running across the field until night.",
    "second",
];

#[test]
fn a_new_line_height_restacks_the_blocks_and_moves_the_caret() {
    let text = Text {
        line_height: Some(2.5),
        ..Text::default()
    };
    assert_restyle_matches_fresh(&SHORT, at(2, 3), text);
}

#[test]
fn a_new_letter_spacing_rewraps_the_blocks_and_moves_the_caret() {
    let text = Text {
        letter_spacing: Some(4.0),
        ..Text::default()
    };
    assert_restyle_matches_fresh(&LONG, at(0, 50), text);
}

#[test]
fn a_new_font_family_reshapes_the_blocks_and_moves_the_caret() {
    let text = Text {
        family: Some(FontFamily::Serif),
        ..Text::default()
    };
    assert_restyle_matches_fresh(&LONG, at(0, 50), text);
}

#[test]
fn a_new_text_alignment_reshapes_the_blocks_and_moves_the_caret() {
    let text = Text {
        align: Some(TextAlign::End),
        ..Text::default()
    };
    assert_restyle_matches_fresh(&SHORT, at(1, 2), text);
}

#[test]
fn a_theme_with_another_font_reshapes_the_blocks_and_moves_the_caret() {
    let mut theme = Context::new().theme().clone();
    theme.font_family = FontFamily::Serif;
    let mut live = Window::new(&LONG, Text::default(), at(0, 50), None);
    live.context.set_theme(theme.clone());
    live.frame();
    live.frame();
    let fresh = Window::new(&LONG, Text::default(), at(0, 50), Some(theme));
    assert_eq!(live.shape(), fresh.shape());
}

#[test]
fn a_click_after_a_line_height_change_hits_the_block_that_is_drawn() {
    // At line height 2.5 block 0 is drawn 0..40 px into the content, so a click 35 px down lands
    // in it; stacked as before, block 1 would be there.
    let text = Text {
        line_height: Some(2.5),
        ..Text::default()
    };
    let click = Point {
        x: 30.0,
        y: 12.0 + 35.0,
    };
    let mut live = Window::new(&SHORT, Text::default(), at(2, 0), None);
    live.notes.text = text.clone();
    live.frame();
    live.frame();
    live.click(click);
    let mut fresh = Window::new(&SHORT, text, at(2, 0), None);
    fresh.click(click);
    assert_eq!(live.notes.document.cursor(), fresh.notes.document.cursor());
}
