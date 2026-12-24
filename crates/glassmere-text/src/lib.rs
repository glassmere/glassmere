//! Fonts, shaping and measuring, shared by the GPU and CPU renderers, which
//! draw from the same shaped buffers. Built on cosmic-text.
#![warn(missing_docs)]

pub use cosmic_text;
use cosmic_text::{
    Attrs, AttrsList, Buffer, BufferLine, Family, FontSystem, LayoutRun, LineEnding, Metrics,
    Shaping, Wrap,
};
use glassmere_scene::{
    CaretStop, FontFamily, Rect, Size, TextAlign, TextCluster, TextGeometry, TextLine,
    TextMeasurer, TextSpan, TextStyle, TextWrap,
};
use std::borrow::Cow;
use std::collections::hash_map::RandomState;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::{BuildHasher, Hash, Hasher};
use std::ops::Range;
use std::sync::OnceLock;
use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

/// Identifies one shaped block: its text and everything that shapes it.
///
/// A key feeds a hasher one word, computed when the key is built, so a lookup
/// does not hash the text again. Only `TextSystem::key` builds one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TextKey {
    text: Hashed,
    size: Skip<u32>,
    family: Skip<FontFamily>,
    weight: Skip<u16>,
    italic: Skip<bool>,
    wrap: Skip<TextWrap>,
    rtl: Skip<bool>,
    align: Skip<TextAlign>,
    line_height: Skip<u32>,
    letter_spacing: Skip<u32>,
    base: Skip<Option<bool>>,
    width: Skip<Option<u32>>,
    /// Byte length and overrides of each run of a rich block; empty for plain text.
    spans: Skip<Vec<SpanKey>>,
}

/// The text of a key with the hash of the whole key.
#[derive(Clone)]
struct Hashed {
    hash: u64,
    text: String,
}

impl Hash for Hashed {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(self.hash);
    }
}

// Equal keys have equal fields and so equal hashes; the hash only lets
// unequal keys differ early, the fields decide.
impl PartialEq for Hashed {
    fn eq(&self, other: &Self) -> bool {
        self.hash == other.hash && self.text == other.text
    }
}

impl Eq for Hashed {}

impl fmt::Debug for Hashed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.text, f)
    }
}

/// A field that is compared but is already part of the key's cached hash.
#[derive(Clone)]
struct Skip<T>(T);

impl<T> Hash for Skip<T> {
    fn hash<H: Hasher>(&self, _: &mut H) {}
}

impl<T: PartialEq> PartialEq for Skip<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<T: Eq> Eq for Skip<T> {}

impl<T: fmt::Debug> fmt::Debug for Skip<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

/// The seed and odd multiplier of the key hash, drawn once per process so
/// that every text system and thread hashes a key alike and the hash cannot
/// be predicted by whoever supplies the text. They must stay random and
/// secret: with a constant seed or an even multiplier, text can be crafted
/// that collides in every bucket of a map.
fn seed() -> (u64, u64) {
    static SEED: OnceLock<(u64, u64)> = OnceLock::new();
    *SEED.get_or_init(|| {
        let random = RandomState::new();
        (
            random.hash_one(0x6b65_795f_7365_6564_u64),
            random.hash_one(0x6b65_795f_6d75_6c74_u64) | 1,
        )
    })
}

/// Hashes a key's fields a word at a time, folding each product of the
/// running state and a word back on itself.
struct Fold {
    state: u64,
    mul: u64,
}

impl Fold {
    fn new() -> Self {
        let (state, mul) = seed();
        Self { state, mul }
    }

    fn add(&mut self, word: u64) {
        let product = u128::from(self.state ^ word) * u128::from(self.mul);
        self.state = (product as u64) ^ ((product >> 64) as u64);
    }
}

impl Hasher for Fold {
    fn write(&mut self, bytes: &[u8]) {
        let (words, tail) = bytes.as_chunks::<8>();
        for word in words {
            self.add(u64::from_le_bytes(*word));
        }
        if !tail.is_empty() {
            let mut word = [0; 8];
            word[..tail.len()].copy_from_slice(tail);
            self.add(u64::from_le_bytes(word));
        }
        // Without the length, "a" and "a\0" would give the same words.
        self.add(bytes.len() as u64);
    }

