#[cfg(not(feature = "std"))]
use crate::float::FloatExt as _;
use crate::{Point, Rect, Size};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// A font family to shape text with. The generic families are resolved by
/// the renderer's font system, so the face they give depends on the platform.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FontFamily {
    /// The system's default sans-serif face.
    #[default]
    SansSerif,
    /// The system's default serif face.
    Serif,
    /// The system's default monospace face.
    Monospace,
    /// A family looked up by name. What is drawn when no such font is installed is
    /// up to the shaper.
    Named(String),
}

/// Whether a block of text is broken into lines to fit a width.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TextWrap {
    /// Lines break only at line breaks in the text; the block is as wide as its
    /// longest line.
    #[default]
    None,
    /// Lines also break to fit the width given to the shaper, which for painted
    /// text is the width of the rectangle.
    Word,
}

/// Where the lines of a wrapped block sit between its edges. It needs a width
/// to align within, so a block that is not wrapped is not affected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextAlign {
    /// The edge the text starts at: left for left-to-right text, right for
    /// right-to-left. What a block is without an opinion.
    #[default]
    Start,
    /// The middle of the block.
    Center,
    /// The edge the text ends at.
    End,
    /// Both edges, by stretching the spaces of every line but the last.
    Justify,
}

/// How a block of text looks and is laid out. The `Default` is 16 pixel
/// sans-serif at weight 400, upright, not wrapped, with a line height of 1.4.
#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    /// Font size in logical pixels.
    pub font_size: f32,
    /// The font family.
    pub family: FontFamily,
    /// Weight on the usual 100 to 900 scale, where 400 is regular and 700 bold.
    /// The shaper clamps it to that range.
    pub weight: u16,
    /// Whether to use an italic face.
    pub italic: bool,
    /// Whether and how lines break to fit a width.
    pub wrap: TextWrap,
    /// The block belongs to right-to-left UI: wrapped lines align to the right
    /// edge whatever their content. Left-to-right UI keeps each line on the
    /// side its own content asks for.
    pub rtl: bool,
    /// The direction the paragraph starts in, whatever its first strong
    /// character is: `Some(true)` for right to left, `Some(false)` for left to
    /// right, `None` to let the text decide. Every line of the text takes it;
    /// the geometry still indexes the text as it was given.
    pub base: Option<bool>,
    /// Where wrapped lines sit between the edges of the block.
    pub align: TextAlign,
    /// The height of a line as a multiple of the font size; `1.4` is what the
    /// shaper has always used. Values that are not finite and positive fall
    /// back to it.
    pub line_height: f32,
    /// Extra advance after every character, in pixels; negative values
    /// tighten the text.
    pub letter_spacing: f32,
}

impl TextStyle {
    /// The advance of a glyph and the height of a line of the fixed-size
    /// font that `MonospaceMeasurer` and the embedded renderer lay out.
    fn monospace_cell(&self) -> (f32, f32) {
        let size = self.font_size.max(1.0);
        let spacing = if self.letter_spacing.is_finite() {
            self.letter_spacing
        } else {
            0.0
        };
        let height = if self.line_height.is_finite() && self.line_height > 0.0 {
            self.line_height
        } else {
            1.4
        };
        ((size * 0.6 + spacing).max(0.1), size * height)
    }
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            font_size: 16.0,
            family: FontFamily::SansSerif,
            weight: 400,
            italic: false,
            wrap: TextWrap::None,
            rtl: false,
            base: None,
            align: TextAlign::Start,
            line_height: 1.4,
            letter_spacing: 0.0,
        }
    }
}

/// A grapheme boundary in UTF-8 bytes and its shaped logical caret geometry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaretStop {
    /// Offset in bytes into the text, always on a grapheme boundary.
    pub byte: usize,
    /// The caret's box in logical pixels, relative to the top left corner of the
    /// text block. It is as tall as the line and about a pixel wide.
    pub rect: Rect,
}

/// One shaped grapheme and the box it takes up.
#[derive(Clone, Debug, PartialEq)]
pub struct TextCluster {
    /// The bytes of the text that the grapheme covers.
    pub bytes: Range<usize>,
    /// The box the grapheme occupies, in logical pixels, relative to the top left
    /// corner of the text block.
    pub rect: Rect,
    /// Whether the grapheme is laid out right to left.
    pub rtl: bool,
}

