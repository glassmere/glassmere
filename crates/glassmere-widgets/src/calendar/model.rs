//! The months a calendar shows and where its keys take the cursor.

use super::CalendarLook;
use glassmere_core::{Date, DateRange, Key, Weekday};

/// Where a calendar starts when it has no selection, today or minimum.
const FALLBACK: Date = Date {
    year: 2000,
    month: 1,
    day: 1,
};

/// The weeks a month view always has, so that it keeps its height.
pub(crate) const WEEKS: usize = 6;

/// What a day shows of a range being picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    /// Not in the range.
    None,
    /// The first day of a range of more than one day, or the day an
    /// unfinished range starts at.
    Start,
    /// The last day of a range of more than one day.
    End,
    /// The only day of a range of one day.
    Only,
    /// A day between the ends.
    Between,
}

/// The months a calendar shows, side by side, as it is declared and as its
/// keys have left it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Month {
    /// The day the keys move from. It lies in `min..=max`. It is in the
    /// months on show, or in a day of the months beside them that the grid
    /// shows too, when the application chose the page.
    pub cursor: Date,
    /// The first day of the first month on show.
    pub page: Date,
    /// How many adjacent months are on show.
    pub count: usize,
    /// The page the application chose, or was asked for since, which the
    /// calendar does not turn itself.
    pub chosen: Option<Date>,
    /// The day, or the days from one to the other, that are picked.
    pub selected: Option<DateRange>,
    /// Whether the selection is a range that two picks make, with the days
    /// between its ends shown.
    pub ranged: bool,
    /// The first day of a range whose last day is yet to be picked.
    pub anchor: Option<Date>,
    /// The day the pointer was over when the keys last moved the cursor,
    /// which the pointer then has to leave before it is followed again.
    pub parked: Option<Date>,
    /// Whether a selection or input has put the months where they are, which
    /// today and the minimum then no longer do.
    pub settled: bool,
    pub today: Option<Date>,
    pub min: Option<Date>,
    pub max: Option<Date>,
    pub first: Weekday,
    pub look: CalendarLook,
}

/// What a calendar goes on from at its next declaration: where the cursor is
/// and which months are on show, the selection it was moved from, and the
/// first day of an unfinished range. A different selection is the application
/// moving it, and the cursor follows.
#[derive(Clone, Copy, Debug)]
pub(crate) struct View {
    pub cursor: Date,
    pub page: Date,
    pub seen: Option<DateRange>,
    pub anchor: Option<Date>,
    pub parked: Option<Date>,
    pub settled: bool,
}

fn clamp(date: Date, min: Option<Date>, max: Option<Date>) -> Date {
    let date = max.map_or(date, |max| date.min(max));
    min.map_or(date, |min| date.max(min))
}

/// Whether the month of `date` is one of the `count` from `page`.
fn covers(page: Date, count: usize, date: Date) -> bool {
    let month = date.first_of_month();
    page <= month && month <= page.plus_months(count as i32 - 1)
}

impl Month {
    /// One month with `selected` picked, which the view of the calendar
    /// then places: [`placed`](Self::placed).
    pub fn declared(
        selected: Option<DateRange>,
        today: Option<Date>,
        min: Option<Date>,
        max: Option<Date>,
        first: Weekday,
        look: CalendarLook,
    ) -> Self {
        Self {
            cursor: FALLBACK,
            page: FALLBACK,
            count: 1,
            chosen: None,
            selected,
            ranged: false,
            anchor: None,
            parked: None,
            settled: false,
            today,
            min,
            max,
            first,
            look,
        }
    }

    /// `count` months on show, at least one.
    pub fn months(self, count: usize) -> Self {
        Self {
            count: count.max(1),
            ..self
        }
    }

    /// A range of two picks.
    pub fn ranged(self) -> Self {
        Self {
            ranged: true,
            ..self
        }
    }