    fn write_u8(&mut self, value: u8) {
        self.add(u64::from(value));
    }

    fn write_u16(&mut self, value: u16) {
        self.add(u64::from(value));
    }

    fn write_u32(&mut self, value: u32) {
        self.add(u64::from(value));
    }

    fn write_u64(&mut self, value: u64) {
        self.add(value);
    }

    fn write_usize(&mut self, value: usize) {
        self.add(value as u64);
    }

    fn finish(&self) -> u64 {
        self.state
    }
}

type SpanKey = (
    usize,
    Option<[u8; 4]>,
    Option<u16>,
    Option<bool>,
    Option<FontFamily>,
);

fn family(family: &FontFamily) -> Family<'_> {
    match family {
        FontFamily::SansSerif => Family::SansSerif,
        FontFamily::Serif => Family::Serif,
        FontFamily::Monospace => Family::Monospace,
        FontFamily::Named(name) => Family::Name(name),
        _ => Family::SansSerif,
    }
}

#[cfg(test)]
fn attrs(font: &FontFamily, weight: u16, italic: bool) -> Attrs<'_> {
    spaced(font, weight, italic, 0.0)
}

/// `attrs` with `spacing` ems added after every glyph.
fn spaced(font: &FontFamily, weight: u16, italic: bool, spacing: f32) -> Attrs<'_> {
    let attrs = Attrs::new()
        .family(family(font))
        .weight(cosmic_text::Weight(weight.clamp(100, 900)))
        .style(if italic {
            cosmic_text::Style::Italic
        } else {
            cosmic_text::Style::Normal
        });
    if spacing == 0.0 {
        attrs
    } else {
        attrs.letter_spacing(spacing)
    }
}

/// Bytes of the mark that starts each line of a text whose direction is
/// forced. The left-to-right and right-to-left marks are three bytes each.
const MARK: usize = '\u{200f}'.len_utf8();

/// A strong character of the forced direction, without width. It is the
/// first strong character of its line, so the bidi algorithm takes the
/// paragraph direction from it.
fn mark(rtl: bool) -> &'static str {
    if rtl { "\u{200f}" } else { "\u{200e}" }
}

/// The lines of `text` and how each ends: at `\n`, `\r\n` or a lone `\r`. A
/// text that ends with one of these has an empty last line.
///
/// cosmic-text's own two splitters disagree with each other: one reads `\n\r`
/// as one ending, which puts the line after `\n\r\n` a byte late, and the one
/// for rich text makes two lines of a `\r\n`.
fn split_lines(text: &str) -> impl Iterator<Item = (Range<usize>, LineEnding)> {
    let mut next = Some(0);
    std::iter::from_fn(move || {
        let start = next.take()?;
        let Some(found) = text[start..].find(['\r', '\n']) else {
            return Some((start..text.len(), LineEnding::None));
        };
        let end = start + found;
        let ending = if text[end..].starts_with("\r\n") {
            LineEnding::CrLf
        } else if text[end..].starts_with('\n') {
            LineEnding::Lf
        } else {
            LineEnding::Cr
        };
        next = Some(end + ending.as_str().len());
        Some((start..end, ending))
    })
}

/// `line` without the paragraph separators that do not end a line, each
/// replaced by a character of its own length that separates nothing:
/// cosmic-text panics when the paragraphs of one line differ in direction.
fn one_paragraph(line: &str) -> Cow<'_, str> {
    const SEPARATORS: [char; 5] = ['\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2029}'];
    if !line.contains(SEPARATORS) {
        return Cow::Borrowed(line);
    }
    line.chars()
        .map(|ch| match ch {
            '\u{1c}'..='\u{1e}' => '\u{1f}',
            '\u{85}' => '\u{84}',
            '\u{2029}' => '\u{2028}',
            other => other,
        })
        .collect::<String>()
        .into()
}

/// A font file an application ships with itself, such as a brand typeface or
/// an icon font, for `AppOptions::fonts` or [`TextSystem::add_font`]. Cloning
/// one shares the bytes.
///
/// ```
/// # use glassmere_text::Font;
/// # static INTER: &[u8] = &[];
/// // let font = Font::from_static(include_bytes!("../assets/Inter.ttf"));
/// let font = Font::from_static(INTER);
/// assert_eq!(font.bytes().len(), 0);
/// ```
#[derive(Clone)]
pub struct Font(std::sync::Arc<dyn AsRef<[u8]> + Send + Sync>);