/// One visual line: its box, base direction and the bytes it shows, without
/// a trailing line break. A wrapped line ends where the next one starts.
#[derive(Clone, Debug, PartialEq)]
pub struct TextLine {
    /// Top of the line in logical pixels, relative to the top of the text block.
    pub y: f32,
    /// Height of the line in logical pixels.
    pub height: f32,
    /// Whether the line's base direction is right to left.
    pub rtl: bool,
    /// The bytes of the text on this line, not including a line break.
    pub bytes: Range<usize>,
}

/// Which neighbour a caret belongs to where one byte offset has two places on
/// screen: at direction boundaries and between wrapped lines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Affinity {
    /// With the character after the offset: its leading edge.
    #[default]
    Downstream,
    /// With the character before the offset: its trailing edge.
    Upstream,
}

/// The shaped layout of a block of text: its size and where its characters are.
/// Positions are in logical pixels relative to the block's top left corner, and
/// offsets are UTF-8 byte offsets into the text. A measurer's `geometry` makes
/// one, and the methods answer the questions a text field asks of it: where the
/// caret goes, what a click hit, which way an arrow key moves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextGeometry {
    /// The extent of the block in logical pixels.
    pub size: Size,
    /// The places a caret can be, one for each grapheme boundary, sorted by byte
    /// offset.
    pub carets: Vec<CaretStop>,
    /// Every grapheme with its box, sorted by where it starts in the text.
    pub clusters: Vec<TextCluster>,
    /// The visual lines, from top to bottom.
    pub lines: Vec<TextLine>,
}

impl TextGeometry {
    /// The caret rectangle at a byte offset. An offset that is not a caret stop
    /// gives the last stop, and a block without any gives an empty rectangle.
    pub fn caret(&self, byte: usize) -> Rect {
        self.carets
            .iter()
            .find(|stop| stop.byte == byte)
            .or(self.carets.last())
            .map_or(Rect::default(), |stop| stop.rect)
    }

    /// The byte offset of the caret stop nearest to `point`, which is relative to
    /// the block's top left corner. The line is chosen first, then the position
    /// within it; a point past the end of a line is placed at its end.
    pub fn hit(&self, point: Point) -> usize {
        if let Some(cluster) = self.clusters.iter().min_by(|a, b| {
            let distance = |cluster: &TextCluster| {
                let rect = cluster.rect;
                let dy = (rect.y - point.y).max(0.0) + (point.y - rect.y - rect.height).max(0.0);
                let dx = (rect.x - point.x).max(0.0) + (point.x - rect.x - rect.width).max(0.0);
                dy * 10000.0 + dx
            };
            distance(a).total_cmp(&distance(b))
        }) {
            return if (point.x < cluster.rect.x + cluster.rect.width / 2.0) != cluster.rtl {
                cluster.bytes.start
            } else {
                cluster.bytes.end
            };
        }
        self.carets
            .iter()
            .min_by(|a, b| {
                let distance = |stop: &CaretStop| {
                    let vertical = if point.y < stop.rect.y {
                        stop.rect.y - point.y
                    } else if point.y > stop.rect.y + stop.rect.height {
                        point.y - stop.rect.y - stop.rect.height
                    } else {
                        0.0
                    };
                    vertical * 10000.0 + (point.x - stop.rect.x).abs()
                };
                distance(a).total_cmp(&distance(b))
            })
            .map_or(0, |stop| stop.byte)
    }

    fn edge(cluster: &TextCluster, leading: bool) -> Rect {
        // The leading edge is the left of an LTR cluster and the right of an RTL one.
        let x = if leading != cluster.rtl {
            cluster.rect.x
        } else {
            cluster.rect.x + cluster.rect.width
        };
        Rect {
            x,
            width: 1.0,
            ..cluster.rect
        }
    }

    /// The caret rectangle of an offset with an affinity. Without a neighbour
    /// on the preferred side, the other side is used.
    pub fn caret_at(&self, byte: usize, affinity: Affinity) -> Rect {
        let after = self
            .clusters
            .iter()
            .find(|cluster| cluster.bytes.start == byte)
            .map(|cluster| Self::edge(cluster, true));
        let before = self
            .clusters
            .iter()
            .find(|cluster| cluster.bytes.end == byte)
            .map(|cluster| Self::edge(cluster, false));
        match affinity {
            Affinity::Downstream => after.or(before),
            Affinity::Upstream => before.or(after),
        }
        .unwrap_or_else(|| self.caret(byte))
    }

