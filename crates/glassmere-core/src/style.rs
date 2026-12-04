use crate::Theme;
use crate::animation::{Animation, Effect, Transform, Transition};
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use glassmere_scene::{Color, FontFamily, TextAlign, TextStyle, TextWrap};

/// A size along one axis, as `width`, `min_width`, `max_width` and `basis` take
/// it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[non_exhaustive]
pub enum Length {
    /// Left to the layout: the size of the content, or what flex or grid layout
    /// gives the node. As a minimum or maximum it sets no limit.
    #[default]
    Auto,
    /// A fixed size in logical pixels.
    Px(f32),
    /// A fraction of the parent's size along the same axis, e.g. 1.0 for all of
    /// it, counting only the room inside the parent's padding and border. For
    /// a grid item the fraction is of its grid area, the cell or cells it
    /// covers.
    Percent(f32),
}

/// Cross-axis alignment of children, or of one child through `align_self`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Align {
    /// At the start of the cross axis. Children keep their own size across it.
    /// The default.
    #[default]
    Start,
    /// Centred on the cross axis.
    Center,
    /// At the end of the cross axis.
    End,
    /// Stretched across the cross axis, for children that have no size of their
    /// own along it.
    Stretch,
    /// Lines up the text baselines of the children of a row.
    Baseline,
}

/// Main-axis distribution of children.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Justify {
    /// Packed at the start of the main axis. The default. In a reversed row or
    /// column (`Style::reverse`) the start of the main axis is its end. In a
    /// grid the auto-sized tracks still grow to fill the container, as they do
    /// with `Stretch`.
    #[default]
    Start,
    /// Packed in the middle of the main axis.
    Center,
    /// Packed at the end of the main axis.
    End,
    /// Lets what can stretch fill the container: the auto-sized tracks of a
    /// grid, or the lines of a wrapping row or column (`align_content`). As
    /// `justify_content` on a row or column it leaves the children at the
    /// start, as CSS does.
    Stretch,
    /// The first child at the start and the last at the end, with equal room
    /// between neighbours.
    SpaceBetween,
    /// Equal room around every child, so the room at either end is half of that
    /// between neighbours.
    SpaceAround,
    /// Equal room between neighbours and at both ends.
    SpaceEvenly,
}

/// One bound of a grid track.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum TrackSize {
    /// A fixed size in logical pixels.
    Px(f32),
    /// A fraction of the grid container's size, 1.0 being all of it, counting
    /// only the room inside the container's padding and border.
    Percent(f32),
    /// A share of the free space, in proportion to the other `Fr` tracks. As a
    /// minimum it is taken as `Auto`, so it is only meaningful as a maximum.
    Fr(f32),
    /// Sized by the items in the track.
    Auto,
}

/// A grid track template entry.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Track {
    /// A track of a fixed size in logical pixels.
    Px(f32),
    /// A track that is a fraction of the grid container's size, 1.0 being all
    /// of it, counting only the room inside the container's padding and
    /// border.
    Percent(f32),
    /// A share of the free space, in proportion to the other `Fr` tracks:
    /// `Fr(2.0)` takes twice what `Fr(1.0)` does, unless the items in a track
    /// need more room than its share.
    Fr(f32),
    /// A track sized by the items in it.
    Auto,
    /// A track at least as large as the first size and at most as large as the
    /// second. `MinMax(TrackSize::Px(120.0), TrackSize::Fr(1.0))` is at least
    /// 120 logical pixels and takes a share of the free space. An `Fr` as the
    /// first size is treated as `Auto`.
    MinMax(TrackSize, TrackSize),
    /// The tracks repeated a fixed number of times; a count of 0 is taken as 1.
    /// The tracks may be `MinMax`. A `Repeat`, `AutoFill` or `AutoFit` among
    /// them is taken as one `Auto` track.
    Repeat(u16, Vec<Track>),
    /// As many repetitions as fit the container, empty ones included. The
    /// tracks need a definite size: `Px`, `Percent`, or a `MinMax` with one.
    /// Tracks that are `Auto` or `Fr` are repeated once.
    AutoFill(Vec<Track>),
    /// Like `AutoFill`, but repetitions no item landed in collapse to nothing.
    AutoFit(Vec<Track>),
}

impl Track {
    /// A [`Track::Repeat`] of `tracks`, `count` times.
    pub fn repeat(count: u16, tracks: Vec<Track>) -> Self {
        Self::Repeat(count, tracks)
    }
    /// A [`Track::AutoFill`] of `tracks`.
    pub fn auto_fill(tracks: Vec<Track>) -> Self {
        Self::AutoFill(tracks)
    }
    /// A [`Track::AutoFit`] of `tracks`.
    pub fn auto_fit(tracks: Vec<Track>) -> Self {
        Self::AutoFit(tracks)
    }
}

/// How a grid places children that have no explicit `area`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum AutoFlow {
    /// Fills each row in turn, adding rows as needed.
    #[default]
    Row,
    /// Fills each column in turn, adding columns as needed.
    Column,
    /// `Row`, but a smaller child may fill a hole an earlier larger one left.
    RowDense,
    /// `Column`, with the same hole filling.
    ColumnDense,
}