impl Font {
    /// A font compiled into the program, as `include_bytes!` gives it. The
    /// bytes are not copied.
    #[must_use]
    pub fn from_static(bytes: &'static [u8]) -> Self {
        Self(std::sync::Arc::new(bytes))
    }

    /// A font read at run time, such as from a file next to the executable.
    #[must_use]
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self(std::sync::Arc::new(bytes))
    }

    /// The font file's bytes.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        (*self.0).as_ref()
    }
}

impl fmt::Debug for Font {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Font({} bytes)", self.bytes().len())
    }
}

impl PartialEq for Font {
    /// Two fonts are equal when they share their bytes.
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

/// System fonts and shared shaping buffers for measurement, painting and editing.
pub struct TextSystem {
    /// The fonts available to shape with.
    pub fonts: FontSystem,
    /// Shaped blocks, kept between frames; see `ensure` and `retain`.
    pub buffers: HashMap<TextKey, Buffer>,
}

impl Default for TextSystem {
    fn default() -> Self {
        let mut fonts = FontSystem::new();
        // cosmic-text's generic defaults name Linux fonts that may be absent.
        // Select installed native families before shaping any cached buffers.
        let db = fonts.db_mut();
        let choose = |names: &[&str]| {
            names
                .iter()
                .find(|name| {
                    db.faces()
                        .any(|face| face.families.iter().any(|(family, _)| family == **name))
                })
                .map(|name| (*name).to_owned())
        };
        let serif = choose(&[
            "Times New Roman",
            "Times",
            "Noto Serif",
            "DejaVu Serif",
            "Liberation Serif",
        ]);
        let sans = choose(&[
            "Segoe UI",
            "Helvetica Neue",
            "Noto Sans",
            "DejaVu Sans",
            "Liberation Sans",
        ]);
        let mono = choose(&[
            "Consolas",
            "Menlo",
            "Noto Sans Mono",
            "DejaVu Sans Mono",
            "Liberation Mono",
        ]);
        if let Some(family) = serif {
            db.set_serif_family(family);
        }
        if let Some(family) = sans {
            db.set_sans_serif_family(family);
        }
        if let Some(family) = mono {
            db.set_monospace_family(family);
        }
        Self {
            fonts,
            buffers: HashMap::new(),
        }
    }
}

impl TextSystem {
    /// Shaping over exactly these font files and no system fonts; every generic
    /// family resolves to the first font. Intended for deterministic snapshots.
    ///
    /// # Panics
    ///
    /// Panics when none of the fonts parses.
    pub fn with_fonts(fonts: impl IntoIterator<Item = Vec<u8>>) -> Self {
        let mut db = cosmic_text::fontdb::Database::new();
        for font in fonts {
            db.load_font_data(font);
        }
        let family = db
            .faces()
            .next()
            .and_then(|face| face.families.first())
            .map(|(name, _)| name.clone())
            .expect("with_fonts requires at least one parseable font");
        db.set_sans_serif_family(family.clone());
        db.set_serif_family(family.clone());
        db.set_monospace_family(family);
        Self {
            fonts: FontSystem::new_with_locale_and_db("en-US".into(), db),
            buffers: HashMap::new(),
        }
    }

    /// Adds a font the application ships to the ones text is shaped with, and
    /// returns how many faces it held: 0 when the bytes are not a font file
    /// that can be read, more than one for a collection (`.ttc`). A style
    /// names its family with `Style::font_family`, as for an installed font.
    /// Blocks shaped before are shaped again.
    pub fn add_font(&mut self, font: &Font) -> usize {
        let faces = self
            .fonts
            .db_mut()
            .load_font_source(cosmic_text::fontdb::Source::Binary(font.0.clone()));
        self.buffers.clear();
        faces.len()
    }

    /// Whether a named family is installed. A style that asks for one that
    /// is not gets the default font instead, silently, which is what makes
    /// it worth reporting. The name is compared as shaping compares it, so
    /// its case counts.
    pub fn has_family(&self, name: &str) -> bool {
        self.fonts
            .db()
            .faces()
            .any(|face| face.families.iter().any(|(family, _)| family == name))
    }

