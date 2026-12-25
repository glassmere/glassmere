//! How a `Style` becomes the layout engine's style. Nothing else in `style`
//! names the engine's types.

use super::*;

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
    // Taffy counts lines from one, in `u16`.
    if cells.len().max(columns) >= usize::from(u16::MAX) {
        return Err("`areas` has too many rows or columns".to_owned());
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

/// The largest length or offset layout takes, in logical pixels, and the
/// largest percentage. Larger ones add up to infinity.
pub(super) const MOST_PIXELS: f32 = 1e9;
const MOST_SHARE: f32 = 1e6;
/// The largest weight of a flexible size. Only the proportion of weights
/// counts, so they may be a number of bytes or of nanoseconds.
const MOST_WEIGHT: f32 = 1e15;

/// A number of a style as layout takes it: one that is not finite, as a
/// division by zero gives, counts as not set, and a huge one is held to
/// [`MOST_PIXELS`].
pub(super) trait Finite {
    fn finite(self) -> f32;
}

impl Finite for f32 {
    fn finite(self) -> f32 {
        if self.is_finite() {
            self.clamp(-MOST_PIXELS, MOST_PIXELS)
        } else {
            0.0
        }
    }
}

/// The weight of a flexible size as layout takes it, zero for one that is not
/// finite.
fn weight(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, MOST_WEIGHT)
    } else {
        0.0
    }
}

impl Length {
    /// `Auto` in place of a length that is not finite, and a huge one held.
    fn usable(self) -> Self {
        match self {
            Self::Px(value) | Self::Percent(value) if !value.is_finite() => Self::Auto,
            Self::Px(value) => Self::Px(value.min(MOST_PIXELS)),
            Self::Percent(value) => Self::Percent(value.min(MOST_SHARE)),
            Self::Auto => Self::Auto,
        }
    }
}

impl Style {
    pub(crate) fn layout(&self, flow: Flow) -> taffy::Style {
        use taffy::prelude::*;
        use taffy::style::{AlignContent, GridAutoFlow};
        let gap = |value: Option<f32>| {
            LengthPercentage::length(value.unwrap_or(self.gap).max(0.0).finite())
        };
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
        taffy::Style {
            display: match flow {
                Flow::Grid => Display::Grid,
                Flow::Row | Flow::Column => Display::Flex,
            },
            size: Size {
                width: dimension(bounded(self.width, self.min_width, self.max_width).usable()),
                height: dimension(bounded(self.height, self.min_height, self.max_height).usable()),
            },
            min_size: Size {
                width: minimum(self.min_width.usable()),
                height: minimum(self.min_height.usable()),
            },
            max_size: Size {
                width: bound(self.max_width.usable()),
                height: bound(self.max_height.usable()),
            },
            aspect_ratio: self
                .aspect_ratio
                .filter(|ratio| ratio.is_finite() && *ratio > 0.0)
                .map(|ratio| ratio.clamp(MOST_SHARE.recip(), MOST_SHARE)),
            padding: self.layout_padding(),
            margin: self.layout_margin(),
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
            justify_content: if self.justify_content == Justify::Start {
                AlignContent::NORMAL
            } else {
                justify(self.justify_content)
            },
            align_content: self.align_content.map_or(AlignContent::NORMAL, justify),
            align_self: self.align_self.map(align),
            justify_self: self.justify_self.map(align),
            flex_wrap: if self.wrap_items {
                FlexWrap::Wrap
            } else {
                FlexWrap::NoWrap
            },
            flex_grow: weight(self.grow),
            flex_basis: dimension(self.basis.usable()),
            flex_shrink: weight(self.shrink),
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
                (None, None) => Line::default(),
            },
            grid_row: match (&self.area_name, self.area) {
                (Some(name), _) => named(name),
                (None, Some(area)) => placement(area.row, area.row_span),
                (None, None) => Line::default(),
            },
            position: if self.offset.is_some() || self.offset_end.is_some() {
                Position::Absolute
            } else {
                Position::Relative
            },
            inset: self.layout_inset(),
            ..taffy::Style::default()
        }
    }

    /// The padding and the border, which the engine counts as one.
    fn layout_padding(&self) -> taffy::geometry::Rect<taffy::style::LengthPercentage> {
        use taffy::prelude::*;
        if self.padding_sides.is_some() || self.border_sides.is_some() {
            let padding = self.padding_sides.unwrap_or(Edges::all(self.padding));
            let border = self.border_sides.unwrap_or(Edges::all(self.border));
            let side = |padding: f32, border: f32| {
                LengthPercentage::length(padding.finite().max(0.0) + border.finite().max(0.0))
            };
            Rect {
                left: side(padding.left, border.left),
                right: side(padding.right, border.right),
                top: side(padding.top, border.top),
                bottom: side(padding.bottom, border.bottom),
            }
        } else {
            Rect::length(self.inset())
        }
    }

    /// The margin, `auto` on the sides that are.
    fn layout_margin(&self) -> taffy::geometry::Rect<taffy::style::LengthPercentageAuto> {
        use taffy::prelude::*;
        let side = |length: f32, auto: bool| {
            if auto {
                LengthPercentageAuto::auto()
            } else {
                LengthPercentageAuto::length(length.finite())
            }
        };
        Rect {
            left: side(self.margin.left, self.margin_auto.left),
            right: side(self.margin.right, self.margin_auto.right),
            top: side(self.margin.top, self.margin_auto.top),
            bottom: side(self.margin.bottom, self.margin_auto.bottom),
        }
    }

    /// The offsets of an absolutely placed element.
    fn layout_inset(&self) -> taffy::geometry::Rect<taffy::style::LengthPercentageAuto> {
        use taffy::prelude::*;
        let (left, top) = self
            .offset
            .map_or((None, None), |(x, y)| (Some(x), Some(y)));
        let (right, bottom) = self
            .offset_end
            .map_or((None, None), |(x, y)| (Some(x), Some(y)));
        let side = |value: Option<f32>| {
            value.map_or_else(LengthPercentageAuto::auto, |value| {
                LengthPercentageAuto::length(value.finite())
            })
        };
        Rect {
            left: side(left),
            top: side(top),
            right: side(right),
            bottom: side(bottom),
        }
    }
}