/// Checks a `Style::areas` template and returns it in the engine's form. Each
/// string is one row of whitespace-separated names, with `.` for an empty cell;
/// every row has the same number of cells and a name covers one rectangle.
pub(crate) fn template_areas(
    rows: &[String],
) -> Result<taffy::style::GridTemplateAreas<String>, String> {
    let cells: Vec<Vec<&str>> = rows
        .iter()
        .map(|row| row.split_whitespace().collect())
        .collect();
    let columns = cells.first().map_or(0, Vec::len);
    if cells.iter().any(|row| row.len() != columns) {
        return Err("every row of `areas` needs the same number of cells".to_owned());
    }
    let mut areas: Vec<taffy::style::GridTemplateArea<String>> = Vec::new();
    for (row, names) in cells.iter().enumerate() {
        for (column, name) in names.iter().enumerate() {
            if *name == "." {
                continue;
            }
            let (row, column) = (row as u16, column as u16);
            match areas.iter_mut().find(|area| area.name == *name) {
                Some(area) => {
                    area.row_start = area.row_start.min(row);
                    area.row_end = area.row_end.max(row + 1);
                    area.column_start = area.column_start.min(column);
                    area.column_end = area.column_end.max(column + 1);
                }
                None => areas.push(taffy::style::GridTemplateArea {
                    name: (*name).to_owned(),
                    row_start: row,
                    row_end: row + 1,
                    column_start: column,
                    column_end: column + 1,
                }),
            }
        }
    }
    for area in &areas {
        for row in area.row_start..area.row_end {
            for column in area.column_start..area.column_end {
                if cells[row as usize][column as usize] != area.name {
                    return Err(format!("area `{}` is not a rectangle", area.name));
                }
            }
        }
    }
    Ok(taffy::style::GridTemplateAreas {
        areas: areas
            .into_iter()
            .map(|area| taffy::style::GridTemplateArea {
                // Taffy counts lines from one.
                row_start: area.row_start + 1,
                row_end: area.row_end + 1,
                column_start: area.column_start + 1,
                column_end: area.column_end + 1,
                ..area
            })
            .collect(),
        row_count: cells.len() as u16,
        column_count: columns as u16,
    })
}

/// Explicit grid placement in 1-based lines. [`GridArea::cell`] covers one
/// cell, and a span of 0 is taken as 1. A line of 0 leaves that axis to
/// auto-flow, so the child still takes `column_span` or `row_span` tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridArea {
    /// The line the item starts at on the column axis, counting from 1. 0
    /// leaves the column to auto-flow.
    pub column: u16,
    /// The line the item starts at on the row axis, counting from 1. 0 leaves
    /// the row to auto-flow.
    pub row: u16,
    /// How many columns the item covers; 1 for a single cell, and 0 is taken
    /// as 1.
    pub column_span: u16,
    /// How many rows the item covers; 1 for a single cell, and 0 is taken as
    /// 1.
    pub row_span: u16,
}

impl GridArea {
    /// The single cell at `column` and `row`, both counting from 1.
    pub fn cell(column: u16, row: u16) -> Self {
        Self {
            column,
            row,
            column_span: 1,
            row_span: 1,
        }
    }
    /// Placed by auto-flow, covering the given number of tracks.
    pub fn auto_span(column_span: u16, row_span: u16) -> Self {
        Self::span(0, 0, column_span, row_span)
    }
    /// An item starting at line `column` and `row` (1-based; 0 leaves that axis
    /// to auto-flow) and covering `column_span` columns and `row_span` rows.
    pub fn span(column: u16, row: u16, column_span: u16, row_span: u16) -> Self {
        Self {
            column,
            row,
            column_span,
            row_span,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Flow {
    Column,
    Row,
    Grid,
}

/// Reading and layout direction. Rows, grids, tab strips and split panes run
/// from the start side, which is the right in `Rtl`; text blocks align there.
/// Pixel values (`offset`, `offset_end` and transforms) stay physical.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    /// Left to right: rows and grids run from the left, text blocks align left.
    /// The default.
    #[default]
    Ltr,
    /// Right to left: rows and grids run from the right, text blocks align
    /// right.
    Rtl,
}

/// Paint properties a pseudo-state may override. Layout never changes with state,
/// so state transitions stay repaint-only.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Paint {
    /// Replaces the background colour while the state is active; `None` keeps
    /// it.
    pub background: Option<Color>,
    /// Replaces the foreground (text) colour while the state is active; `None`
    /// keeps it.
    pub foreground: Option<Color>,
    /// Replaces the corner radius, in logical pixels, while the state is
    /// active; `None` keeps it.
    pub radius: Option<f32>,
    /// Replaces the group opacity, 0..=1, while the state is active; `None`
    /// keeps it. It replaces the node's opacity and is not multiplied with it.
    pub opacity: Option<f32>,
    /// Replaces the visual transform while the state is active; `None` keeps
    /// it.
    pub transform: Option<Transform>,
}

impl Paint {
    /// A `Paint` that overrides only the opacity, 0..=1.
    pub fn opacity(opacity: f32) -> Self {
        Self {
            opacity: Some(opacity),
            ..Self::default()
        }
    }
    /// A `Paint` that overrides only the transform.
    pub fn transform(transform: Transform) -> Self {
        Self {
            transform: Some(transform),
            ..Self::default()
        }
    }
    /// A `Paint` that overrides only the background colour.
    pub fn background(color: Color) -> Self {
        Self {
            background: Some(color),
            ..Self::default()
        }
    }
    /// A `Paint` that overrides only the foreground colour.
    pub fn foreground(color: Color) -> Self {
        Self {
            foreground: Some(color),
            ..Self::default()
        }
    }
}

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
    /// child to the end of a row and auto margins on both sides of the cross
    /// axis centre it. The `margin` of a side that is auto is ignored.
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
    /// pixels.
    pub radius: f32,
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
    /// rest: `Clip` cuts it at the edge, `Ellipsis` ends it with `…` where the
    /// next character would not fit, as `text-overflow: ellipsis` does. It
    /// applies to a label, a button and the like that do not wrap
    /// (`wrap` is `None`), and the name a screen reader gets is still the whole
    /// text.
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
            text_overflow: TextOverflow::Clip,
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
            focus_ring: None,
            focusable: true,
            cursor: None,
            direction: None,
        }
    }
}

/// The shape of the pointer over a node, as `Style::cursor` sets it and
/// `Context::cursor` reports it for a host to show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Cursor {
    /// The arrow.
    #[default]
    Default,
    /// The hand over something that can be pressed.
    Pointer,
    /// The I-beam over text.
    Text,
    /// A crosshair.
    Crosshair,
    /// Four arrows: something that can be moved.
    Move,
    /// An open hand: something that can be grabbed and dragged.
    Grab,
    /// A closed hand: something being dragged.
    Grabbing,
    /// A pointer that says the action is not available here.
    NotAllowed,
    /// A pointer with a question mark: help is available.
    Help,
    /// A pointer that says the program is busy.
    Wait,
    /// Left and right edges, as over a column divider.
    ColResize,
    /// Top and bottom edges, as over a row divider.
    RowResize,
}