    /// Shapes `text` at `font_size` in the default style, unless a buffer for
    /// it is already kept, and returns its key. A size under 1 is shaped as 1,
    /// and one that is not finite as 16.
    pub fn ensure(&mut self, text: &str, font_size: f32) -> TextKey {
        self.ensure_styled(
            text,
            &TextStyle {
                font_size,
                ..TextStyle::default()
            },
            None,
        )
    }

    /// [`ensure`](Self::ensure) with a style. `width` wraps the text only
    /// when there is one and `style.wrap` is not `TextWrap::None`; otherwise
    /// it is ignored, and the same key is returned with or without it.
    pub fn ensure_styled(&mut self, text: &str, style: &TextStyle, width: Option<f32>) -> TextKey {
        self.ensure_buffer(text, &[], style, width)
    }

    /// A rich block: per-span family, weight, slant and colour over the block style.
    pub fn ensure_rich(
        &mut self,
        spans: &[TextSpan],
        style: &TextStyle,
        width: Option<f32>,
    ) -> TextKey {
        let text: String = spans.iter().map(|span| span.text.as_str()).collect();
        self.ensure_buffer(&text, spans, style, width)
    }

    /// The cache key of a block, with the font size and width it is shaped at.
    ///
    /// Every field of the key is folded into its hash from the same value
    /// that is stored, so keys that are equal have equal hashes. A field added
    /// to `TextKey` is folded in here and wrapped in `Skip`.
    fn key(
        text: &str,
        spans: &[TextSpan],
        style: &TextStyle,
        width: Option<f32>,
    ) -> (TextKey, f32, Option<f32>) {
        let font_size = if style.font_size.is_finite() {
            style.font_size.max(1.0)
        } else {
            16.0
        };
        let width = if style.wrap == TextWrap::None {
            None
        } else {
            width
                .filter(|width| width.is_finite())
                .map(|width| width.max(1.0))
        };
        let size = font_size.to_bits();
        let weight = style.weight.clamp(100, 900);
        // Alignment needs a width, which only wrapped blocks have.
        let rtl = style.rtl && width.is_some();
        let align = if width.is_some() {
            style.align
        } else {
            TextAlign::Start
        };
        let width_bits = width.map(f32::to_bits);
        // Bits, so the key stays hashable; -0.0 and NaN are folded away first.
        let line_height = style.resolved_line_height().to_bits();
        let letter_spacing = if style.letter_spacing.is_finite() && style.letter_spacing != 0.0 {
            style.letter_spacing
        } else {
            0.0
        }
        .to_bits();
        // Most blocks are plain, and there is nothing to collect for them.
        let spans: Vec<SpanKey> = if spans.is_empty() {
            Vec::new()
        } else {
            spans
                .iter()
                .map(|span| {
                    (
                        span.text.len(),
                        span.color.map(|color| [color.0, color.1, color.2, color.3]),
                        span.weight,
                        span.italic,
                        span.family.clone(),
                    )
                })
                .collect()
        };
        let mut fold = Fold::new();
        (
            size,
            &style.family,
            weight,
            style.italic,
            style.wrap,
            rtl,
            align,
            line_height,
            letter_spacing,
            style.base,
            width_bits,
            &spans,
        )
            .hash(&mut fold);
        text.hash(&mut fold);
        let key = TextKey {
            text: Hashed {
                hash: fold.finish(),
                text: text.into(),
            },
            size: Skip(size),
            family: Skip(style.family.clone()),
            weight: Skip(weight),
            italic: Skip(style.italic),
            wrap: Skip(style.wrap),
            rtl: Skip(rtl),
            align: Skip(align),
            line_height: Skip(line_height),
            letter_spacing: Skip(letter_spacing),
            base: Skip(style.base),
            width: Skip(width_bits),
            spans: Skip(spans),
        };
        (key, font_size, width)
    }