    /// `hit` plus the side of the character that was hit, so the caret shows
    /// where the pointer went even at a direction boundary or a wrapped end.
    pub fn hit_affinity(&self, point: Point) -> (usize, Affinity) {
        let byte = self.hit(point);
        let cluster = self
            .clusters
            .iter()
            .filter(|cluster| cluster.bytes.start == byte || cluster.bytes.end == byte)
            .min_by(|a, b| {
                let distance = |cluster: &TextCluster| {
                    let rect = cluster.rect;
                    let dy =
                        (rect.y - point.y).max(0.0) + (point.y - rect.y - rect.height).max(0.0);
                    let dx = (rect.x - point.x).max(0.0) + (point.x - rect.x - rect.width).max(0.0);
                    dy * 10000.0 + dx
                };
                distance(a).total_cmp(&distance(b))
            });
        match cluster {
            Some(cluster) if cluster.bytes.end == byte => (byte, Affinity::Upstream),
            _ => (byte, Affinity::Downstream),
        }
    }

    fn clusters_on(&self, y: f32) -> impl Iterator<Item = &TextCluster> {
        self.clusters
            .iter()
            .filter(move |cluster| (cluster.rect.y - y).abs() < 0.5)
    }

    /// One step left or right on screen, across direction boundaries. `None`
    /// at the visual end of the line, where the caller leaves the line.
    pub fn visual_step(
        &self,
        byte: usize,
        affinity: Affinity,
        right: bool,
    ) -> Option<(usize, Affinity)> {
        let caret = self.caret_at(byte, affinity);
        let center = |cluster: &TextCluster| cluster.rect.x + cluster.rect.width / 2.0;
        let line = self.clusters_on(caret.y);
        let next = if right {
            line.filter(|cluster| center(cluster) > caret.x)
                .min_by(|a, b| a.rect.x.total_cmp(&b.rect.x))
        } else {
            line.filter(|cluster| center(cluster) < caret.x)
                .max_by(|a, b| a.rect.x.total_cmp(&b.rect.x))
        }?;
        // Land on the far edge of the cluster that was stepped over.
        Some(if right != next.rtl {
            (next.bytes.end, Affinity::Upstream)
        } else {
            (next.bytes.start, Affinity::Downstream)
        })
    }

    /// The visual line a caret is drawn on.
    pub fn line_at(&self, byte: usize, affinity: Affinity) -> Option<&TextLine> {
        let caret = self.caret_at(byte, affinity);
        self.lines
            .iter()
            .find(|line| (line.y - caret.y).abs() < 0.5)
    }

    /// Logical start or end of the caret's visual line. The end of a wrapped
    /// line keeps an upstream affinity so it is drawn on that line.
    pub fn line_edge(&self, byte: usize, affinity: Affinity, end: bool) -> (usize, Affinity) {
        match self.line_at(byte, affinity) {
            Some(line) if end => (line.bytes.end, Affinity::Upstream),
            Some(line) => (line.bytes.start, Affinity::Downstream),
            None => (byte, affinity),
        }
    }

    /// Direction of the character a caret belongs to, when its line mixes
    /// directions and the caret is therefore worth flagging.
    pub fn mixed_direction(&self, byte: usize, affinity: Affinity) -> Option<bool> {
        let caret = self.caret_at(byte, affinity);
        let mut line = self.clusters_on(caret.y);
        let first = line.next()?.rtl;
        if line.all(|cluster| cluster.rtl == first) {
            return None;
        }
        let own = |cluster: &&TextCluster| match affinity {
            Affinity::Upstream => cluster.bytes.end == byte,
            Affinity::Downstream => cluster.bytes.start == byte,
        };
        self.clusters
            .iter()
            .find(own)
            .or_else(|| {
                self.clusters
                    .iter()
                    .find(|cluster| cluster.bytes.start == byte || cluster.bytes.end == byte)
            })
            .map(|cluster| cluster.rtl)
    }

    /// Selection rectangles for each intersecting shaped grapheme.
    pub fn selection(&self, range: Range<usize>) -> Vec<Rect> {
        self.clusters
            .iter()
            .filter(|cluster| cluster.bytes.start < range.end && cluster.bytes.end > range.start)
            .map(|cluster| cluster.rect)
            .collect()
    }
}

/// One run of a rich text block. Unset properties fall back to the block's
/// `TextStyle` and colour. Font size and wrapping are per block.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextSpan {
    /// The text of the run.
    pub text: String,
    /// The colour of the run, or `None` for the block's colour.
    pub color: Option<crate::Color>,
    /// The weight of the run, or `None` for the block's weight.
    pub weight: Option<u16>,
    /// Whether the run is italic, or `None` for the block's setting.
    pub italic: Option<bool>,
    /// The family of the run, or `None` for the block's family.
    pub family: Option<FontFamily>,
}

