//! The columns of a data grid: the order after a move, which columns a frame
//! declares, and the line of cells the header, filter row and body share.

use super::*;
// Needed where `core` lacks the method (the MSRV); unused where `core` has it.
use crate::Length;
#[cfg(not(feature = "std"))]
#[allow(
    unused_imports,
    reason = "newer compilers have these float methods in `core`; older ones, down to the MSRV, need the trait"
)]
use crate::float::FloatExt as _;
use alloc::vec::Vec;

/// Where a moved column goes in the display order `arranged`: toward the end
/// it lands after `onto`, toward the start before it.
pub(super) fn moved_order(
    arranged: &[usize],
    visible: &[usize],
    moved: usize,
    onto: usize,
) -> Vec<usize> {
    let place = |column| visible.iter().position(|other| *other == column);
    if moved == onto || place(moved).is_none() || place(onto).is_none() {
        return arranged.to_vec();
    }
    let before = if place(moved) < place(onto) {
        place(onto).and_then(|at| visible.get(at + 1).copied())
    } else {
        Some(onto)
    };
    let mut order: Vec<usize> = arranged.iter().copied().filter(|c| *c != moved).collect();
    let at = before
        .and_then(|before| order.iter().position(|other| *other == before))
        .unwrap_or(order.len());
    order.insert(at, moved);
    order
}

/// Which columns a grid declares this frame and where they go: the frozen
/// ones in place, then a window onto the rest with only the columns that show.
pub(super) struct ColumnPlan {
    /// Display position, model column and width.
    frozen: Vec<(usize, usize, f32)>,
    realized: Vec<(usize, usize, f32)>,
    /// Width of the window onto the scrolling columns, and of all of them.
    view: f32,
    scrolling: f32,
    scroll_x: f32,
    /// Where the strip of realized columns sits in the window, from its left edge.
    strip_x: f32,
}

impl ColumnPlan {
    pub(super) fn new(
        visible: &[usize],
        widths: &[f32],
        frozen: usize,
        viewport: f32,
        scroll_x: &mut f32,
        reveal: Option<usize>,
        rtl: bool,
    ) -> Self {
        let columns: Vec<(usize, usize, f32)> = visible
            .iter()
            .zip(widths)
            .enumerate()
            .map(|(position, (column, width))| (position, *column, *width))
            .collect();
        let (frozen, rest) = columns.split_at(frozen.min(columns.len()));
        let frozen_width: f32 = frozen.iter().map(|column| column.2).sum();
        let scrolling: f32 = rest.iter().map(|column| column.2).sum();
        let view = (viewport - frozen_width).clamp(0.0, scrolling);
        // Keep the current cell in view when the cursor moved to it. A column
        // wider than the view shows its leading edge.
        let mut start = 0.0;
        for (_, column, width) in rest {
            if reveal == Some(*column) {
                *scroll_x = scroll_x.max(start + width - view).min(start);
            }
            start += width;
        }
        *scroll_x = if scroll_x.is_finite() {
            scroll_x.clamp(0.0, (scrolling - view).max(0.0))
        } else {
            0.0
        };
        let (mut start, mut first, mut realized) = (0.0, None, Vec::new());
        for column in rest {
            if start + column.2 > *scroll_x && start < *scroll_x + view {
                first.get_or_insert(start);
                realized.push(*column);
            }
            start += column.2;
        }
        let hidden_before = *scroll_x - first.unwrap_or(0.0);
        let realized_width: f32 = realized.iter().map(|column| column.2).sum();
        Self {
            frozen: frozen.to_vec(),
            realized,
            view,
            scrolling,
            scroll_x: *scroll_x,
            // Offsets are physical: in a right-to-left grid the strip hangs
            // from the right edge of the window.
            strip_x: if rtl {
                view - realized_width + hidden_before
            } else {
                -hidden_before
            },
        }
    }

    /// A hash of everything [`spread`] reads to lay a line `height` high, and
    /// of how `align` places the text of each of its columns.
    pub(super) fn line(
        &self,
        height: f32,
        align: impl Fn(usize) -> glassmere_scene::TextAlign,
    ) -> u64 {
        use core::hash::{Hash, Hasher};
        let mut hasher = crate::collections::StableHasher::new();
        for (position, column, width) in self.frozen.iter().chain(&self.realized) {
            (position, column, width.to_bits(), align(*column)).hash(&mut hasher);
        }
        (self.frozen.len(), height.to_bits()).hash(&mut hasher);
        (self.view.to_bits(), self.strip_x.to_bits()).hash(&mut hasher);
        hasher.finish()
    }