/// Which sides of a box have an automatic margin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AutoEdges {
    /// Whether the top margin is automatic.
    pub top: bool,
    /// Whether the right margin is automatic.
    pub right: bool,
    /// Whether the bottom margin is automatic.
    pub bottom: bool,
    /// Whether the left margin is automatic.
    pub left: bool,
}

impl AutoEdges {
    /// No side is automatic.
    pub const NONE: Self = Self {
        top: false,
        right: false,
        bottom: false,
        left: false,
    };
    /// Left and right.
    pub const HORIZONTAL: Self = Self {
        top: false,
        right: true,
        bottom: false,
        left: true,
    };
    /// Top and bottom.
    pub const VERTICAL: Self = Self {
        top: true,
        right: false,
        bottom: true,
        left: false,
    };
    /// Every side is automatic.
    pub const ALL: Self = Self {
        top: true,
        right: true,
        bottom: true,
        left: true,
    };
}

/// A length in logical pixels for each side of a box, as `margin`,
/// `padding_sides` and `border_sides` take.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges {
    /// The length on the top side, in logical pixels.
    pub top: f32,
    /// The length on the right side, in logical pixels.
    pub right: f32,
    /// The length on the bottom side, in logical pixels.
    pub bottom: f32,
    /// The length on the left side, in logical pixels.
    pub left: f32,
}

impl Edges {
    /// Zero on every side.
    pub const ZERO: Self = Self::all(0.0);

    /// The same on every side.
    pub const fn all(value: f32) -> Self {
        Self {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }

    /// `horizontal` on the left and right, `vertical` on the top and bottom.
    pub const fn xy(horizontal: f32, vertical: f32) -> Self {
        Self {
            top: vertical,
            right: horizontal,
            bottom: vertical,
            left: horizontal,
        }
    }

    /// In the order CSS gives them: top, right, bottom, left.
    pub const fn new(top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }
}

/// A rule drawn on a line of text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextDecoration {
    /// No rule. The default.
    #[default]
    None,
    /// Under the text.
    Underline,
    /// Through the middle of the text.
    LineThrough,
}

/// What a line of text that is wider than its box shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextOverflow {
    /// Cut at the edge of the box.
    #[default]
    Clip,
    /// Ended with an ellipsis, `…`, where the next character would not fit.
    Ellipsis,
}

/// The outline a node draws while it has keyboard focus. It is a stroked
/// rounded rectangle that follows the node's radius and lies inside the
/// node's box, so it is painted and repainted with the node. It is drawn over
/// the node's content and children; on a custom widget a line one pixel wide
/// in the theme's `window` colour runs along its inner edge.
///
/// By default a node shows it after keyboard navigation and not after a
/// click, as a browser does, except in widgets that take typed text, which
/// always show it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FocusRing {
    /// Stroke width in logical pixels. Zero or less draws no ring.
    pub width: f32,
    /// The ring's colour; `None` takes the theme's `focus` colour.
    pub color: Option<Color>,
    /// How far the ring sits in from the inside of the node's border, or from
    /// the node's edge when it has none, in logical pixels. A negative inset is
    /// taken as 0.
    pub inset: f32,
}

impl FocusRing {
    /// No ring at all.
    pub const NONE: Self = Self {
        width: 0.0,
        color: None,
        inset: 0.0,
    };

    /// The theme's colour, `width` thick, with no inset.
    pub const fn new(width: f32) -> Self {
        Self {
            width,
            color: None,
            inset: 0.0,
        }
    }

    /// Sets the ring's colour instead of the theme's `focus` colour.
    pub const fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    /// Sets how far the ring sits in from the inside of the node's border, in
    /// logical pixels; see [`FocusRing::inset`](field@FocusRing::inset).
    pub const fn inset(mut self, inset: f32) -> Self {
        self.inset = inset;
        self
    }
}

macro_rules! setter {
    ($name:ident, $field:ident, $type:ty, $doc:literal $(,)?) => {
        #[doc = $doc]
        pub fn $name(mut self, value: $type) -> Self {
            self.$field = value;
            self
        }
    };
    ($name:ident, $field:ident, $type:ty, some, $doc:literal $(,)?) => {
        #[doc = $doc]
        pub fn $name(mut self, value: $type) -> Self {
            self.$field = Some(value);
            self
        }
    };
    ($name:ident, $field:ident, $type:ty, boxed, $doc:literal $(,)?) => {
        #[doc = $doc]
        pub fn $name(mut self, value: $type) -> Self {
            self.$field = Some(Box::new(value));
            self
        }
    };
}

/// A ramp of colours filling a node. `from` and `to` are in the node's own
/// units, where (0, 0) is its top left corner and (1, 1) its bottom right.
#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    /// Where the ramp starts, in the node's own units: (0, 0) is its top left
    /// corner and (1, 1) its bottom right. For a radial gradient, the centre.
    pub from: (f32, f32),
    /// Where the ramp ends, in the node's own units. For a radial gradient, a
    /// point on the outer edge of the ramp.
    pub to: (f32, f32),
    /// At least two; fewer draws nothing. A renderer keeps the first eight.
    pub stops: Vec<glassmere_scene::GradientStop>,
    /// A ramp outward from `from` rather than along the line to `to`.
    pub radial: bool,
}

impl Gradient {
    /// Top to bottom.
    pub fn down(from: Color, to: Color) -> Self {
        Self::linear((0.0, 0.0), (0.0, 1.0), from, to)
    }

    /// A linear ramp from `start` at the point `from` to `end` at the point
    /// `to`, both in the node's own units (0 to 1 across the box).
    pub fn linear(from: (f32, f32), to: (f32, f32), start: Color, end: Color) -> Self {
        Self {
            from,
            to,
            stops: vec![
                glassmere_scene::GradientStop {
                    at: 0.0,
                    color: start,
                },
                glassmere_scene::GradientStop {
                    at: 1.0,
                    color: end,
                },
            ],
            radial: false,
        }
    }

    /// Outward from the middle to the edge.
    pub fn radial(centre: Color, edge: Color) -> Self {
        Self {
            radial: true,
            ..Self::linear((0.5, 0.5), (1.0, 0.5), centre, edge)
        }
    }

    /// Replaces the colour stops, each with a position from 0 (the start of the
    /// ramp) to 1 (its end).
    pub fn stops(mut self, stops: Vec<glassmere_scene::GradientStop>) -> Self {
        self.stops = stops;
        self
    }
}