impl TextSpan {
    /// A run of `text` that sets nothing else and so takes everything from the
    /// block.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
    /// Sets the colour of the run.
    pub fn color(mut self, color: crate::Color) -> Self {
        self.color = Some(color);
        self
    }
    /// Sets the weight of the run, on the same scale as `TextStyle::weight`.
    pub fn weight(mut self, weight: u16) -> Self {
        self.weight = Some(weight);
        self
    }
    /// Sets whether the run is italic.
    pub fn italic(mut self, italic: bool) -> Self {
        self.italic = Some(italic);
        self
    }
    /// Sets the font family of the run.
    pub fn family(mut self, family: FontFamily) -> Self {
        self.family = Some(family);
        self
    }
}

/// Shared shaping contract. Desktop implementations use the renderer's fonts;
/// the synthetic implementation below is for deterministic headless tests.
///
/// Within one layout pass the framework may answer a repeated request for the
/// same text, style and width from an earlier answer, so the sizes from
/// `measure_styled` and `geometry_rich` must be the same for the same
/// arguments, and how often they are called is not specified.
pub trait TextMeasurer {
    /// The size of `text` in `style`. With `width` and a wrapping style, lines break
    /// to fit that width; `None` leaves the width unconstrained. The size must agree
    /// with `geometry(..).size` for the same arguments.
    fn measure_styled(&mut self, text: &str, style: &TextStyle, width: Option<f32>) -> Size;
    /// The shaped layout of `text` in `style`, for placing carets and hit testing.
    /// `width` is the width to wrap at, as for `measure_styled`.
    fn geometry(&mut self, text: &str, style: &TextStyle, width: Option<f32>) -> TextGeometry;

    /// Geometry of a rich block; byte offsets index the concatenated span
    /// texts. The default ignores span fonts, which is exact for measurers whose
    /// advances do not depend on weight, slant or family.
    fn geometry_rich(
        &mut self,
        spans: &[TextSpan],
        style: &TextStyle,
        width: Option<f32>,
    ) -> TextGeometry {
        let text: String = spans.iter().map(|span| span.text.as_str()).collect();
        self.geometry(&text, style, width)
    }

    /// How far the first line's baseline sits below the top of the block.
    /// The default is a typical Latin ascent; a measurer with real font
    /// metrics answers with them, and that is what baseline alignment lines
    /// text of different sizes up by.
    fn ascent(&mut self, style: &TextStyle) -> f32 {
        style.font_size * 0.8
    }

    /// The size of `text` on unwrapped lines in the default style at `font_size`
    /// logical pixels.
    fn measure(&mut self, text: &str, font_size: f32) -> Size {
        self.measure_styled(
            text,
            &TextStyle {
                font_size,
                ..TextStyle::default()
            },
            None,
        )
    }
}

/// A measurer that needs no fonts, for headless tests and for layouts that must
/// be the same everywhere. Every grapheme is one cell wide: `0.6` times the font
/// size plus the letter spacing, and at least 0.1 pixels. A line is `line_height`
/// times the font size tall, and font sizes under 1 pixel count as 1. Wrapped
/// text breaks after a fixed number of graphemes, not at word boundaries.
/// Hebrew and Arabic characters are right to left and letters and digits left to
/// right, which is enough to exercise bidirectional editing.
#[derive(Default)]
pub struct MonospaceMeasurer;

impl TextMeasurer for MonospaceMeasurer {
    // Counts what `geometry` lays out without building it: the size must stay
    // bit for bit equal to `geometry(..).size`.
    fn measure_styled(&mut self, text: &str, style: &TextStyle, width: Option<f32>) -> Size {
        let (advance, line_height) = style.monospace_cell();
        let limit = width
            .filter(|width| width.is_finite())
            .unwrap_or(f32::MAX)
            .max(advance);
        let per_line = if style.wrap == TextWrap::Word {
            ((limit / advance).floor() as usize).max(1)
        } else {
            usize::MAX
        };
        let extent = |count: usize| {
            let shift = match width {
                Some(width) if style.rtl && width.is_finite() => {
                    (width - count as f32 * advance).max(0.0)
                }
                _ => 0.0,
            };
            shift + count as f32 * advance
        };
        let mut lines = 1_usize;
        let mut count = 0_usize;
        let mut max_x = 0.0_f32;
        for grapheme in text.graphemes(true) {
            let hard = grapheme == "\n" || grapheme == "\r\n";
            if hard || count >= per_line {
                max_x = max_x.max(extent(count));
                lines += 1;
                count = 0;
            }
            if !hard {
                count += 1;
            }
        }
        max_x = max_x.max(extent(count));
        Size::new(max_x, lines as f32 * line_height)
    }