    fn shape(
        fonts: &mut FontSystem,
        text: &str,
        spans: &[TextSpan],
        style: &TextStyle,
        font_size: f32,
        width: Option<f32>,
    ) -> Buffer {
        let line_height = style.resolved_line_height();
        let spacing = if style.letter_spacing.is_finite() {
            style.letter_spacing / font_size
        } else {
            0.0
        };
        let metrics = Metrics::new(font_size, font_size * line_height);
        let mut buffer = Buffer::new_empty(metrics);
        buffer.set_wrap(if style.wrap == TextWrap::None {
            Wrap::None
        } else {
            Wrap::WordOrGlyph
        });
        buffer.set_size(width, None);
        let base = spaced(&style.family, style.weight, style.italic, spacing);
        // Where each run lies in `text`, and how it looks.
        let mut at = 0;
        let runs: Vec<(Range<usize>, Attrs)> = spans
            .iter()
            .map(|span| {
                let run = spaced(
                    span.family.as_ref().unwrap_or(&style.family),
                    span.weight.unwrap_or(style.weight),
                    span.italic.unwrap_or(style.italic),
                    spacing,
                );
                // A span colour overrides the text area's default colour per glyph.
                let run = match span.color {
                    Some(color) => {
                        run.color(cosmic_text::Color::rgba(color.0, color.1, color.2, color.3))
                    }
                    None => run,
                };
                let start = at;
                at += span.text.len();
                (start..at, run)
            })
            .collect();
        // cosmic-text shapes an ASCII word in one run when every explicit
        // span overlapping it is compatible, and text with the default
        // attributes is not an explicit span: "bold:" would be all bold.
        // Defaults that no run uses make every run explicit.
        let defaults = if spans.is_empty() {
            base.clone()
        } else {
            base.clone()
                .weight(cosmic_text::Weight(style.weight.clamp(100, 900) ^ 1))
        };
        Self::set_lines(&mut buffer, text, &base, &defaults, &runs, style.base);
        if width.is_some() {
            Self::align_lines(&mut buffer, style);
        }
        buffer.shape_until_scroll(fonts, false);
        Self::keep_long_words(&mut buffer, fonts);
        buffer
    }

    /// Lays a paragraph out again that lost the start of a word: cosmic-text
    /// 0.19 gives a line without glyphs for it when the word has to be broken,
    /// runs against the direction of the paragraph and follows another that
    /// does.
    // ponytail: such a paragraph breaks at any glyph, not only in that word;
    // drop this once cosmic-text keeps the word.
    fn keep_long_words(buffer: &mut Buffer, fonts: &mut FontSystem) {
        let (size, width) = (buffer.metrics().font_size, buffer.size().0);
        let (cut, mono) = (buffer.ellipsize(), buffer.monospace_width());
        let (tab, hint) = (buffer.tab_width(), buffer.hinting());
        for line in &mut buffer.lines {
            let rows = line.layout_opt().map_or(&[][..], Vec::as_slice);
            if rows.len() > 1 && rows.iter().any(|row| row.glyphs.is_empty()) {
                line.reset_layout();
                line.layout(fonts, size, width, Wrap::Glyph, cut, mono, tab, hint);
            }
        }
    }

    /// Gives an empty buffer the lines of `text`, with the attributes of the
    /// `runs` that lie on each.
    fn set_lines(
        buffer: &mut Buffer,
        text: &str,
        base: &Attrs,
        defaults: &Attrs,
        runs: &[(Range<usize>, Attrs)],
        forced: Option<bool>,
    ) {
        // Marks the text as new, so that shaping does not skip the lines.
        buffer.set_text("", defaults, Shaping::Advanced, None);
        buffer.lines.clear();
        // A forced paragraph direction is a mark that starts each line.
        let mark = forced.map_or("", mark);
        let mut first = 0;
        for (line, ending) in split_lines(text) {
            let mut attrs = AttrsList::new(defaults);
            if !mark.is_empty() && !runs.is_empty() {
                attrs.add_span(0..mark.len(), base);
            }
            // Lines come in order, so the runs before this one are done with.
            first += runs[first..]
                .iter()
                .take_while(|(run, _)| run.end <= line.start)
                .count();
            for (run, look) in runs[first..]
                .iter()
                .take_while(|(run, _)| run.start < line.end)
            {
                let start = run.start.max(line.start) - line.start + mark.len();
                let end = run.end.min(line.end) - line.start + mark.len();
                if start < end {
                    attrs.add_span(start..end, look);
                }
            }
            buffer.lines.push(BufferLine::new(
                [mark, &one_paragraph(&text[line])].concat(),
                ending,
                attrs,
                Shaping::Advanced,
            ));
        }
    }