    pub(super) fn bar_height(&self) -> f32 {
        if self.scrolling > self.view { 6.0 } else { 0.0 }
    }

    /// The sideways scrollbar under the rows, beside the frozen columns.
    pub(super) fn scrollbar<Msg: 'static>(&self, ui: &mut Ui<'_, Msg>, rtl: bool) {
        if self.bar_height() == 0.0 {
            return;
        }
        let frozen: f32 = self.frozen.iter().map(|column| column.2).sum();
        let thumb = (self.view * self.view / self.scrolling)
            .max(crate::tree::MIN_THUMB)
            .min(self.view);
        let travelled = (self.view - thumb) * self.scroll_x / (self.scrolling - self.view);
        let x = if rtl {
            self.view - thumb - travelled
        } else {
            travelled
        };
        let (color, fill) = {
            let theme = ui.context.theme();
            (theme.scrollbar, theme.surface)
        };
        let line = Style::default()
            .height(Length::Px(self.bar_height()))
            .gap(0.0);
        // Filled like the rows, so that the bar is the grid's last line
        // rather than a thumb adrift under it.
        ui.row_at("$hbar", line.clone().background(fill), |ui| {
            ui.spacer_at("$frozen", line.clone().width(Length::Px(frozen)));
            ui.container_at("$track", line.clone().width(Length::Px(self.view)), |ui| {
                let thumb = Style::default()
                    .offset(x, 1.0)
                    .width(Length::Px(thumb))
                    .height(Length::Px(4.0))
                    .radius(2.0)
                    .background(color);
                ui.container_at("$thumb", thumb, |_| {});
            });
            ui.set_control(Control::GridScrollbar {
                ratio: (self.scrolling - self.view) / (self.view - thumb).max(1.0),
            });
        });
    }
}

/// The style of a line of a grid `height` high.
pub(super) fn line_style(height: f32) -> Style {
    Style::default().height(Length::Px(height)).gap(0.0)
}

/// Declares one cell of a line: at a position, of a column, at a width.
type SpreadCell<'c, Msg> = dyn FnMut(&mut Ui<'_, Msg>, usize, usize, f32) + 'c;

/// One line of a grid: the frozen cells, then the window onto the scrolling
/// ones. The header, the filter row and every body row use it, so they line up.
/// In a `placed` line, whose cells are each one element as wide as its
/// column and as tall as the line, what is inside the line is put where the
/// layout would put it without asking the layout: a jump in a long table
/// makes hundreds of such cells. The line itself stays with the layout, as
/// wide as its cells make it, since a grid that is as wide as its columns
/// has its width from there.
pub(super) fn spread<Msg: 'static>(
    ui: &mut Ui<'_, Msg>,
    key: &str,
    height: f32,
    plan: &ColumnPlan,
    placed: bool,
    cell: &mut SpreadCell<'_, Msg>,
) {
    let line = line_style(height);
    // The box of what was just declared, `width` wide from `x`.
    let place = |ui: &mut Ui<'_, Msg>, x: f32, width: f32| {
        if placed {
            ui.place(glassmere_scene::Rect {
                x,
                y: 0.0,
                width,
                height,
            });
        }
    };
    let mut whole = line.clone();
    if placed {
        let frozen = plan.frozen.iter().fold(0.0, |end, column| end + column.2);
        whole.width = Length::Px(frozen + plan.view);
    }
    // Each sum adds the widths in the order the layout does.
    let mut end = 0.0;
    ui.row_at(ui.context.name(key), whole, |ui| {
        for &(position, column, width) in &plan.frozen {
            cell(ui, position, column, width);
            place(ui, end, width);
            end += width;
        }
        ui.container_at(
            ui.context.name("$scrolling"),
            line.clone().width(Length::Px(plan.view)),
            |ui| {
                let mut end = 0.0;
                ui.row_at(
                    ui.context.name("$strip"),
                    line.clone().offset(plan.strip_x, 0.0),
                    |ui| {
                        for &(position, column, width) in &plan.realized {
                            cell(ui, position, column, width);
                            place(ui, end, width);
                            end += width;
                        }
                    },
                );
                place(ui, 0.0 + plan.strip_x, end);
            },
        );
        place(ui, end, plan.view);
    });
}