/// A blurred rounded rectangle behind a node, or inside its edges.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    /// The colour of the shadow, with its own alpha.
    pub color: Color,
    /// Standard deviation of the blur, in logical pixels.
    pub blur: f32,
    /// Grows the rectangle before blurring it.
    pub spread: f32,
    /// How far the shadow is moved from the node, `(x, y)` in logical pixels.
    /// Positive `y` is down.
    pub offset: (f32, f32),
    /// Draws the shadow inside the node's edges instead of behind it. `spread`
    /// and `offset` are meant for a shadow behind the node: the CPU and GPU
    /// renderers do not treat them alike on an inset one.
    pub inset: bool,
}

impl Shadow {
    /// A shadow of `color` blurred by `blur`, directly behind the node: no
    /// offset, no spread.
    pub fn new(color: Color, blur: f32) -> Self {
        Self {
            color,
            blur,
            spread: 0.0,
            offset: (0.0, 0.0),
            inset: false,
        }
    }

    /// The usual lift: down a little, blurred, behind the node.
    pub fn lift(color: Color, blur: f32, down: f32) -> Self {
        Self {
            offset: (0.0, down),
            ..Self::new(color, blur)
        }
    }

    /// Sets how much the rectangle grows (negative: shrinks) before it is
    /// blurred, in logical pixels.
    pub fn spread(mut self, spread: f32) -> Self {
        self.spread = spread;
        self
    }

    /// Draws the shadow inside the node's edges instead of behind it.
    pub fn inset(mut self) -> Self {
        self.inset = true;
        self
    }
}

impl Style {
    /// Forces the direction paragraphs inside start in.
    pub fn base_direction(mut self, direction: Direction) -> Self {
        self.base_direction = Some(direction);
        self
    }

    /// Sets a ramp of colours painted over the `background` and under the
    /// background image.
    pub fn gradient(mut self, gradient: Gradient) -> Self {
        self.gradient = Some(Box::new(gradient));
        self
    }

    /// Sets a shadow behind the node, or inside its edges for an inset one; see
    /// [`Shadow`].
    pub fn shadow(mut self, shadow: Shadow) -> Self {
        self.shadow = Some(Box::new(shadow));
        self
    }

    /// A container that lays its children out as `display: flex` does in CSS,
    /// for someone who knows how that behaves: no gap between children
    /// (`gap` 0, where the default is 12), children that shrink when they do
    /// not fit (`shrink` 1, where the default lets them overflow), and
    /// children that stretch across the other axis (`align_items` stretch,
    /// where the default keeps their own size). Everything else is the default,
    /// and is set with the same methods:
    /// `Style::web().width(Length::Px(200.0)).padding(8.0)`.
    ///
    /// The `shrink` is the container's own, as a child of a flex container
    /// has `flex-shrink: 1` in CSS: give it to each child that should give way
    /// (`child.shrink(1.0)`), or build the children from `Style::web()` too.
    pub fn web() -> Self {
        Self {
            gap: 0.0,
            shrink: 1.0,
            align_items: Align::Stretch,
            ..Self::default()
        }
    }

    /// Padding 12 and radius 8, in logical pixels: the style `Ui::button` gives
    /// a button by default. Its colours come from the theme.
    pub fn button() -> Self {
        Self {
            padding: 12.0,
            radius: 8.0,
            ..Self::default()
        }
    }

    setter!(
        width,
        width,
        Length,
        "Sets the width: logical pixels, a fraction of the parent's width (see `Length::Percent`), or `Auto`.",
    );
    setter!(
        height,
        height,
        Length,
        "Sets the height: logical pixels, a fraction of the parent's height (see `Length::Percent`), or `Auto`.",
    );
    setter!(
        min_width,
        min_width,
        Length,
        "Sets the smallest width the node may take. `Auto` sets no minimum.",
    );
    setter!(
        max_width,
        max_width,
        Length,
        "Sets the largest width the node may take. `Auto` sets no limit.",
    );
    setter!(
        min_height,
        min_height,
        Length,
        "Sets the smallest height the node may take. `Auto` sets no minimum.",
    );
    setter!(
        max_height,
        max_height,
        Length,
        "Sets the largest height the node may take. `Auto` sets no limit.",
    );
    setter!(
        aspect_ratio,
        aspect_ratio,
        f32,
        some,
        "Sets the ratio of width to height. With only one of the two sizes set, the other follows from it. A value that is not finite and positive is ignored.",
    );
    setter!(
        background_image,
        background_image,
        crate::BackgroundImage,
        boxed,
        "Sets an image painted over the background colour and under the content; see [`BackgroundImage`](crate::BackgroundImage)."
    );
    setter!(
        padding,
        padding,
        f32,
        "Sets the padding on all four sides, in logical pixels."
    );
    setter!(
        padding_sides,
        padding_sides,
        Edges,
        some,
        "Sets the padding per side, in logical pixels, for a node that holds other nodes; a label, button, field, scroll view or list ignores it and keeps `padding`.",
    );
    /// The same margin on every side.
    pub fn margin(mut self, margin: f32) -> Self {
        self.margin = Edges::all(margin);
        self
    }
    /// An automatic margin on these sides, which take the room left over.
    pub fn margin_auto_edges(mut self, edges: AutoEdges) -> Self {
        self.margin_auto = edges;
        self
    }
    /// An automatic margin on the left: in a row, the child goes to the end.
    pub fn margin_left_auto(mut self) -> Self {
        self.margin_auto.left = true;
        self
    }
    /// An automatic margin on the right: in a row, what follows goes to the end.
    pub fn margin_right_auto(mut self) -> Self {
        self.margin_auto.right = true;
        self
    }
    /// An automatic margin on the top.
    pub fn margin_top_auto(mut self) -> Self {
        self.margin_auto.top = true;
        self
    }
    /// An automatic margin on the bottom.
    pub fn margin_bottom_auto(mut self) -> Self {
        self.margin_auto.bottom = true;
        self
    }
    /// Automatic margins left and right, as `margin: 0 auto`: the child is
    /// centred across a column, and in a row it takes the room left over.
    pub fn margin_x_auto(mut self) -> Self {
        self.margin_auto.left = true;
        self.margin_auto.right = true;
        self
    }
    /// Automatic margins on top and bottom: the child is centred across a row.
    pub fn margin_y_auto(mut self) -> Self {
        self.margin_auto.top = true;
        self.margin_auto.bottom = true;
        self
    }
    /// A margin per side.
    pub fn margin_edges(mut self, margin: Edges) -> Self {
        self.margin = margin;
        self
    }
    /// The border's width, in logical pixels; its colour is `border_color`.
    pub fn border(mut self, width: f32) -> Self {
        self.border = width;
        self
    }
    setter!(
        border_color,
        border_color,
        Color,
        some,
        "Sets the border's colour. Without one the border is drawn in the theme's `track` colour.",
    );
    setter!(
        border_sides,
        border_sides,
        Edges,
        some,
        "Sets the border's width per side, in logical pixels, for a node that holds other nodes; a side of 0 draws nothing.",
    );