    fn geometry(&mut self, text: &str, style: &TextStyle, width: Option<f32>) -> TextGeometry {
        let (advance, line_height) = style.monospace_cell();
        let limit = width
            .filter(|width| width.is_finite())
            .unwrap_or(f32::MAX)
            .max(advance);
        let per_line = if style.wrap == TextWrap::Word {
            ((limit / advance).floor() as usize).max(1)
        } else {
            usize::MAX
        };
        // Visual lines in logical order: hard breaks and fixed-width wrapping.
        let mut lines: Vec<Vec<(usize, &str)>> = vec![Vec::new()];
        let mut starts = vec![0];
        for (byte, grapheme) in text.grapheme_indices(true) {
            if grapheme == "\n" || grapheme == "\r\n" {
                lines.push(Vec::new());
                starts.push(byte + grapheme.len());
                continue;
            }
            if lines.last().unwrap().len() >= per_line {
                lines.push(Vec::new());
                starts.push(byte);
            }
            lines.last_mut().unwrap().push((byte, grapheme));
        }
        let mut geometry = TextGeometry::default();
        let mut max_x = 0.0_f32;
        for (index, (items, start)) in lines.iter().zip(&starts).enumerate() {
            let y = index as f32 * line_height;
            // Strong characters set a direction; the rest follow their neighbour.
            let strong: Vec<Option<bool>> = items
                .iter()
                .map(|(_, grapheme)| grapheme.chars().next().and_then(strong_rtl))
                .collect();
            let base = style
                .base
                .unwrap_or_else(|| strong.iter().flatten().next().copied().unwrap_or(false));
            let mut current = base;
            let directions: Vec<bool> = strong
                .iter()
                .map(|direction| {
                    current = direction.unwrap_or(current);
                    current
                })
                .collect();
            // Runs opposite to the base direction are reversed, then an RTL
            // line is mirrored as a whole.
            let mut order: Vec<usize> = Vec::with_capacity(items.len());
            let mut at = 0;
            while at < items.len() {
                let mut end = at;
                while end < items.len() && directions[end] == directions[at] {
                    end += 1;
                }
                if directions[at] == base {
                    order.extend(at..end);
                } else {
                    order.extend((at..end).rev());
                }
                at = end;
            }
            if base {
                order.reverse();
            }
            let shift = match width {
                Some(width) if style.rtl && width.is_finite() => {
                    (width - items.len() as f32 * advance).max(0.0)
                }
                _ => 0.0,
            };
            for (slot, item) in order.iter().enumerate() {
                let (byte, grapheme) = items[*item];
                geometry.clusters.push(TextCluster {
                    bytes: byte..byte + grapheme.len(),
                    rect: Rect {
                        x: shift + slot as f32 * advance,
                        y,
                        width: advance,
                        height: line_height,
                    },
                    rtl: directions[*item],
                });
            }
            max_x = max_x.max(shift + items.len() as f32 * advance);
            let end = items
                .last()
                .map_or(*start, |(byte, grapheme)| byte + grapheme.len());
            geometry.lines.push(TextLine {
                y,
                height: line_height,
                rtl: base,
                bytes: *start..end,
            });
            if items.is_empty() {
                geometry.carets.push(CaretStop {
                    byte: *start,
                    rect: Rect {
                        x: shift,
                        y,
                        width: 1.0,
                        height: line_height,
                    },
                });
            }
        }
        geometry.clusters.sort_by_key(|cluster| cluster.bytes.start);
        for cluster in &geometry.clusters {
            geometry.carets.push(CaretStop {
                byte: cluster.bytes.start,
                rect: TextGeometry::edge(cluster, true),
            });
        }
        if let Some(last) = geometry.clusters.last()
            && last.bytes.end == text.len()
        {
            geometry.carets.push(CaretStop {
                byte: text.len(),
                rect: TextGeometry::edge(last, false),
            });
        }
        geometry.carets.sort_by_key(|caret| caret.byte);
        geometry.size = Size::new(max_x, lines.len() as f32 * line_height);
        geometry
    }
}