    /// Aligns the lines of a buffer that has a width, as the style says.
    fn align_lines(buffer: &mut Buffer, style: &TextStyle) {
        let align = match style.align {
            TextAlign::Center => Some(cosmic_text::Align::Center),
            // The end of right-to-left UI is the left edge, whatever the
            // text in it says.
            TextAlign::End if style.rtl => Some(cosmic_text::Align::Left),
            TextAlign::End => Some(cosmic_text::Align::End),
            TextAlign::Justify => Some(cosmic_text::Align::Justified),
            // Right-to-left UI starts at the right edge.
            TextAlign::Start if style.rtl => Some(cosmic_text::Align::Right),
            TextAlign::Start => None,
        };
        if align.is_some() {
            for line in &mut buffer.lines {
                line.set_align(align);
            }
        }
    }

    fn buffer(
        &mut self,
        text: &str,
        spans: &[TextSpan],
        style: &TextStyle,
        width: Option<f32>,
    ) -> &Buffer {
        let (key, font_size, width) = Self::key(text, spans, style, width);
        self.buffers
            .entry(key)
            .or_insert_with(|| Self::shape(&mut self.fonts, text, spans, style, font_size, width))
    }

    fn ensure_buffer(
        &mut self,
        text: &str,
        spans: &[TextSpan],
        style: &TextStyle,
        width: Option<f32>,
    ) -> TextKey {
        let (key, font_size, width) = Self::key(text, spans, style, width);
        if self.buffers.contains_key(&key) {
            return key;
        }
        let buffer = Self::shape(&mut self.fonts, text, spans, style, font_size, width);
        self.buffers.insert(key.clone(), buffer);
        key
    }

    /// Drops every buffer whose key is not in `active`. The GPU renderer
    /// calls it each time it prepares a scene, with the keys of the text that
    /// scene draws.
    pub fn retain(&mut self, active: &HashSet<TextKey>) {
        self.buffers.retain(|key, _| active.contains(key));
    }

    fn size(buffer: &Buffer) -> Size {
        let mut size = Size::new(0.0, buffer.metrics().line_height);
        for run in buffer.layout_runs() {
            let width = match buffer.size().0 {
                Some(wrap) if run.line_w > wrap => run.line_w.min(wrap.max(Self::ink_width(&run))),
                _ => run.line_w,
            };
            size.width = size.width.max(width);
            size.height = size.height.max(run.line_top + run.line_height);
        }
        size
    }

    /// From the left of the first glyph of a line that is not a space to the
    /// right of the last: what of an overlong wrapped line does not hang.
    fn ink_width(run: &LayoutRun<'_>) -> f32 {
        let (left, right) = run
            .glyphs
            .iter()
            .filter(|glyph| glyph.w > 0.0 && !run.text[glyph.start..glyph.end].trim().is_empty())
            .fold((f32::MAX, f32::MIN), |(left, right), glyph| {
                (left.min(glyph.x), right.max(glyph.x + glyph.w))
            });
        (right - left).max(0.0)
    }
}

impl TextMeasurer for TextSystem {
    fn measure_styled(&mut self, text: &str, style: &TextStyle, width: Option<f32>) -> Size {
        Self::size(self.buffer(text, &[], style, width))
    }

    fn geometry(&mut self, text: &str, style: &TextStyle, width: Option<f32>) -> TextGeometry {
        Self::extract(
            self.buffer(text, &[], style, width),
            text,
            style.base.is_some(),
        )
    }

    /// The font's own ascent for this size, from a line shaped with it.
    fn ascent(&mut self, style: &TextStyle) -> f32 {
        self.buffer("M", &[], style, None)
            .layout_runs()
            .next()
            .map_or(style.font_size * 0.8, |run| run.line_y)
    }

