//! `Style`, the layout and paint properties of one widget, with its defaults
//! and per-state overrides. The values it takes and what is done with it are
//! in the child modules, and everything is re-exported from here:
//!
//! - `layout`: lengths, alignment, grid tracks and areas, flow and direction.
//! - `values`: state paint, cursors, edges, focus rings, gradients, shadows.
//! - `builder`: the presets and setters of `Style`.
//! - `engine`: the conversion to the layout engine's style.
//! - `equal`: `same_as`, the comparison made for every node on every frame.
//! - `text`: `ResolvedText` and text inheritance.

use crate::Theme;
use crate::animation::{Animation, Effect, Transform, Transition};
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use glassmere_scene::{Color, Corners, FontFamily, TextAlign, TextStyle, TextWrap};

mod builder;
mod engine;
mod equal;
mod layout;
mod text;
mod values;

pub(crate) use engine::template_areas;
pub(crate) use layout::Flow;
pub use layout::{Align, AutoFlow, Direction, GridArea, Justify, Length, Track, TrackSize};
pub use text::ResolvedText;
pub use values::{
    AutoEdges, Cursor, Edges, FocusRing, Gradient, Paint, ScrollFade, Shadow, TextCut,
    TextDecoration, TextOverflow,
};

/// Overrides applied on top of the theme defaults while a state is active.
/// When several apply, a property that more than one sets takes the value from
/// the last of focused, hover, pressed and disabled.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StateStyles {
    /// Applied while the pointer is over the node and the node is enabled. The
    /// pointer is over the node it reaches: a widget that takes a press, a key
    /// or a drag, or a node with `blocks_pointer`. A plain container
    /// is never hovered.
    pub hover: Paint,
    /// Applied while the node is held down by the pointer, a touch or the
    /// keyboard and is enabled. A menu button counts as held down while its
    /// menu is open. As for `hover`, a plain container is never held down.
    pub pressed: Paint,
    /// Applied while the node has focus, however it got it.
    pub focused: Paint,
    /// Applied while the node is disabled.
    pub disabled: Paint,
}