/// Direction of a strong character in the synthetic measurer: Hebrew and
/// Arabic blocks are right-to-left, letters and digits left-to-right.
fn strong_rtl(ch: char) -> Option<bool> {
    match ch {
        '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}' => Some(true),
        ch if ch.is_alphanumeric() => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(font_size: f32, wrap: TextWrap, rtl: bool, base: Option<bool>) -> TextStyle {
        TextStyle {
            font_size,
            wrap,
            rtl,
            base,
            ..TextStyle::default()
        }
    }

    fn measured(text: &str, style: &TextStyle, width: Option<f32>) -> Size {
        MonospaceMeasurer.measure_styled(text, style, width)
    }

    #[test]
    fn measuring_matches_the_geometry_size_bit_for_bit() {
        let long = "x".repeat(200);
        let texts = [
            "",
            "a",
            "abc def ghi",
            "a\n\nb",
            "trailing\n",
            "\n",
            "\r\n",
            "x\r\ny",
            "a\rb",
            "\r\r\n",
            "\n\r",
            "tab\tsep",
            "\u{7f}",
            "e\u{301}x",
            "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} ok",
            "\u{1f1fa}\u{1f1f8}\u{1f1e9}\u{1f1ea}",
            "\u{5d0}\u{5d1} ab",
            "\u{d55c}\u{ae00} \u{1112}\u{1161}\u{11ab}",
            long.as_str(),
        ];
        let widths = [
            None,
            Some(0.0),
            Some(-0.0),
            Some(-5.0),
            Some(1.0),
            Some(9.6),
            Some(26.0),
            Some(66.0),
            Some(1000.0),
            Some(f32::MAX),
            Some(f32::INFINITY),
            Some(f32::NAN),
        ];
        let sizes = [
            0.0,
            0.5,
            1.0,
            13.0,
            16.0,
            1e30,
            f32::INFINITY,
            f32::NAN,
            -3.0,
        ];
        let bases = [None, Some(true), Some(false)];
        for text in texts {
            for width in widths {
                for font_size in sizes {
                    for wrap in [TextWrap::None, TextWrap::Word] {
                        for rtl in [false, true] {
                            for base in bases {
                                let style = style(font_size, wrap, rtl, base);
                                let fast = measured(text, &style, width);
                                let slow = MonospaceMeasurer.geometry(text, &style, width).size;
                                assert_eq!(
                                    (fast.width.to_bits(), fast.height.to_bits()),
                                    (slow.width.to_bits(), slow.height.to_bits()),
                                    "{text:?} {width:?} {style:?}",
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn measuring_gives_known_sizes() {
        let plain = style(10.0, TextWrap::None, false, None);
        assert_eq!(measured("ab\ncd", &plain, None), Size::new(12.0, 28.0));
        assert_eq!(measured("", &plain, None), Size::new(0.0, 14.0));
        assert_eq!(measured("trailing\n", &plain, None), Size::new(48.0, 28.0));
    }

    #[test]
    fn a_hard_break_on_a_full_line_adds_no_empty_line() {
        let wrapped = style(10.0, TextWrap::Word, false, None);
        // Two items fit on a line at this width.
        assert_eq!(measured("ab\ncd", &wrapped, Some(12.0)).height, 28.0);
        assert_eq!(measured("abc\n", &wrapped, Some(12.0)).height, 42.0);
        assert_eq!(measured("abcdef", &wrapped, Some(12.0)).height, 42.0);
    }

    #[test]
    fn empty_lines_of_right_to_left_text_take_the_whole_width() {
        let rtl = style(10.0, TextWrap::None, true, None);
        assert_eq!(measured("", &rtl, Some(100.0)).width, 100.0);
        assert_eq!(measured("a\n", &rtl, Some(100.0)).width, 100.0);
        // At this size the five items lose a little in rounding, so only an
        // empty line reaches the width exactly.
        let rtl = style(26.45, TextWrap::None, true, None);
        for text in ["\nxxxxx", "xxxxx\n\nxxxxx"] {
            let size = measured(text, &rtl, Some(759.09));
            assert_eq!(size.width, 759.09, "{text:?}");
            let slow = MonospaceMeasurer.geometry(text, &rtl, Some(759.09)).size;
            assert_eq!(size, slow, "{text:?}");
        }
    }

    #[test]
    fn a_lone_carriage_return_is_an_item_and_crlf_is_a_break() {
        let plain = style(10.0, TextWrap::None, false, None);
        assert_eq!(measured("a\rb", &plain, None), Size::new(18.0, 14.0));
        assert_eq!(measured("a\r\nb", &plain, None), Size::new(6.0, 28.0));
    }
}