    fn geometry_rich(
        &mut self,
        spans: &[TextSpan],
        style: &TextStyle,
        width: Option<f32>,
    ) -> TextGeometry {
        let text: String = spans.iter().map(|span| span.text.as_str()).collect();
        Self::extract(
            self.buffer(&text, spans, style, width),
            &text,
            style.base.is_some(),
        )
    }
}

/// The glyphs of one cluster of a run: the bytes they shape, how far they
/// reach and which way the first of them runs.
struct GlyphCluster {
    start: usize,
    end: usize,
    left: f32,
    right: f32,
    rtl: bool,
}

/// The clusters of a run's glyphs, ordered by the bytes they cover, in
/// `clusters`. Glyphs of one cluster, such as the parts of a ligature, share
/// their bytes; the glyphs are not in byte order in right-to-left text.
fn glyph_clusters(glyphs: &[cosmic_text::LayoutGlyph], clusters: &mut Vec<GlyphCluster>) {
    clusters.clear();
    clusters.extend(
        glyphs
            .iter()
            .filter(|glyph| glyph.start < glyph.end)
            .map(|glyph| GlyphCluster {
                start: glyph.start,
                end: glyph.end,
                left: glyph.x,
                right: glyph.x + glyph.w,
                rtl: glyph.level.is_rtl(),
            }),
    );
    // A stable sort keeps the first glyph of a cluster first, and a cluster
    // is the bytes it covers: those of two clusters do not overlap.
    clusters.sort_by_key(|cluster| (cluster.start, cluster.end));
    clusters.dedup_by(|part, cluster| {
        let same = (part.start, part.end) == (cluster.start, cluster.end);
        if same {
            cluster.left = cluster.left.min(part.left);
            cluster.right = cluster.right.max(part.right);
        }
        same
    });
}

/// The first grapheme boundary of `text` at or after `at`.
fn grapheme_boundary_from(text: &str, at: usize) -> usize {
    let mut cursor = GraphemeCursor::new(at, text.len(), true);
    match cursor.is_boundary(text, 0) {
        Ok(false) => cursor
            .next_boundary(text, 0)
            .ok()
            .flatten()
            .unwrap_or(text.len()),
        _ => at,
    }
}

impl TextSystem {
    /// Grapheme clusters and caret stops of a shaped buffer over `text`. A
    /// buffer shaped with a forced direction has a mark at the start of each
    /// line that `text` does not; offsets are those of `text`.
    fn extract(buffer: &Buffer, text: &str, forced: bool) -> TextGeometry {
        let mut result = TextGeometry {
            size: Self::size(buffer),
            ..TextGeometry::default()
        };
        let bases: Vec<usize> = split_lines(text).map(|(line, _)| line.start).collect();
        let mut clusters = Vec::new();
        let mut paragraph = None;
        for run in buffer.layout_runs() {
            let base = bases.get(run.line_i).copied().unwrap_or(0);
            let lead = if forced { MARK } else { 0 };
            let (start, end) = Self::glyph_range(&run, lead);
            // A wrap can leave the space a paragraph starts with off its first
            // line, which it is part of all the same.
            let first = paragraph.replace(run.line_i) != Some(run.line_i);
            let left_off = if first { start } else { 0 };
            let stops = result.carets.len();
            result.lines.push(TextLine {
                y: run.line_top,
                height: run.line_height,
                rtl: run.rtl,
                bytes: base + start - left_off..base + end,
            });
            glyph_clusters(run.glyphs, &mut clusters);
            // Only the graphemes this line's glyphs cover: a wrapped line's
            // `run.text` is its whole paragraph.
            let text_of_line = &run.text[lead..];
            let from = grapheme_boundary_from(text_of_line, start);
            for (inner, grapheme) in text_of_line[from..]
                .grapheme_indices(true)
                .map(|(inner, grapheme)| (from + inner, grapheme))
                .take_while(|(inner, _)| *inner < end)
            {
                let byte = lead + inner;
                let Some(cluster) = clusters
                    .partition_point(|cluster| cluster.start <= byte)
                    .checked_sub(1)
                    .map(|found| &clusters[found])
                    .filter(|cluster| byte < cluster.end)
                else {
                    continue;
                };
                let (left, right) = (cluster.left, cluster.right);
                let first = cluster.start.max(lead);
                let cluster_text = &run.text[first..cluster.end];
                let count = cluster_text.graphemes(true).count().max(1);
                let offset = run.text[first..byte].graphemes(true).count();
                let advance = (right - left) / count as f32;
                let rtl = cluster.rtl;
                let x = if rtl {
                    right - advance * (offset + 1) as f32
                } else {
                    left + advance * offset as f32
                };
                let rect = Rect {
                    x,
                    y: run.line_top,
                    width: advance,
                    height: run.line_height,
                };
                result.clusters.push(TextCluster {
                    bytes: base + inner..base + inner + grapheme.len(),
                    rect,
                    rtl,
                });
                result.carets.push(CaretStop {
                    byte: base + inner,
                    rect: Rect {
                        x: if rtl { x + advance } else { x },
                        width: 1.0,
                        ..rect
                    },
                });
            }
            if let Some(stop) = result.carets.get(stops).copied() {
                for (byte, _) in text_of_line[..left_off].grapheme_indices(true) {
                    let byte = base + byte;
                    result.carets.push(CaretStop { byte, ..stop });
                }
            }
            if run.glyphs.is_empty() || run.text.len() == lead {
                result.carets.push(CaretStop {
                    byte: base,
                    rect: Rect {
                        x: Self::empty_line_x(buffer, &run),
                        y: run.line_top,
                        width: 1.0,
                        height: run.line_height,
                    },
                });
            }
        }
        result.clusters.sort_by_key(|cluster| cluster.bytes.start);
        Self::skipped_carets(&mut result, text);
        result.carets.sort_by_key(|caret| caret.byte);
        result.carets.dedup_by_key(|caret| caret.byte);
        Self::close_carets(&mut result, text.len());
        result
    }