/// A cross-axis alignment, in the engine's form.
fn align(value: Align) -> taffy::style::AlignItems {
    use taffy::style::AlignItems;
    match value {
        Align::Start => AlignItems::START,
        Align::Center => AlignItems::CENTER,
        Align::End => AlignItems::END,
        Align::Stretch => AlignItems::STRETCH,
        // Taffy would take a leaf's bottom edge for its baseline; the
        // real one comes from the font, so the rows are lined up after
        // layout instead. See `Context::align_baselines`.
        Align::Baseline => AlignItems::FLEX_START,
    }
}

/// Relative to the main axis, as `flex-start` and `flex-end` are: the
/// same as the writing mode's start and end everywhere but in a
/// reversed row or column, where the start of the main axis is the end.
fn justify(value: Justify) -> taffy::style::AlignContent {
    use taffy::style::AlignContent;
    match value {
        Justify::Start => AlignContent::FLEX_START,
        Justify::Center => AlignContent::CENTER,
        Justify::End => AlignContent::FLEX_END,
        Justify::Stretch => AlignContent::STRETCH,
        Justify::SpaceBetween => AlignContent::SPACE_BETWEEN,
        Justify::SpaceAround => AlignContent::SPACE_AROUND,
        Justify::SpaceEvenly => AlignContent::SPACE_EVENLY,
    }
}

fn min_track(size: TrackSize) -> taffy::style::MinTrackSizingFunction {
    use taffy::prelude::*;
    match size {
        TrackSize::Px(value) => length(value.finite().max(0.0)),
        TrackSize::Percent(value) => percent(value.finite().clamp(0.0, MOST_SHARE)),
        TrackSize::Fr(_) | TrackSize::Auto => auto(),
    }
}

fn max_track(size: TrackSize) -> taffy::style::MaxTrackSizingFunction {
    use taffy::prelude::*;
    match size {
        TrackSize::Px(value) => length(value.finite().max(0.0)),
        TrackSize::Percent(value) => percent(value.finite().clamp(0.0, MOST_SHARE)),
        TrackSize::Fr(value) => fr(weight(value)),
        TrackSize::Auto => auto(),
    }
}

fn sizing(track: &Track) -> taffy::style::TrackSizingFunction {
    use taffy::prelude::*;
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
        Track::Repeat(..) | Track::AutoFill(_) | Track::AutoFit(_) => minmax(auto(), auto()),
    }
}

fn template(tracks: &[Track]) -> Vec<taffy::style::GridTemplateComponent<String>> {
    use taffy::prelude::*;
    use taffy::style::{GridTemplateComponent, RepetitionCount};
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
}

fn placement(start: u16, count: u16) -> taffy::geometry::Line<taffy::style::GridPlacement> {
    use taffy::prelude::*;
    use taffy::style::GridPlacement;
    Line::<GridPlacement> {
        start: if start == 0 {
            GridPlacement::Auto
        } else {
            line(i16::try_from(start).unwrap_or(i16::MAX))
        },
        end: span(count.max(1)),
    }
}

/// A name alone resolves to the `-start` and `-end` lines of its area.
fn named(name: &str) -> taffy::geometry::Line<taffy::style::GridPlacement> {
    use taffy::style::GridPlacement;
    taffy::geometry::Line::<GridPlacement> {
        start: GridPlacement::NamedLine(name.to_owned(), 0),
        end: GridPlacement::NamedLine(name.to_owned(), 0),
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