    /// The page the application chose, any day of the month, if it did.
    pub fn chosen(self, month: Option<Date>) -> Self {
        Self {
            chosen: month.map(|month| month.normalized().first_of_month()),
            ..self
        }
    }

    /// The months for `view`, or for the selection, today, the minimum or a
    /// fixed date, in that order, when there is none or another day has been
    /// selected since. A selection that still holds the cursor leaves it where
    /// it is: a range just picked holds the day it was picked at. So does a
    /// cleared one, which names no day to go to.
    pub fn placed(self, view: Option<View>) -> Self {
        let kept = view.filter(|view| {
            view.settled
                && (view.seen == self.selected
                    || self
                        .selected
                        .is_none_or(|range| range.contains(view.cursor)))
        });
        let cursor = kept.map_or_else(
            || {
                self.selected
                    .map(|range| range.start())
                    .or(self.today)
                    .or(self.min)
                    .unwrap_or(FALLBACK)
            },
            |view| view.cursor,
        );
        let cursor = clamp(cursor, self.min, self.max);
        let page = match (self.chosen, kept) {
            (Some(page), _) => page,
            (None, Some(view)) if covers(view.page, self.count, cursor) => view.page,
            (None, _) => cursor.first_of_month(),
        };
        // An unfinished range gives way to another selection, and to limits
        // that have since disabled the day it starts at.
        let anchor = kept
            .filter(|view| view.seen == self.selected)
            .and_then(|view| view.anchor)
            .filter(|anchor| self.enabled(*anchor));
        let mut month = Self {
            cursor,
            page,
            anchor,
            parked: kept.and_then(|view| view.parked),
            settled: self.selected.is_some() || kept.is_some(),
            ..self
        };
        // A page the application chose may leave the cursor out of sight.
        if month.chosen.is_some() && month.position(cursor).is_none() {
            let same_day = Date {
                day: cursor.day,
                ..page
            };
            month.cursor = clamp(same_day.normalized(), month.min, month.max);
        }
        month
    }

    /// The months with the cursor on `cursor`, turning the page when it
    /// leaves the months on show, unless the application chose it.
    pub fn at(&self, cursor: Date) -> Self {
        let cursor = clamp(cursor, self.min, self.max);
        let page = if self.chosen.is_some() {
            self.page
        } else {
            self.page_covering(cursor)
        };
        Self {
            cursor,
            page,
            ..self.clone()
        }
    }

    /// The months with the page moved by `months`, and the cursor with it.
    pub fn stepped(&self, months: i32) -> Self {
        Self {
            page: self.page.plus_months(months),
            ..self.clone()
        }
        .at(self.cursor.plus_months(months))
    }

    pub fn view(&self) -> View {
        View {
            cursor: self.cursor,
            page: self.page,
            seen: self.selected,
            anchor: self.anchor,
            parked: self.parked,
            settled: self.settled,
        }
    }

    /// The first day of the month `index` months after the page.
    pub fn month_of(&self, index: usize) -> Date {
        self.page.plus_months(index as i32)
    }

    /// The page that shows the month of `cursor`: this one when it does, and
    /// else the one that has the month first or last, as the cursor left it.
    fn page_covering(&self, cursor: Date) -> Date {
        let month = cursor.first_of_month();
        if covers(self.page, self.count, month) {
            self.page
        } else if month < self.page {
            month
        } else {
            month.plus_months(1 - self.count as i32)
        }
    }

    /// The page to ask the application for when the cursor has left the
    /// months on show and the application chose the page.
    pub fn asked(&self, cursor: Date) -> Option<Date> {
        self.chosen?;
        Some(self.page_covering(cursor)).filter(|page| *page != self.page)
    }

    /// Whether the month of `date` is one of those on show.
    pub fn on_page(&self, date: Date) -> bool {
        covers(self.page, self.count, date)
    }

    pub fn enabled(&self, date: Date) -> bool {
        self.min.is_none_or(|min| date >= min) && self.max.is_none_or(|max| date <= max)
    }

