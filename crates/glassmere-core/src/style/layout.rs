//! The layout values a `Style` takes: lengths, alignment, grid tracks and
//! areas, flow and direction.

use super::*;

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
    #[must_use]
    pub fn repeat(count: u16, tracks: Vec<Track>) -> Self {
        Self::Repeat(count, tracks)
    }
    /// A [`Track::AutoFill`] of `tracks`.
    #[must_use]
    pub fn auto_fill(tracks: Vec<Track>) -> Self {
        Self::AutoFill(tracks)
    }
    /// A [`Track::AutoFit`] of `tracks`.
    #[must_use]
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
    #[must_use]
    pub fn cell(column: u16, row: u16) -> Self {
        Self {
            column,
            row,
            column_span: 1,
            row_span: 1,
        }
    }
    /// Placed by auto-flow, covering the given number of tracks.
    #[must_use]
    pub fn auto_span(column_span: u16, row_span: u16) -> Self {
        Self::span(0, 0, column_span, row_span)
    }
    /// An item starting at line `column` and `row` (1-based; 0 leaves that axis
    /// to auto-flow) and covering `column_span` columns and `row_span` rows.
    #[must_use]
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