/// Layout and paint properties of one widget. The text properties that are
/// `Option`s are `None` by default and take the value of the nearest ancestor
/// that sets one, and at the top the one [`ResolvedText::from_theme`] gives;
/// `background` `None` paints the widget kind's theme default.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct Style {
    /// The node's width: logical pixels, a fraction of the parent's width (see
    /// [`Length::Percent`]), or `Auto` for the size of its content or what the
    /// layout gives it.
    pub width: Length,
    /// The node's height: logical pixels, a fraction of the parent's height
    /// (see [`Length::Percent`]), or `Auto` for the size of its content or what
    /// the layout gives it.
    pub height: Length,
    /// `Auto` means unconstrained.
    pub min_width: Length,
    /// The largest width the node may take. `Auto` sets no limit.
    pub max_width: Length,
    /// The smallest height the node may take. `Auto` means unconstrained.
    pub min_height: Length,
    /// The largest height the node may take. `Auto` sets no limit.
    pub max_height: Length,
    /// width / height; the unspecified dimension follows the other.
    pub aspect_ratio: Option<f32>,
    /// Room kept between the box's edge and its content, on all four sides, in
    /// logical pixels. It is not inherited. The border adds to it; see
    /// `padding_sides` for a different amount per side.
    pub padding: f32,
    /// Padding per side, for a node that holds other nodes: `row`, `column`,
    /// `grid`, `container` and the like. When set it replaces `padding` there
    /// (the border still adds to it). A control that draws its own content, such
    /// as a label, a button, a field, a scroll view or a list, ignores it and
    /// keeps the one `padding`, because it lays that content out itself.
    pub padding_sides: Option<Edges>,
    /// Room kept clear outside the box, per side. It is not part of the box:
    /// the box's size and its hit area are what they were, and neighbours
    /// stay this far from it.
    pub margin: Edges,
    /// The sides whose margin is `auto`: it takes the room left over along
    /// that side, as `margin: auto` does in CSS, so `margin_left_auto` pushes a
    /// child to the end of a left-to-right row and auto margins on both sides
    /// of the cross axis centre it. The `margin` of a side that is auto is
    /// ignored.
    pub margin_auto: AutoEdges,
    /// The width of a border drawn along the edge of the box, inside it. It
    /// takes room like padding does, so the content starts inside it.
    pub border: f32,
    /// The border's colour; `None` takes the theme's `track` colour.
    pub border_color: Option<Color>,
    /// The border's width per side, for a node that holds other nodes (see
    /// `padding_sides`); when set it replaces `border` there. A side whose
    /// width is 0 draws nothing, so one edge can carry a rule. The sides are
    /// drawn straight, so `radius` rounds the fill but not these.
    pub border_sides: Option<Edges>,
    /// Room between children, in logical pixels, in a row, column or grid. 12
    /// by default (`Style::web` makes it 0). Not inherited. `row_gap` and
    /// `column_gap` override it on one axis.
    pub gap: f32,
    /// Overrides `gap` between rows when set.
    pub row_gap: Option<f32>,
    /// Overrides `gap` between columns when set.
    pub column_gap: Option<f32>,
    /// Flex grow factor: the share of the room left along the main axis that
    /// this child takes, relative to its siblings' `grow`. 0, the default,
    /// takes none.
    pub grow: f32,
    /// Children that do not fit along the main axis go on to a new line,
    /// as `flex-wrap: wrap` does, instead of overflowing or shrinking. `gap`
    /// (or `row_gap` and `column_gap`) is the room between the lines too.
    pub wrap_items: bool,
    /// Lays the children of a row or a column out from the end instead of the
    /// start, as `flex-direction: row-reverse` and `column-reverse` do: the
    /// first child is at the end of the main axis, and `justify_content`'s
    /// start is that end. Only the layout is reversed; the focus order and the
    /// order the children are declared in stay what they were.
    pub reverse: bool,
    /// The size along the main axis that `grow` and `shrink` start from, as
    /// `flex-basis` is in CSS. `Auto` starts from the width (or height) and,
    /// without one, from the content, so two children with `grow` 1 share
    /// what is left after their own sizes and end up unequal. A basis of 0 (or
    /// [`Style::flex`]) shares the whole space by `grow`, so they end up equal
    /// whatever is in them. Wins over `width` (`height` in a column) for the
    /// size it starts from.
    pub basis: Length,
    /// Flex shrink factor: how much the node gives way, in proportion to this
    /// factor and its size, when its siblings do not fit along the main axis.
    /// 0, the default, never shrinks.
    pub shrink: f32,
    /// Corner radius of the background, border and focus ring, in logical
    /// pixels. See `radius_corners` for a different one at each corner.
    pub radius: f32,
    /// A radius for each corner, as CSS's `border-radius: 8 8 0 0` gives them:
    /// when set it replaces `radius`. The background, the gradient, the border
    /// and the focus ring follow the corners, and a header with its own fill
    /// at the top of a rounded card is `Corners::top(8.0)`. An image, a
    /// background image and a shadow are rounded by the smallest of the four
    /// radii, so a corner is rounded only when all of them are, and the clip
    /// that holds a node's children stays a rectangle, as it is under
    /// `radius`. The corners are physical: the top left stays on the left in a
    /// right-to-left window. A state's `radius` replaces all four. Radii larger
    /// than the box are limited as CSS limits them; see
    /// [`Corners::limited`](glassmere_scene::Corners::limited).
    pub radius_corners: Option<Box<Corners>>,
    /// How children are placed across the container's cross axis (the axis a
    /// row or column does not run along). Overridden for one child by its
    /// `align_self`. `Start` by default.
    pub align_items: Align,
    /// How children are distributed along the main axis (horizontal in a row,
    /// vertical in a column); in a grid, how the tracks are placed in the
    /// container, where `Start` still lets auto-sized tracks fill it. `Start`
    /// by default.
    pub justify_content: Justify,
    /// How the lines of a wrapping container (`wrap_items`) share the room
    /// left across it, as `align-content` does; `None` stretches them to fill
    /// it, as `Stretch` does. It has an effect only when the container is
    /// taller (or wider, in a column) than its lines.
    ///
    /// It also places the line of text of a control across its box when the box
    /// is taller than the line: a button, a combo box, a menu button, a tab and
    /// a single-line field centre it, unless this is `Start` (the top) or `End`
    /// (the bottom). A label or a link is text, not a control, and stays at the
    /// top unless this is set; a text area always starts at the top.
    pub align_content: Option<Justify>,
    /// Overrides the parent's `align_items` for this node; `None` follows the
    /// parent.
    pub align_self: Option<Align>,
    /// Grid items only: alignment along the inline axis inside the cell, where
    /// `Start` is the side the reading direction starts from. Outside a grid it
    /// does nothing.
    pub justify_self: Option<Align>,
    /// Grid containers: explicit column and row templates.
    pub columns: Vec<Track>,
    /// Grid containers: explicit row templates, the counterpart of `columns`.
    pub rows: Vec<Track>,
    /// Sizes for implicitly created tracks; `Auto` when empty.
    pub auto_columns: Vec<Track>,
    /// Sizes for implicitly created rows, the counterpart of `auto_columns`.
    pub auto_rows: Vec<Track>,
    /// Grid containers: how children without an `area` are placed.
    pub auto_flow: AutoFlow,
    /// Grid containers: named areas, one string per row. Each holds
    /// whitespace-separated names, `.` marking an empty cell, as CSS
    /// `grid-template-areas` does: `"header header"`, `"nav main"`. A template
    /// that is ragged or has a name that is not one rectangle is reported as
    /// misuse by `Ui::grid`.
    pub areas: Vec<String>,
    /// Grid items only: explicit placement instead of auto-flow.
    pub area: Option<GridArea>,
    /// Grid items only: placement in the named area of the parent's `areas`.
    /// Wins over `area`.
    pub area_name: Option<String>,
    /// The fill colour of the box; `None` paints the widget kind's theme
    /// default. A button under the pointer or pressed shades an opaque one,
    /// unless its state styles give another.
    pub background: Option<Color>,
    /// The colour a widget draws what stands for its state in, as CSS's
    /// `accent-color` is: the fill of a checked check box or radio button
    /// and of a switch that is on, the filled part of a slider, a range
    /// slider and a progress bar, the dots of a spinner, the mark of today in
    /// a calendar, and the bar by the start edge of a selected row of a list,
    /// tree or grid. `None` takes the theme's `accent`; [`Color::TRANSPARENT`]
    /// draws none of it, so a list can show no bar. An app that does takes on
    /// what the bar is for: the selection's fill alone is under 3:1 against
    /// the other rows.
    ///
    /// What is drawn on the accent, such as the tick of a check box, is the
    /// window's colour, or the text colour when that is the one that can be
    /// seen on this accent. The accent against what is around it is the app's
    /// to keep at 3:1: `Theme::contrast_issues` checks the theme's, not this.
    /// A disabled widget keeps its disabled colours. Not inherited: it colours
    /// the widget it is set on, and a list's colour is not the colour of the
    /// check boxes in its rows. A progress bar or spinner with a `foreground`
    /// is drawn in that.
    pub accent_color: Option<Color>,
    /// A ramp of colours painted over `background` and under
    /// `background_image`.
    pub gradient: Option<Box<Gradient>>,
    /// Painted behind the node, or inside its edges. Boxed because most
    /// nodes have none.
    pub shadow: Option<Box<Shadow>>,
    /// Painted over `background` and under the content; see `BackgroundImage`.
    pub background_image: Option<Box<crate::BackgroundImage>>,
    /// The text colour, inherited by what is inside; `None` takes the parent's,
    /// and at the top the theme's `text` colour.
    pub foreground: Option<Color>,
    /// The text size in logical pixels, inherited by what is inside; `None`
    /// takes the parent's, and at the top the theme's font size.
    pub font_size: Option<f32>,
    /// The font family, inherited by what is inside; `None` takes the parent's,
    /// and at the top the theme's.
    pub font_family: Option<FontFamily>,
    /// The font weight on the usual 100 to 900 scale (400 regular, 700 bold),
    /// inherited by what is inside; `None` takes the parent's, and at the top
    /// 400.
    pub font_weight: Option<u16>,
    /// Whether the text is italic, inherited by what is inside; `None` takes
    /// the parent's, and at the top `false`.
    pub italic: Option<bool>,
    /// Where the lines of wrapped text sit between the edges of the box, and
    /// where a single line sits in a box wider than it: `Start`, `Center`,
    /// `End` or `Justify`. Inherited by what is inside, like the font. `None`
    /// takes the parent's, and at the top `Start`, where text is unless
    /// `justify_content` places it.
    pub text_align: Option<TextAlign>,
    /// The height of a line of text as a multiple of the font size, `1.4`
    /// unless set. Inherited by what is inside, like the font.
    pub line_height: Option<f32>,
    /// Extra advance after every character in logical pixels, `0` unless set;
    /// negative tightens. Inherited by what is inside, like the font.
    pub letter_spacing: Option<f32>,
    /// The node and everything inside it keeps its place in the layout but is
    /// not drawn, hit, focused or reported to accessibility, like CSS
    /// `visibility: hidden`. Unlike CSS a hidden subtree cannot show a child.
    pub hidden: bool,
    /// What is inside is not cut off at the edge of this box: a badge or a
    /// shadow-like decoration can hang over the corner, as with CSS
    /// `overflow: visible`. It still lies under the clip of the nearest
    /// ancestor that clips, and a scroll view, a list, a tab strip, a popup and
    /// a popover always clip.
    pub unclipped: bool,
    /// Whether text wraps at the width of its box (`Word`) or breaks only at
    /// line breaks in the text (`None`, the default). Unlike the text
    /// properties above it is not inherited.
    pub wrap: TextWrap,
    /// A rule drawn along a single line of text, in its colour:
    /// `Underline` under it, `LineThrough` through the middle, as
    /// `text-decoration` does. A link is underlined whatever this says. It
    /// applies to text that does not wrap (`wrap` is `None`).
    pub text_decoration: TextDecoration,
    /// What a single line of text that is wider than its box shows of the
    /// rest: `Ellipsis` (the default) ends it with `…` where the next
    /// character would not fit, as `text-overflow: ellipsis` does, and `Clip`
    /// cuts it at the edge. It applies to a label, a button and the like that
    /// do not wrap (`wrap` is `None`), and the name a screen reader gets is
    /// still the whole text. With `Ellipsis` and no `width` or `max_width` of
    /// its own, such a node is no wider than the box it is in; with `Clip` it
    /// is as wide as its text and runs past the box.
    pub text_overflow: TextOverflow,
    /// Overrides applied on top of the base look while the pointer, press,
    /// focus or disabled state is active; see [`StateStyles`]. Boxed because
    /// most nodes have none.
    pub states: Option<Box<StateStyles>>,
    /// Group opacity of the node and its subtree, 0..=1.
    pub opacity: f32,
    /// Visual-only transform about the node's center; layout, hit testing and
    /// accessibility keep using the untransformed bounds.
    pub transform: Transform,
    /// Animates background, foreground, radius, opacity and transform changes.
    pub transition: Option<Box<Transition>>,
    /// Animates the node from its previous position and size after layout moves it.
    pub layout_transition: Option<Box<Transition>>,
    /// Played from this look when the node first appears.
    pub enter: Option<Box<Effect>>,
    /// Played toward this look after the node is removed; the fading image is
    /// not interactive.
    pub exit: Option<Box<Effect>>,
    /// A keyframe animation that starts when the node appears; see
    /// [`Animation`]. Boxed because most nodes have none.
    pub animation: Option<Box<Animation>>,
    /// Takes the node out of flow and places its top-left corner at this
    /// offset from the parent's top-left corner.
    pub offset: Option<(f32, f32)>,
    /// Takes the pointer wherever the node is, as a box does in a browser: a
    /// click or a hover on it does not reach what lies under it. A container
    /// is otherwise transparent to the pointer, so a card, a panel or a
    /// floating toolbar drawn over a button leaves the button clickable through
    /// it; with this set it shields what is under it. What is inside the node
    /// still takes the pointer first.
    pub blocks_pointer: bool,
    /// Takes the node out of flow and places its bottom-right corner at this
    /// distance (right, bottom) from the parent's bottom-right corner, as
    /// `position: absolute; right; bottom` does, so a badge or a floating
    /// button stays in the corner whatever size the parent is. With `offset`
    /// as well the node is pinned on both sides, and a node with no width or
    /// height stretches between them. The edges are physical: the right edge
    /// stays on the right in a right-to-left window.
    pub offset_end: Option<(f32, f32)>,
    /// Whether the node can take focus, by a click or by Tab. `false` keeps a
    /// widget that is focusable by kind, a divider or a scroll container,
    /// out of the focus order, and a click on it takes focus away from what had
    /// it, as a click on nothing does.
    /// It still reacts to the pointer. A container that scrolls nothing is
    /// not focusable whatever this says.
    pub focusable: bool,
    /// The pointer shown over the node and over every descendant that sets none
    /// of its own, the nearest node up the tree that sets one winning. When
    /// none does, it is what the widget is: a hand over one that takes a press
    /// (unless `Context::set_pressable_cursor` says otherwise), an I-beam over
    /// text, the resize pointer over a divider and the arrow over everything
    /// else.
    pub cursor: Option<Cursor>,
    /// Where the node stands among its siblings when they overlap, as
    /// `z-index` does on a flex item: a higher value is painted later, so over
    /// the lower ones, and is hit first. Siblings with the same value keep the
    /// order they were declared in, and 0 is where a node is unless it says
    /// otherwise. It orders siblings only, so a child never leaves its parent's
    /// place in the stack; use an overlay (`popover`, `dialog`) to put
    /// something above the whole window. Layout and the focus order still
    /// follow the declaration order.
    pub z_index: i32,
    /// Fades what the node scrolls into a colour at each edge that hides more
    /// of it, so that one sees where there is something left to scroll to. The
    /// fade goes as the last of the content comes into view, takes no room and
    /// lets the pointer through, and what gets the focus or is scrolled into
    /// view stops clear of it. Nothing on a node that does not scroll, nor on
    /// a tab strip, which has shades of its own.
    pub scroll_fade: Option<Box<ScrollFade>>,
    /// How the node shows keyboard focus; `None` draws a ring 2 logical pixels
    /// wide in the theme's `focus` colour.
    pub focus_ring: Option<FocusRing>,
    /// Inherited like text properties; `None` takes the parent's direction.
    pub direction: Option<Direction>,
    /// Forces the direction a paragraph starts in, whatever its first strong
    /// character is. Inherited. `None` lets the text decide, which is what
    /// mixed content usually wants.
    pub base_direction: Option<Direction>,
}