    /// How far the content starts inside the box: `padding` and `border`,
    /// which both take room. A negative `padding` or `border` counts as 0. It
    /// does not see `padding_sides` or `border_sides`.
    pub fn inset(&self) -> f32 {
        self.padding.max(0.0) + self.border.max(0.0)
    }
    /// Sets the gap between rows and between columns. It replaces any
    /// [`row_gap`](Self::row_gap) or [`column_gap`](Self::column_gap) set
    /// before it, so set it first and override one axis after:
    /// `.gap(8.0).row_gap(4.0)`.
    pub fn gap(mut self, value: f32) -> Self {
        self.gap = value;
        self.row_gap = None;
        self.column_gap = None;
        self
    }
    setter!(
        row_gap,
        row_gap,
        f32,
        some,
        "Sets the room between rows, in logical pixels, in place of `gap`.",
    );
    setter!(
        column_gap,
        column_gap,
        f32,
        some,
        "Sets the room between columns, in logical pixels, in place of `gap`.",
    );
    setter!(
        grow,
        grow,
        f32,
        "Sets the flex grow factor: the share of the room left along the main axis that the node takes, relative to its siblings' factors. 0 takes none.",
    );
    setter!(
        wrap_items,
        wrap_items,
        bool,
        "Starts a new line when the next child does not fit along the main axis, as `flex-wrap: wrap` does.",
    );
    setter!(
        reverse,
        reverse,
        bool,
        "Lays the children out from the end of the main axis, as `row-reverse` and `column-reverse` do. The focus order is unchanged.",
    );
    setter!(
        basis,
        basis,
        Length,
        "Sets the size along the main axis that `grow` and `shrink` start from; it wins over `width` (`height` in a column).",
    );
    /// `flex: factor` as CSS has it: grows by `factor`, shrinks, and starts
    /// from a basis of 0, so that children sharing a row each take a share of
    /// the whole space by their factor, whatever is in them.
    pub fn flex(mut self, factor: f32) -> Self {
        self.grow = factor;
        self.shrink = 1.0;
        self.basis = Length::Px(0.0);
        self
    }
    setter!(
        shrink,
        shrink,
        f32,
        "Sets the flex shrink factor: how much the node gives way when children do not fit along the main axis, in proportion to its factor and its size, as in CSS. 0, the default, never shrinks.",
    );
    setter!(
        radius,
        radius,
        f32,
        "Sets the corner radius, in logical pixels."
    );
    setter!(
        align_items,
        align_items,
        Align,
        "Sets how children are placed across the cross axis."
    );
    setter!(
        justify_content,
        justify_content,
        Justify,
        "Sets how children are distributed along the main axis.",
    );
    setter!(
        align_content,
        align_content,
        Justify,
        some,
        "Sets how the lines of a wrapping container share the room left across it.",
    );
    setter!(
        align_self,
        align_self,
        Align,
        some,
        "Sets this node's own cross-axis placement, overriding the parent's `align_items`.",
    );
    setter!(
        justify_self,
        justify_self,
        Align,
        some,
        "Sets this node's alignment along the inline (horizontal) axis inside its grid cell, where `Start` is the side the reading direction starts from. Grid items only.",
    );
    setter!(
        columns,
        columns,
        Vec<Track>,
        "Sets the explicit column tracks of a grid."
    );
    setter!(
        rows,
        rows,
        Vec<Track>,
        "Sets the explicit row tracks of a grid."
    );
    setter!(
        auto_columns,
        auto_columns,
        Vec<Track>,
        "Sets the sizes of columns the grid creates for items beyond its explicit ones.",
    );
    setter!(
        auto_rows,
        auto_rows,
        Vec<Track>,
        "Sets the sizes of rows the grid creates for items beyond its explicit ones.",
    );
    setter!(
        auto_flow,
        auto_flow,
        AutoFlow,
        "Sets how a grid places children that have no `area`."
    );
    /// Declares the named areas of a grid, one string per row.
    pub fn areas<I>(mut self, rows: I) -> Self
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        self.areas = rows.into_iter().map(Into::into).collect();
        self
    }
    setter!(
        area,
        area,
        GridArea,
        some,
        "Places a grid item explicitly, by lines and spans, instead of by auto-flow.",
    );
    setter!(
        area_name,
        area_name,
        String,
        some,
        "Places a grid item in the named area of its parent's `areas`, which wins over `area`.",
    );
    setter!(
        wrap,
        wrap,
        TextWrap,
        "Sets whether text wraps at the width of its box (`Word`) or breaks only at line breaks in the text (`None`)."
    );
    setter!(
        text_decoration,
        text_decoration,
        TextDecoration,
        "Sets an underline or a line through the middle for a single line of text that does not wrap.",
    );
    setter!(
        text_overflow,
        text_overflow,
        TextOverflow,
        "Sets what a single line of text wider than its box shows of the rest: it is cut, or ended with an ellipsis.",
    );
    setter!(
        opacity,
        opacity,
        f32,
        "Sets the opacity of the node and everything in it, from 0.0 (invisible) to 1.0.",
    );
    setter!(
        transform,
        transform,
        Transform,
        "Sets a visual-only transform about the node's centre; layout and hit testing do not change.",
    );
    setter!(
        transition,
        transition,
        Transition,
        boxed,
        "Sets the transition that eases changes of the node's background, foreground, radius, opacity and transform.",
    );
    setter!(
        layout_transition,
        layout_transition,
        Transition,
        boxed,
        "Sets the transition that eases the node from its previous position and size when layout moves or resizes it.",
    );
    setter!(
        enter,
        enter,
        Effect,
        boxed,
        "Sets the effect played when the node first appears."
    );
    setter!(
        exit,
        exit,
        Effect,
        boxed,
        "Sets the effect played after the node is removed."
    );
    setter!(
        animation,
        animation,
        Animation,
        boxed,
        "Sets a keyframe animation that starts when the node appears.",
    );
    setter!(
        direction,
        direction,
        Direction,
        some,
        "Sets the reading direction of the node and what is inside it.",
    );
    setter!(
        blocks_pointer,
        blocks_pointer,
        bool,
        "Sets whether the node takes the pointer wherever it is, so that clicks and hovers do not reach what lies under it.",
    );
    /// See [`Style::offset_end`].
    pub fn offset_end(mut self, right: f32, bottom: f32) -> Self {
        self.offset_end = Some((right, bottom));
        self
    }
    setter!(
        z_index,
        z_index,
        i32,
        "Sets where the node stands among overlapping siblings: higher values are painted later and hit first. 0 by default.",
    );

    /// Takes the node out of flow and places its top-left corner `x` and `y`
    /// logical pixels from the parent's top-left corner.
    pub fn offset(mut self, x: f32, y: f32) -> Self {
        self.offset = Some((x, y));
        self
    }
    /// Draws this node's focus ring as `ring` says instead of the theme's.
    pub fn focus_ring(mut self, ring: FocusRing) -> Self {
        self.focus_ring = Some(ring);
        self
    }
    /// Draws no focus ring on this node: it sets `focus_ring` to
    /// [`FocusRing::NONE`].
    pub fn no_focus_ring(mut self) -> Self {
        self.focus_ring = Some(FocusRing::NONE);
        self
    }
    /// Takes the node out of the focus order and stops a click from
    /// focusing it, when `focusable` is false.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }
    /// The pointer shown over this node, and over what is inside it that
    /// sets no cursor of its own.
    pub fn cursor(mut self, cursor: Cursor) -> Self {
        self.cursor = Some(cursor);
        self
    }
    setter!(
        background,
        background,
        Color,
        some,
        "Sets the background colour."
    );
    setter!(
        foreground,
        foreground,
        Color,
        some,
        "Sets the text colour, inherited by what is inside.",
    );
    setter!(
        font_size,
        font_size,
        f32,
        some,
        "Sets the text size in logical pixels, inherited by what is inside.",
    );
    setter!(
        font_family,
        font_family,
        FontFamily,
        some,
        "Sets the font family, inherited by what is inside.",
    );
    setter!(
        font_weight,
        font_weight,
        u16,
        some,
        "Sets the font weight on the usual 100 to 900 scale (400 regular, 700 bold), inherited by what is inside.",
    );
    setter!(
        italic,
        italic,
        bool,
        some,
        "Sets whether text is italic, inherited by what is inside.",
    );
    setter!(
        text_align,
        text_align,
        TextAlign,
        some,
        "Sets where lines of text sit between the edges of the box, inherited by what is inside.",
    );
    setter!(
        hidden,
        hidden,
        bool,
        "Hides the node and its subtree without changing the layout: nothing is drawn, hit or focused.",
    );
    setter!(
        unclipped,
        unclipped,
        bool,
        "Lets what is inside be drawn and hit past the edge of the box.",
    );
    setter!(
        line_height,
        line_height,
        f32,
        some,
        "Sets the height of a line of text as a multiple of the font size, inherited by what is inside.",
    );
    setter!(
        letter_spacing,
        letter_spacing,
        f32,
        some,
        "Sets extra advance after every character in logical pixels, inherited by what is inside; negative tightens.",
    );

    fn state(mut self, apply: impl FnOnce(&mut StateStyles)) -> Self {
        apply(self.states.get_or_insert_with(Default::default));
        self
    }
    /// Sets what changes while the pointer is over the node, if it is enabled.
    /// It repaints and does not lay out again. A plain container is never
    /// hovered; see [`StateStyles::hover`].
    pub fn on_hover(self, paint: Paint) -> Self {
        self.state(|states| states.hover = paint)
    }
    /// Sets what changes while the node is held down by the pointer, a touch or
    /// the keyboard, if it is enabled. It repaints and does not lay out again.
    pub fn on_pressed(self, paint: Paint) -> Self {
        self.state(|states| states.pressed = paint)
    }
    /// Sets what changes while the node has focus. It repaints and does not
    /// lay out again.
    pub fn on_focused(self, paint: Paint) -> Self {
        self.state(|states| states.focused = paint)
    }
    /// Sets what changes while the node is disabled. It repaints and does not
    /// lay out again.
    pub fn on_disabled(self, paint: Paint) -> Self {
        self.state(|states| states.disabled = paint)
    }

    /// Fills unset text properties from the parent's resolved values.
    pub fn resolve_text(&self, inherited: &ResolvedText) -> ResolvedText {
        ResolvedText {
            foreground: self.foreground.unwrap_or(inherited.foreground),
            font_size: self.font_size.unwrap_or(inherited.font_size),
            font_family: self
                .font_family
                .clone()
                .unwrap_or_else(|| inherited.font_family.clone()),
            font_weight: self.font_weight.unwrap_or(inherited.font_weight),
            italic: self.italic.unwrap_or(inherited.italic),
            align: self.text_align.unwrap_or(inherited.align),
            line_height: self.line_height.unwrap_or(inherited.line_height),
            letter_spacing: self.letter_spacing.unwrap_or(inherited.letter_spacing),
            direction: self.direction.unwrap_or(inherited.direction),
            base_direction: self.base_direction.or(inherited.base_direction),
        }
    }

    pub(crate) fn layout(&self, flow: Flow) -> taffy::Style {
        use taffy::prelude::*;
        use taffy::style::{
            AlignContent, GridAutoFlow, GridPlacement, GridTemplateComponent,
            MaxTrackSizingFunction, MinTrackSizingFunction, RepetitionCount, TrackSizingFunction,
        };
        let gap = |value: Option<f32>| LengthPercentage::length(value.unwrap_or(self.gap).max(0.0));
        let dimension = |value| match value {
            Length::Auto => Dimension::auto(),
            Length::Px(value) => Dimension::length(value.max(0.0)),
            Length::Percent(value) => Dimension::percent(value.max(0.0)),
        };
        // Unset minimums stay at zero, so non-shrinking children keep their size;
        // the automatic minimum only matters when shrinking.
        let bound = |value| match value {
            Length::Auto => LengthPercentageAuto::auto(),
            Length::Px(value) => LengthPercentageAuto::length(value.max(0.0)),
            Length::Percent(value) => LengthPercentageAuto::percent(value.max(0.0)),
        };
        let minimum = |value| match value {
            Length::Auto => LengthPercentageAuto::length(0.0),
            other => bound(other),
        };
        let align = |value: Align| match value {
            Align::Start => AlignItems::START,
            Align::Center => AlignItems::CENTER,
            Align::End => AlignItems::END,
            Align::Stretch => AlignItems::STRETCH,
            // Taffy would take a leaf's bottom edge for its baseline; the
            // real one comes from the font, so the rows are lined up after
            // layout instead. See `Context::align_baselines`.
            Align::Baseline => AlignItems::FLEX_START,
        };
        // Relative to the main axis, as `flex-start` and `flex-end` are: the
        // same as the writing mode's start and end everywhere but in a
        // reversed row or column, where the start of the main axis is the end.
        let justify = |value: Justify| match value {
            Justify::Start => AlignContent::FLEX_START,
            Justify::Center => AlignContent::CENTER,
            Justify::End => AlignContent::FLEX_END,
            Justify::Stretch => AlignContent::STRETCH,
            Justify::SpaceBetween => AlignContent::SPACE_BETWEEN,
            Justify::SpaceAround => AlignContent::SPACE_AROUND,
            Justify::SpaceEvenly => AlignContent::SPACE_EVENLY,
        };
        let min_track = |size: TrackSize| -> MinTrackSizingFunction {
            match size {
                TrackSize::Px(value) => length(value.max(0.0)),
                TrackSize::Percent(value) => percent(value.max(0.0)),
                TrackSize::Fr(_) | TrackSize::Auto => auto(),
            }
        };
        let max_track = |size: TrackSize| -> MaxTrackSizingFunction {
            match size {
                TrackSize::Px(value) => length(value.max(0.0)),
                TrackSize::Percent(value) => percent(value.max(0.0)),
                TrackSize::Fr(value) => fr(value.max(0.0)),
                TrackSize::Auto => auto(),
            }
        };
        let sizing = |track: &Track| -> TrackSizingFunction {
            match track {
                Track::Px(value) => minmax(
                    min_track(TrackSize::Px(*value)),
                    max_track(TrackSize::Px(*value)),
                ),
                Track::Percent(value) => minmax(
                    min_track(TrackSize::Percent(*value)),
                    max_track(TrackSize::Percent(*value)),
                ),
                Track::Fr(value) => minmax(auto(), max_track(TrackSize::Fr(*value))),
                Track::Auto => minmax(auto(), auto()),
                Track::MinMax(min, max) => minmax(min_track(*min), max_track(*max)),
                // Nested repeats are not part of the contract; treat as auto.
                Track::Repeat(..) | Track::AutoFill(_) | Track::AutoFit(_) => {
                    minmax(auto(), auto())
                }
            }
        };
        let template = |tracks: &[Track]| -> Vec<GridTemplateComponent<String>> {
            tracks
                .iter()
                .map(|track| match track {
                    Track::Repeat(count, inner) => repeat(
                        RepetitionCount::Count((*count).max(1)),
                        inner.iter().map(sizing).collect(),
                    ),
                    Track::AutoFill(inner) => repeat(
                        RepetitionCount::AutoFill,
                        inner.iter().map(sizing).collect(),
                    ),
                    Track::AutoFit(inner) => {
                        repeat(RepetitionCount::AutoFit, inner.iter().map(sizing).collect())
                    }
                    other => GridTemplateComponent::Single(sizing(other)),
                })
                .collect()
        };
        let placement = |start: u16, count: u16| Line::<GridPlacement> {
            start: if start == 0 {
                GridPlacement::Auto
            } else {
                line(i16::try_from(start).unwrap_or(i16::MAX))
            },
            end: span(count.max(1)),
        };
        // A name alone resolves to the `-start` and `-end` lines of its area.
        let named = |name: &str| Line::<GridPlacement> {
            start: GridPlacement::NamedLine(name.to_owned(), 0),
            end: GridPlacement::NamedLine(name.to_owned(), 0),
        };
        taffy::Style {
            display: match flow {
                Flow::Grid => Display::Grid,
                Flow::Row | Flow::Column => Display::Flex,
            },
            size: Size {
                width: dimension(bounded(self.width, self.min_width, self.max_width)),
                height: dimension(bounded(self.height, self.min_height, self.max_height)),
            },
            min_size: Size {
                width: minimum(self.min_width),
                height: minimum(self.min_height),
            },
            max_size: Size {
                width: bound(self.max_width),
                height: bound(self.max_height),
            },
            aspect_ratio: self
                .aspect_ratio
                .filter(|ratio| ratio.is_finite() && *ratio > 0.0),
            padding: if self.padding_sides.is_some() || self.border_sides.is_some() {
                let padding = self.padding_sides.unwrap_or(Edges::all(self.padding));
                let border = self.border_sides.unwrap_or(Edges::all(self.border));
                let side = |padding: f32, border: f32| {
                    LengthPercentage::length(padding.max(0.0) + border.max(0.0))
                };
                Rect {
                    left: side(padding.left, border.left),
                    right: side(padding.right, border.right),
                    top: side(padding.top, border.top),
                    bottom: side(padding.bottom, border.bottom),
                }
            } else {
                Rect::length(self.inset())
            },
            margin: {
                let side = |length: f32, auto: bool| {
                    if auto {
                        LengthPercentageAuto::auto()
                    } else {
                        LengthPercentageAuto::length(length)
                    }
                };
                Rect {
                    left: side(self.margin.left, self.margin_auto.left),
                    right: side(self.margin.right, self.margin_auto.right),
                    top: side(self.margin.top, self.margin_auto.top),
                    bottom: side(self.margin.bottom, self.margin_auto.bottom),
                }
            },
            gap: Size {
                width: gap(self.column_gap),
                height: gap(self.row_gap),
            },
            flex_direction: match (flow == Flow::Row, self.reverse) {
                (true, false) => FlexDirection::Row,
                (true, true) => FlexDirection::RowReverse,
                (false, false) => FlexDirection::Column,
                (false, true) => FlexDirection::ColumnReverse,
            },
            align_items: align(self.align_items),
            // `Start` keeps the engine's normal behavior, which lets grid tracks fill.
            justify_content: if self.justify_content != Justify::Start {
                justify(self.justify_content)
            } else {
                AlignContent::NORMAL
            },
            align_content: self
                .align_content
                .map(justify)
                .unwrap_or(AlignContent::NORMAL),
            align_self: self.align_self.map(align),
            justify_self: self.justify_self.map(align),
            flex_wrap: if self.wrap_items {
                FlexWrap::Wrap
            } else {
                FlexWrap::NoWrap
            },
            flex_grow: self.grow.max(0.0),
            flex_basis: dimension(self.basis),
            flex_shrink: self.shrink.max(0.0),
            grid_template_columns: template(&self.columns),
            grid_template_rows: template(&self.rows),
            grid_auto_columns: self.auto_columns.iter().map(sizing).collect(),
            grid_auto_rows: self.auto_rows.iter().map(sizing).collect(),
            grid_auto_flow: match self.auto_flow {
                AutoFlow::Row => GridAutoFlow::Row,
                AutoFlow::Column => GridAutoFlow::Column,
                AutoFlow::RowDense => GridAutoFlow::RowDense,
                AutoFlow::ColumnDense => GridAutoFlow::ColumnDense,
            },
            grid_template_areas: template_areas(&self.areas)
                .ok()
                .filter(|template| template.row_count > 0),
            grid_column: match (&self.area_name, self.area) {
                (Some(name), _) => named(name),
                (None, Some(area)) => placement(area.column, area.column_span),
                (None, None) => Default::default(),
            },
            grid_row: match (&self.area_name, self.area) {
                (Some(name), _) => named(name),
                (None, Some(area)) => placement(area.row, area.row_span),
                (None, None) => Default::default(),
            },
            position: if self.offset.is_some() || self.offset_end.is_some() {
                Position::Absolute
            } else {
                Position::Relative
            },
            inset: {
                let (left, top) = self
                    .offset
                    .map_or((None, None), |(x, y)| (Some(x), Some(y)));
                let (right, bottom) = self
                    .offset_end
                    .map_or((None, None), |(x, y)| (Some(x), Some(y)));
                let side = |value: Option<f32>| {
                    value.map_or_else(LengthPercentageAuto::auto, LengthPercentageAuto::length)
                };
                Rect {
                    left: side(left),
                    top: side(top),
                    right: side(right),
                    bottom: side(bottom),
                }
            },
            ..taffy::Style::default()
        }
    }
}