    /// How many days `date` is after the first day of its week.
    fn offset(&self, date: Date) -> i64 {
        ((date.weekday().index() + 7 - self.first.index()) % 7) as i64
    }

    /// The date in the top corner of the grid of month `index`: the first day
    /// of the week the month begins in.
    fn start(&self, index: usize) -> Date {
        let first = self.month_of(index);
        first.plus_days(-self.offset(first))
    }

    pub fn date(&self, index: usize, row: usize, column: usize) -> Date {
        self.start(index).plus_days((row * 7 + column) as i64)
    }

    /// The month, row and column of `date` in the grids, if it is in one. A
    /// day of the month before the first or after the last is in the grid of
    /// that one, dimmed, unless the look leaves those out.
    pub fn position(&self, date: Date) -> Option<(usize, usize, usize)> {
        if !self.look.outside_days && !self.on_page(date) {
            return None;
        }
        let months = (i64::from(date.year) - i64::from(self.page.year)) * 12
            + i64::from(date.month)
            - i64::from(self.page.month);
        let index = months.clamp(0, self.count as i64 - 1) as usize;
        let days = date.days_from(self.start(index));
        (0..(WEEKS * 7) as i64).contains(&days).then_some((
            index,
            (days / 7) as usize,
            (days % 7) as usize,
        ))
    }

    /// Where `key` takes the cursor, for the keys that move it.
    pub fn moved(&self, key: Key, rtl: bool) -> Option<Date> {
        let cursor = self.cursor;
        // Left and Right follow the reading direction on screen.
        let along = if rtl { -1 } else { 1 };
        let target = match key {
            Key::ArrowLeft => cursor.plus_days(-along),
            Key::ArrowRight => cursor.plus_days(along),
            Key::ArrowUp => cursor.plus_days(-7),
            Key::ArrowDown => cursor.plus_days(7),
            Key::PageUp => cursor.plus_months(-1),
            Key::PageDown => cursor.plus_months(1),
            Key::Home => cursor.plus_days(-self.offset(cursor)),
            Key::End => cursor.plus_days(6 - self.offset(cursor)),
            _ => return None,
        };
        Some(clamp(target, self.min, self.max))
    }

    /// Whether any day of the month that a step of `months` shows first, or
    /// last, is enabled.
    pub fn can_step(&self, months: i32) -> bool {
        let revealed = if months < 0 {
            self.page.plus_months(months)
        } else {
            self.page.plus_months(self.count as i32 - 1 + months)
        };
        let last = revealed.plus_months(1).plus_days(-1);
        self.min.is_none_or(|min| last >= min) && self.max.is_none_or(|max| revealed <= max)
    }

    /// What `date` is of the range being picked: while the last day is yet to
    /// be picked, only the first day counts.
    pub fn mark(&self, date: Date) -> Mark {
        let date = date.normalized();
        if let Some(anchor) = self.anchor {
            return if date == anchor {
                Mark::Start
            } else {
                Mark::None
            };
        }
        let Some(range) = self.selected else {
            return Mark::None;
        };
        let (start, end) = (range.start(), range.end());
        if !range.contains(date) {
            Mark::None
        } else if start == end {
            Mark::Only
        } else if date == start {
            Mark::Start
        } else if date == end {
            Mark::End
        } else {
            Mark::Between
        }
    }

    /// Whether the cell of `date` in the grid of month `index` shows the
    /// selection: a day that another grid shows in its own month does not
    /// show it again as a neighbour there, and a cell left empty shows nothing.
    pub fn shows(&self, index: usize, date: Date) -> bool {
        date.first_of_month() == self.month_of(index)
            || (self.look.outside_days && !self.on_page(date))
    }

    /// The days the band joins: the range, or the days from the first of an
    /// unfinished one to `to`.
    pub fn band(&self, to: Date) -> Option<DateRange> {
        if !self.ranged {
            return None;
        }
        match self.anchor {
            Some(anchor) => Some(DateRange::new(anchor, to)),
            None => self.selected,
        }
    }
}
