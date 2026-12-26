//! Option types for the smaller containers and overlays: tooltips, tab
//! strips, split panes and popovers.
use crate::{Length, Style};
use alloc::borrow::Cow;
use alloc::boxed::Box;
use alloc::string::String;
use core::time::Duration;

/// Hover time before a tooltip appears.
pub const TOOLTIP_DELAY: Duration = Duration::from_millis(500);

/// Which side of its widget a tooltip prefers. It flips to the opposite side
/// when it would leave the window, and is always kept inside the window.
///
/// A popover takes it too, for its anchor
/// ([`PopoverOptions::placement`]), and differs in two ways: beside the anchor
/// it is level with the anchor's top edge and not centred on it, and the gap is
/// the popover's `margin`, where a tooltip has a fixed one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TooltipPlacement {
    /// Below the widget, level with its start edge; above it when there is no
    /// room below. A tooltip for the text under the pointer in an editor
    /// follows the pointer instead.
    #[default]
    Auto,
    /// Above the widget, level with its start edge.
    Above,
    /// Below the widget, level with its start edge.
    Below,
    /// Beside the widget, on the side it starts on: the left in a
    /// left-to-right window and the right in a right-to-left one.
    Before,
    /// Beside the widget, on the side it ends on: the right in a
    /// left-to-right window and the left in a right-to-left one.
    After,
}

/// Hover and focus help for a widget; see [`Ui::tooltip_with`](crate::Ui::tooltip_with).
/// Text alone converts into one, so `ui.tooltip_with("Save")` works.
#[derive(Clone, Debug, Default, PartialEq)]
#[must_use]
pub struct Tooltip {
    pub(crate) text: String,
    pub(crate) placement: TooltipPlacement,
    pub(crate) delay: Option<Duration>,
    // Boxed because most tooltips have none.
    pub(crate) style: Option<Box<Style>>,
}

impl Tooltip {
    /// A tooltip with `text`, placed as `TooltipPlacement::Auto` after
    /// [`TOOLTIP_DELAY`].
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// Which side of the widget it prefers.
    pub fn placement(mut self, placement: TooltipPlacement) -> Self {
        self.placement = placement;
        self
    }

    /// How long the pointer rests on the widget, or the keyboard focus stays
    /// on it, before the tooltip shows, instead of [`TOOLTIP_DELAY`]. A
    /// tooltip that follows another one closely shows after a shorter time.
    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = Some(delay);
        self
    }

    /// How the bubble looks. These take effect: `background`, `foreground`,
    /// `padding`, `radius`, `max_width` in pixels (the width of the bubble,
    /// padding included), `font_size`, `font_family`, `font_weight` and
    /// `italic`. A background, padding or radius left unset or zero takes the
    /// theme's.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(Box::new(style));
        self
    }
}

impl From<&str> for Tooltip {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

impl From<String> for Tooltip {
    fn from(text: String) -> Self {
        Self::new(text)
    }
}

impl From<&String> for Tooltip {
    fn from(text: &String) -> Self {
        Self::new(text)
    }
}

impl From<Cow<'_, str>> for Tooltip {
    fn from(text: Cow<'_, str>) -> Self {
        Self::new(text)
    }
}

/// Direction along which split panes are laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Axis {
    /// Panes side by side; the divider moves left and right.
    Horizontal,
    /// Panes stacked; the divider moves up and down.
    Vertical,
}

/// Presentation of a `Ui::popover`. [`Default`] gives a 280 px wide panel with
/// the default panel style.
///
/// Build it with [`PopoverOptions::default`] or [`PopoverOptions::bare`] and
/// `..`, so that a new field does not break it.
#[derive(Clone, Debug, PartialEq)]
pub struct PopoverOptions {
    /// Width of the panel, which replaces the `width` of [`style`](Self::style).
    /// The default is 280 logical pixels.
    pub width: Length,
    /// Panel style, unless the popover is [`bare`](Self::bare). A background
    /// left `None` takes the theme's `popup` colour, a radius or padding left
    /// at 0 takes 8 or 12 logical pixels, and the panel gets the theme's
    /// popup shadow and edge where the style has none.
    pub style: Style,
    /// Takes [`style`](Self::style) exactly: the panel gets no padding,
    /// radius, background, edge or shadow that the style does not ask for, so
    /// 0 is 0. [`width`](Self::width) applies. [`PopoverOptions::bare`] sets
    /// it.
    pub bare: bool,
    /// Which side of its anchor the popover prefers. It flips to the opposite
    /// side when there is no room and is always kept inside the window.
    ///
    /// [`Auto`](TooltipPlacement::Auto), the default, and
    /// [`Below`](TooltipPlacement::Below) open below the anchor, level with
    /// its start edge, and [`Above`](TooltipPlacement::Above) above it.
    /// [`Before`](TooltipPlacement::Before) and
    /// [`After`](TooltipPlacement::After) open beside it, level with its top
    /// edge, and swap sides in a right-to-left window.
    ///
    /// The `margin` of [`style`](Self::style) on the side that faces the
    /// anchor is the gap. Below the anchor its left (right-to-left: right)
    /// margin shifts the panel as well, and `Above` follows it there. A
    /// popover that `Auto` flips above its anchor has no gap.
    ///
    /// ```
    /// use glassmere_core::{PopoverOptions, TooltipPlacement};
    ///
    /// let submenu = PopoverOptions {
    ///     placement: TooltipPlacement::After,
    ///     ..PopoverOptions::default()
    /// };
    /// assert!(!submenu.bare);
    /// ```
    pub placement: TooltipPlacement,
}

impl Default for PopoverOptions {
    fn default() -> Self {
        Self {
            width: Length::Px(280.0),
            style: Style::default(),
            bare: false,
            placement: TooltipPlacement::Auto,
        }
    }
}

impl PopoverOptions {
    /// The default with [`bare`](Self::bare) set: the panel shows what the
    /// popover declares and nothing else.
    ///
    /// ```
    /// use glassmere_core::{PopoverOptions, Style};
    ///
    /// let options = PopoverOptions {
    ///     style: Style::default().radius(4.0),
    ///     ..PopoverOptions::bare()
    /// };
    /// assert!(options.bare);
    /// ```
    #[must_use]
    pub fn bare() -> Self {
        Self {
            bare: true,
            ..Self::default()
        }
    }
}