/// An explicit pixel size held to its own minimum and maximum, as CSS holds
/// `width: 400px; max-width: 100px` to 100. The layout engine sizes a
/// container from its children's sizes before it applies their limits, so
/// a parent of such a child would otherwise be as large as the size that was
/// asked for and not the size the child ends up. Anything that is not a pixel
/// size against pixel limits is left to the engine.
fn bounded(size: Length, min: Length, max: Length) -> Length {
    let Length::Px(mut value) = size else {
        return size;
    };
    if let Length::Px(max) = max {
        value = value.min(max);
    }
    if let Length::Px(min) = min {
        // A minimum above the maximum wins, as in CSS.
        value = value.max(min);
    }
    Length::Px(value)
}

/// Concrete text properties after inheritance; what measurement and paint use.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct ResolvedText {
    /// The text colour.
    pub foreground: Color,
    /// The text size in logical pixels.
    pub font_size: f32,
    /// The font family.
    pub font_family: FontFamily,
    /// The font weight on the usual 100 to 900 scale; 400 is regular, 700 bold.
    pub font_weight: u16,
    /// Whether the text is italic.
    pub italic: bool,
    /// Where lines of text sit between the edges of their box; see
    /// `Style::text_align`.
    pub align: TextAlign,
    /// The height of a line as a multiple of the font size.
    pub line_height: f32,
    /// Extra advance after every character in logical pixels; negative
    /// tightens.
    pub letter_spacing: f32,
    /// The reading direction, left to right or right to left.
    pub direction: Direction,
    /// A paragraph direction the application forced.
    pub base_direction: Option<Direction>,
}

