//! Text measurement wrapped for timing, and how an element becomes a Taffy
//! style and a measured leaf.

use super::*;
use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;

/// The application's measurer, timed. Wrapping it rather than the call sites
/// means every path through the framework is counted, including the ones
/// layout takes on its own.
pub(super) struct Timed<'a, M> {
    pub(super) inner: &'a mut M,
    pub(super) spent: Duration,
}

impl<M: TextMeasurer> TextMeasurer for Timed<'_, M> {
    fn measure_styled(&mut self, text: &str, style: &TextStyle, width: Option<f32>) -> Size {
        let started = Instant::now();
        let measured = self.inner.measure_styled(text, style, width);
        self.spent += started.elapsed();
        measured
    }

    fn geometry(
        &mut self,
        text: &str,
        style: &TextStyle,
        width: Option<f32>,
    ) -> glassmere_scene::TextGeometry {
        let started = Instant::now();
        let geometry = self.inner.geometry(text, style, width);
        self.spent += started.elapsed();
        geometry
    }

    fn geometry_rich(
        &mut self,
        spans: &[crate::TextSpan],
        style: &TextStyle,
        width: Option<f32>,
    ) -> glassmere_scene::TextGeometry {
        let started = Instant::now();
        let geometry = self.inner.geometry_rich(spans, style, width);
        self.spent += started.elapsed();
        geometry
    }

    fn ascent(&mut self, style: &TextStyle) -> f32 {
        let started = Instant::now();
        let ascent = self.inner.ascent(style);
        self.spent += started.elapsed();
        ascent
    }

    fn measure(&mut self, text: &str, font_size: f32) -> Size {
        let started = Instant::now();
        let measured = self.inner.measure(text, font_size);
        self.spent += started.elapsed();
        measured
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Measurement {
    pub(super) size: Size,
    pub(super) wrapped: Option<(String, TextStyle)>,
    /// Rich blocks measure their styled runs instead of the plain text.
    pub(super) spans: Option<Vec<glassmere_scene::TextSpan>>,
    /// What the measurer last answered for this leaf; never part of equality.
    pub(super) remembered: Remembered,
}

/// The layout pass, the width given to the measurer (as bits, so every value
/// compares) and its answer. Taffy asks for a wrapped leaf's size several
/// times at one width in a pass, and the measurer answers the same each time.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Remembered(pub(super) Option<(u64, Option<u32>, Size)>);

/// Two leaves that differ only in what was remembered are the same
/// measurement: it must not make a node's context look changed.
impl PartialEq for Remembered {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

pub(super) fn layout_style(
    style: &Style,
    kind: Kind,
    one_line_leaf: bool,
    content: bool,
    direction: crate::Direction,
) -> taffy::Style {
    let mut result = style.layout(match kind {
        Kind::Row | Kind::SplitRow | Kind::TabList | Kind::Toast => Flow::Row,
        Kind::Button if content => Flow::Row,
        Kind::Grid => Flow::Grid,
        _ => Flow::Column,
    });
    // A line that ends with `…` when it does not fit is no wider than the box
    // it is in, so it shows the `…` there instead of running past the edge.
    if one_line_leaf
        && style.text_overflow == crate::TextOverflow::Ellipsis
        && style.wrap == TextWrap::None
        && style.width == crate::Length::Auto
        && style.max_width == crate::Length::Auto
    {
        result.max_size.width = taffy::LengthPercentageAuto::percent(1.0);
    }
    // Only a node that holds others is laid out by its padding alone; the rest
    // draw their content at the one `padding` and so keep it.
    if (style.padding_sides.is_some() || style.border_sides.is_some()) && !kind.holds_nodes() {
        result.padding = taffy::Rect::length(style.inset());
    }
    let rtl = direction == crate::Direction::Rtl;
    if rtl {
        result.direction = taffy::Direction::Rtl;
    }
    if matches!(kind, Kind::Popup | Kind::Popover) {
        result.position = taffy::Position::Absolute;
        result.inset.top = taffy::LengthPercentageAuto::percent(1.0);
        // Overlays hang from the start side of their owner.
        if rtl {
            result.inset.right = taffy::LengthPercentageAuto::length(0.0);
        } else {
            result.inset.left = taffy::LengthPercentageAuto::length(0.0);
        }
    }
    if kind == Kind::Toasts {
        // The bottom corner at the end of the reading direction.
        result.position = taffy::Position::Absolute;
        result.inset.bottom = taffy::LengthPercentageAuto::length(16.0);
        if rtl {
            result.inset.left = taffy::LengthPercentageAuto::length(16.0);
        } else {
            result.inset.right = taffy::LengthPercentageAuto::length(16.0);
        }
    }
    if kind == Kind::Dialog {
        result.position = taffy::Position::Absolute;
        result.inset.top = taffy::LengthPercentageAuto::length(0.0);
        result.inset.left = taffy::LengthPercentageAuto::length(0.0);
    }
    result
}

/// A text leaf that anchors an overlay (popup or popover) gains children, and
/// Taffy then ignores its measure context; keep its intrinsic size as a minimum.
pub(super) fn anchor_minimum(style: &mut taffy::Style, element: &Element, measured: Size) {
    if !element.children.is_empty() && element.kind.text_leaf(&element.control) {
        let padding = element.style.inset() * 2.0;
        style.min_size = taffy::Size {
            width: taffy::LengthPercentageAuto::length(measured.width + padding),
            height: taffy::LengthPercentageAuto::length(measured.height + padding),
        };
    }
}

impl Measurement {
    pub(super) fn fixed(size: Size) -> Self {
        Self {
            size,
            wrapped: None,
            spans: None,
            remembered: Remembered::default(),
        }
    }
    pub(super) fn text(
        text: &str,
        text_style: TextStyle,
        measurer: &mut impl TextMeasurer,
    ) -> Self {
        Self {
            size: measurer.measure_styled(text, &text_style, None),
            wrapped: (text_style.wrap == TextWrap::Word).then(|| (text.to_owned(), text_style)),
            spans: None,
            remembered: Remembered::default(),
        }
    }
    /// An image's natural size; nothing until a file has loaded.
    pub(super) fn image(element: &Element) -> Option<Self> {
        let Control::Image { image, .. } = &element.control else {
            return None;
        };
        Some(Self::fixed(
            image
                .as_ref()
                .map_or(Size::default(), glassmere_scene::Image::size),
        ))
    }
    /// A text leaf: plain, or the styled runs of a rich block, with room
    /// before it for what the control draws there.
    pub(super) fn leaf(
        element: &Element,
        text_style: TextStyle,
        measurer: &mut impl TextMeasurer,
    ) -> Self {
        let mut measured = Self::text_only(element, text_style, measurer);
        measured.size.width += element.control.lead();
        measured
    }

    fn text_only(
        element: &Element,
        text_style: TextStyle,
        measurer: &mut impl TextMeasurer,
    ) -> Self {
        if let Control::Reveal { other, .. } = &element.control {
            let width = measurer.measure_styled(other, &text_style, None).width;
            let mut measured = Self::text(&element.text, text_style, measurer);
            measured.size.width = measured.size.width.max(width);
            return measured;
        }
        let Control::RichText { runs, .. } = &element.control else {
            return Self::text(&element.text, text_style, measurer);
        };
        let spans = rich_text::spans(runs, Color::TRANSPARENT);
        Self {
            size: measurer.geometry_rich(&spans, &text_style, None).size,
            wrapped: (text_style.wrap == TextWrap::Word).then(|| (String::new(), text_style)),
            spans: Some(spans),
            remembered: Remembered::default(),
        }
    }
}