    /// Where the text of an empty line would start: at its mark, which is
    /// placed like any text, or where its alignment puts nothing.
    fn empty_line_x(buffer: &Buffer, run: &LayoutRun<'_>) -> f32 {
        if let Some(mark) = run.glyphs.first() {
            return mark.x;
        }
        let width = buffer.size().0.unwrap_or(0.0);
        match buffer.lines[run.line_i].align() {
            Some(cosmic_text::Align::Center) => width / 2.0,
            Some(cosmic_text::Align::Right | cosmic_text::Align::End) => width,
            _ => 0.0,
        }
    }

    /// The first and last byte of the glyphs of a line, less its mark.
    fn glyph_range(run: &LayoutRun<'_>, lead: usize) -> (usize, usize) {
        let start = run
            .glyphs
            .iter()
            .map(|glyph| glyph.start)
            .min()
            .unwrap_or(0)
            .saturating_sub(lead);
        let end = run
            .glyphs
            .iter()
            .map(|glyph| glyph.end)
            .max()
            .unwrap_or(0)
            .saturating_sub(lead);
        (start, end)
    }

    /// Adds the stops in the whitespace a wrap leaves off its lines, at the
    /// end of the grapheme before it. Without one, `TextGeometry::caret` puts
    /// an offset there at the end of the whole text.
    fn skipped_carets(result: &mut TextGeometry, text: &str) {
        let ends = result.clusters.iter().skip(1).map(|next| next.bytes.start);
        for (last, next) in result.clusters.iter().zip(ends.chain([text.len()])) {
            let Some(gap) = text.get(last.bytes.end..next) else {
                continue;
            };
            // Past a line break, the lines have stops of their own.
            let gap = &gap[..gap.find(['\r', '\n']).map_or(gap.len(), |at| at + 1)];
            for (at, _) in gap.grapheme_indices(true).skip(1) {
                result.carets.push(CaretStop {
                    byte: last.bytes.end + at,
                    rect: Self::trailing_edge(last),
                });
            }
        }
    }

    /// The caret box at the end of a cluster in reading order.
    fn trailing_edge(cluster: &TextCluster) -> Rect {
        let x = if cluster.rtl {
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

    /// Adds the stop at the end of the text when the last cluster does not
    /// reach it.
    fn close_carets(result: &mut TextGeometry, len: usize) {
        // A text that ends in a line break ends on an empty line, which has a
        // stop at the end offset already.
        if let Some(last) = result.clusters.last()
            && result.carets.last().is_none_or(|stop| stop.byte != len)
        {
            result.carets.push(CaretStop {
                byte: len,
                rect: Self::trailing_edge(last),
            });
        }
    }
}

#[cfg(test)]
mod tests;