impl ResolvedText {
    /// The text properties at the top of the tree: the theme's text colour,
    /// font size and family, regular weight, no italic, aligned to the start, a
    /// line height of 1.4, no letter spacing, left to right and no forced
    /// paragraph direction.
    pub fn from_theme(theme: &Theme) -> Self {
        Self {
            foreground: theme.text,
            font_size: theme.font_size,
            font_family: theme.font_family.clone(),
            font_weight: 400,
            italic: false,
            align: TextAlign::Start,
            line_height: 1.4,
            letter_spacing: 0.0,
            direction: Direction::Ltr,
            base_direction: None,
        }
    }

    /// Whether the reading direction is right to left.
    pub fn rtl(&self) -> bool {
        self.direction == Direction::Rtl
    }

    /// The direction a paragraph reads in: the forced one, else the node's.
    pub(crate) fn paragraph_rtl(&self) -> bool {
        self.base_direction
            .map_or_else(|| self.rtl(), |base| base == Direction::Rtl)
    }

    /// The text style for shaping a run with these properties, wrapped as
    /// `wrap` says.
    pub fn text_style(&self, wrap: TextWrap) -> TextStyle {
        TextStyle {
            font_size: self.font_size,
            family: self.font_family.clone(),
            weight: self.font_weight,
            italic: self.italic,
            align: self.align,
            line_height: self.line_height,
            letter_spacing: self.letter_spacing,
            wrap,
            rtl: self.rtl(),
            base: self.base_direction.map(|base| base == Direction::Rtl),
        }
    }
}