impl Style {
    /// The radius of each corner: `radius_corners` where set, else `radius` on all four.
    pub(crate) fn corners(&self) -> Corners {
        self.radius_corners
            .as_deref()
            .copied()
            .unwrap_or(Corners::all(self.radius))
    }
}

impl Default for Style {
    fn default() -> Self {
        Self {
            width: Length::Auto,
            height: Length::Auto,
            min_width: Length::Auto,
            max_width: Length::Auto,
            min_height: Length::Auto,
            max_height: Length::Auto,
            aspect_ratio: None,
            base_direction: None,
            gradient: None,
            shadow: None,
            padding: 0.0,
            padding_sides: None,
            margin: Edges::ZERO,
            margin_auto: AutoEdges::NONE,
            border: 0.0,
            border_color: None,
            border_sides: None,
            gap: 12.0,
            row_gap: None,
            column_gap: None,
            grow: 0.0,
            wrap_items: false,
            reverse: false,
            basis: Length::Auto,
            shrink: 0.0,
            radius: 0.0,
            radius_corners: None,
            align_items: Align::Start,
            justify_content: Justify::Start,
            align_content: None,
            align_self: None,
            justify_self: None,
            columns: Vec::new(),
            rows: Vec::new(),
            auto_columns: Vec::new(),
            auto_rows: Vec::new(),
            auto_flow: AutoFlow::Row,
            areas: Vec::new(),
            area: None,
            area_name: None,
            background: None,
            accent_color: None,
            background_image: None,
            foreground: None,
            font_size: None,
            font_family: None,
            font_weight: None,
            italic: None,
            text_align: None,
            line_height: None,
            letter_spacing: None,
            hidden: false,
            unclipped: false,
            wrap: TextWrap::None,
            text_decoration: TextDecoration::None,
            text_overflow: TextOverflow::Ellipsis,
            states: None,
            opacity: 1.0,
            transform: Transform::IDENTITY,
            transition: None,
            layout_transition: None,
            enter: None,
            exit: None,
            animation: None,
            offset: None,
            blocks_pointer: false,
            offset_end: None,
            z_index: 0,
            scroll_fade: None,
            focus_ring: None,
            focusable: true,
            cursor: None,
            direction: None,
        }
    }
}
