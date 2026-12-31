//! The parts of a calendar, which `Ui::calendar`, `Ui::range_calendar` and
//! `Ui::date_picker` declare: the grid of days with its rows, weekday names
//! and days, the buttons that step the months, and a date picker's field and
//! popup. What the keys, the buttons and the days do is here too; the months
//! on show are the grid's own, which input moves and the next declaration
//! goes on from, because the application's state does not hold them.

use super::model::{Mark, Month, View, WEEKS};
use super::{GRID, POPUP};
use alloc::boxed::Box;
use alloc::string::String;
use glassmere_core::kernel::{
    Control, ControlUpdate, InputCx, NodeRef, PaintCx, WidgetFlags, WidgetKind,
};
use glassmere_core::{CollectionInfo, Date, DateRange, Key, NodeId, Role, Shortcut, ShortcutKey};
use glassmere_scene::{Color, Path, Primitive, Rect, Scene, Stroke};

/// The months a calendar grid shows now, as it was declared or as input has
/// left it since.
pub(crate) fn view(grid: NodeRef<'_>) -> Option<View> {
    grid.widget::<CalendarGrid>().map(|grid| grid.month.view())
}

/// The control of the grid of days: rows of a week, the weekday names first.
/// `value` is what it holds as assistive technology reads it, such as the
/// range picked.
pub(crate) fn grid(label: String, month: Month, popup: bool, value: Option<String>) -> Control {
    Control::Widget(Box::new(CalendarGrid {
        label,
        month,
        popup,
        value,
    }))
}

/// The control of one month of several that a grid shows side by side, named
/// `title`.
pub(crate) fn month(title: String) -> Control {
    Control::Widget(Box::new(CalendarMonth { title }))
}

/// The control of a row of the grid: the weekday names at 0, then the weeks.
pub(crate) fn row(index: usize) -> Control {
    Control::Widget(Box::new(CalendarRow { index }))
}

/// The control of a weekday's name over its column.
pub(crate) fn weekday(name: String, column: usize) -> Control {
    Control::Widget(Box::new(CalendarWeekday { name, column }))
}

/// The control of a day; `name` is the date written in full.
pub(crate) fn day(
    date: Date,
    name: String,
    today: Option<String>,
    row: usize,
    column: usize,
    selected: bool,
) -> Control {
    Control::Widget(Box::new(CalendarDay {
        date,
        name,
        today,
        row,
        column,
        selected,
    }))
}

/// The control of a button that shows the month `months` away.
pub(crate) fn step(months: i32) -> Control {
    Control::Widget(Box::new(CalendarStep { months }))
}

/// The control of a date picker's field, showing the date as `written`.
pub(crate) fn date_picker(label: String, written: Option<String>) -> Control {
    Control::Widget(Box::new(DatePickerField { label, written }))
}

/// The control of a date picker's popup.
pub(crate) fn popup(label: String) -> Control {
    Control::Widget(Box::new(CalendarPopup { label }))
}

/// The days of a calendar, in rows of a week, or in the months of one that
/// shows several. It has the keyboard, and the day under the cursor is what it
/// reports as active.
#[derive(Clone, Debug, PartialEq)]
struct CalendarGrid {
    label: String,
    month: Month,
    /// In the popup of a date picker, whose field has the keyboard and is
    /// told of a pick.
    popup: bool,
    /// What it holds, such as the range picked, for assistive technology.
    value: Option<String>,
}

/// How far the band between the ends of a range is from the top and bottom
/// of its days, so that the bands of two weeks do not touch.
const BAND_INSET: f32 = 3.0;
/// The share of the selection colour the band has, over what is behind the
/// calendar, of 255. A dark theme's selection is lighter than its surfaces and
/// more of it would put the muted text on the band under 4.5:1 on a popup; a
/// light theme's is hardly darker than the window, so it takes more to be seen.
const BAND_ALPHA_DARK: u8 = 64;
const BAND_ALPHA_LIGHT: u8 = 160;
/// The width of the ring around the day the keys act on.
const CURSOR_WIDTH: f32 = 2.0;

impl CalendarGrid {
    /// The months on show now: as they were declared, moved by what has
    /// reached the grid since.
    fn now(&self, grid: NodeRef<'_>) -> Month {
        self.month.clone().placed(view(grid))
    }

    /// The cell of the day in `row` and `column` of the month `index`.
    fn cell_at<'a>(
        &self,
        grid: NodeRef<'a>,
        index: usize,
        row: usize,
        column: usize,
    ) -> Option<NodeRef<'a>> {
        // Several months are in a row of their own, under the grid.
        let month = if self.month.count == 1 {
            grid
        } else {
            grid.nth_child(0)?.nth_child(index)?
        };
        // The weekday names are the first row.
        month.nth_child(row + 1)?.nth_child(column)
    }

    /// The cell of `date`, when the grid shows it.
    fn cell<'a>(&self, grid: NodeRef<'a>, date: Date) -> Option<NodeRef<'a>> {
        let (index, row, column) = self.month.position(date)?;
        self.cell_at(grid, index, row, column)
    }

    /// The day the pointer is over in a range calendar. Between two days it
    /// is the nearer one, so that the range up to it does not let go there.
    fn hovered_day(&self, grid: NodeRef<'_>) -> Option<Date> {
        if !self.month.ranged {
            return None;
        }
        let half = self.month.look.gap / 2.0;
        let between = grid.pointer().filter(|_| half > 0.0 && grid.hovered());
        let near = |cell: Rect| {
            between.is_some_and(|at| {
                Rect {
                    x: cell.x - half,
                    y: cell.y - half,
                    width: cell.width + 2.0 * half,
                    height: cell.height + 2.0 * half,
                }
                .contains(at)
            })
        };
        (0..self.month.count)
            .flat_map(|index| {
                (0..WEEKS).flat_map(move |row| (0..7).map(move |column| (index, row, column)))
            })
            .filter_map(|(index, row, column)| self.cell_at(grid, index, row, column))
            .find(|cell| cell.hovered() || near(cell.bounds()))
            // An empty cell is no day.
            .and_then(|cell| Some(cell.widget::<CalendarDay>()?.date))
    }

    /// The day an unfinished range reaches to: the one the pointer is over,
    /// unless the keys moved the cursor since it came there, and else the
    /// cursor.
    fn preview_end(&self, grid: NodeRef<'_>) -> Date {
        let month = &self.month;
        self.hovered_day(grid)
            .filter(|day| Some(*day) != month.parked && month.enabled(*day))
            .unwrap_or(month.cursor)
    }

    /// The date picker whose popup holds the grid.
    fn popup_field<'a>(&self, grid: NodeRef<'a>) -> Option<NodeRef<'a>> {
        self.popup.then(|| grid.parent()?.parent()).flatten()
    }

    /// Makes `month` the grid's, until and past its next declaration.
    fn keep(cx: &mut InputCx<'_>, grid: NodeId, mut month: Month) {
        month.settled = true;
        if let Some(widget) = cx.widget_mut::<Self>(grid) {
            widget.month = month;
        }
    }

    /// Keeps `month` on the grid. A calendar whose page the application
    /// chose asks it for the page the cursor has gone to.
    fn show(&self, cx: &mut InputCx<'_>, grid: NodeId, month: &Month) {
        Self::keep(cx, grid, month.clone());
        if let Some(page) = month.asked(month.cursor) {
            Self::ask(cx, grid, page);
        }
    }

    /// Asks the application for `page`, which input before its answer goes on
    /// from. The calendar around the grid sends it: a node has one update for
    /// each frame, and that of the grid may be a pick.
    fn ask(cx: &mut InputCx<'_>, grid: NodeId, page: Date) {
        if let Some(widget) = cx.widget_mut::<Self>(grid) {
            widget.month.chosen = Some(page);
        }
        let calendar = cx.node(grid).and_then(|grid| Some(grid.parent()?.id()));
        if let Some(calendar) = calendar {
            cx.update(calendar, ControlUpdate::Month(page));
        }
    }

    /// The months with the cursor on `to`. `keyed` when a key took it there:
    /// a pointer that rests where it was does not take it back.
    fn placed_at(&self, cx: &InputCx<'_>, grid: NodeId, to: Date, keyed: bool) -> Option<Month> {
        let node = cx.node(grid)?;
        let mut month = self.now(node).at(to);
        month.parked = keyed.then(|| self.hovered_day(node)).flatten();
        Some(month)
    }

    /// Moves the cursor, and with it the months on show.
    fn move_to(&self, cx: &mut InputCx<'_>, grid: NodeId, to: Date, keyed: bool) -> bool {
        let Some(month) = self.placed_at(cx, grid, to, keyed) else {
            return false;
        };
        self.show(cx, grid, &month);
        true
    }

    /// Picks `date`: the cursor goes to it, and the application is told. The
    /// first pick of a range is kept until the second.
    fn pick(&self, cx: &mut InputCx<'_>, grid: NodeId, date: Date, keyed: bool) -> bool {
        let Some(node) = cx.node(grid) else {
            return false;
        };
        if !self.now(node).enabled(date) {
            return false;
        }
        // The calendar of a date picker leaves the pick to the field, which
        // closes it.
        if let Some(field) = self.popup_field(node) {
            cx.update(field.id(), ControlUpdate::Date(date));
            cx.close_popup();
            return true;
        }
        let Some(mut month) = self.placed_at(cx, grid, date, keyed) else {
            return false;
        };
        let anchor = month.anchor.take();
        if month.ranged && anchor.is_none() {
            month.anchor = Some(date);
        }
        Self::keep(cx, grid, month);
        // A date on a range calendar is its first end.
        let update = match anchor {
            Some(anchor) => ControlUpdate::Range(DateRange::new(anchor, date)),
            None => ControlUpdate::Date(date),
        };
        cx.update(grid, update);
        true
    }

    /// Shows the months `months` away. A calendar whose page the application
    /// chose asks it for the page.
    fn step(&self, cx: &mut InputCx<'_>, grid: NodeId, months: i32) -> bool {
        let Some(month) = cx
            .node(grid)
            .map(|node| self.now(node))
            .filter(|month| month.can_step(months))
        else {
            return false;
        };
        if month.chosen.is_some() {
            Self::ask(cx, grid, month.page.plus_months(months));
        } else {
            self.show(cx, grid, &month.stepped(months));
        }
        true
    }

    /// Drops the first day of a range whose last day was not picked.
    fn cancel(&self, cx: &mut InputCx<'_>, grid: NodeId, mut month: Month) -> bool {
        month.anchor = None;
        Self::keep(cx, grid, month);
        cx.update(grid, ControlUpdate::Dismiss);
        true
    }

    /// A dot under today, in the accent colour, or a ring around it. It is
    /// drawn over the day, so that a selection, a dimmed day and the cursor's
    /// ring leave it showing.
    fn paint_today(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        const SIZE: f32 = 4.0;
        const FROM_BOTTOM: f32 = 4.0;
        const RING: f32 = 1.5;
        let Some(cell) = self
            .month
            .today
            .and_then(|today| self.cell(cx.this(), today))
        else {
            return;
        };
        let color = self.month.look.today.unwrap_or(cx.theme().accent);
        if self.month.look.today_ring {
            // Inside the ring of the cursor, when that is on today.
            let covered = self
                .ringed(cx.this())
                .is_some_and(|ringed| ringed.id() == cell.id());
            let inset = if covered { CURSOR_WIDTH } else { 0.0 };
            scene.primitives.push(ring(cell, inset, RING, color));
            return;
        }
        let bounds = cell.bounds();
        scene.primitives.push(Primitive::Quad {
            rect: Rect {
                x: bounds.x + (bounds.width - SIZE) / 2.0,
                y: bounds.y + bounds.height - FROM_BOTTOM - SIZE,
                width: SIZE,
                height: SIZE,
            },
            color,
            radius: SIZE / 2.0,
        });
    }

    /// The cell of the day the keys act on, while the calendar has them and
    /// shows it.
    fn ringed<'a>(&self, grid: NodeRef<'a>) -> Option<NodeRef<'a>> {
        let keys = match self.popup_field(grid) {
            Some(field) => field.focused() && field.popup_open(),
            None => grid.focused(),
        };
        (keys && !grid.quiet())
            .then(|| self.cell(grid, self.month.cursor))
            .flatten()
    }

    /// A ring around the day the keys act on, while the calendar has them.
    fn paint_cursor(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        if let Some(cell) = self.ringed(cx.this()) {
            let color = cx.theme().focus;
            scene.primitives.push(ring(cell, 0.0, CURSOR_WIDTH, color));
        }
    }

    /// The rectangle the band takes in the cell of `date`. The band begins
    /// and ends in the middle of the cells of the ends, on the side of the
    /// days between.
    fn band_cell(cell: Rect, date: Date, band: DateRange, rtl: bool) -> Rect {
        let mut rect = Rect {
            y: cell.y + BAND_INSET,
            height: (cell.height - 2.0 * BAND_INSET).max(0.0),
            ..cell
        };
        let half = rect.width / 2.0;
        // The days that come later are on the right, or on the left when
        // the calendar reads right to left.
        let (left, right) = if rtl {
            (band.start(), band.end())
        } else {
            (band.end(), band.start())
        };
        if date == left {
            rect.width = half;
        } else if date == right {
            rect.x += half;
            rect.width = half;
        }
        rect
    }

    /// The band under the days from one end of a range to the other: one
    /// strip for each run of days in a week, or for each day when the look
    /// does not join them.
    fn paint_band(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        let grid = cx.this();
        let Some(band) = self.month.band(self.preview_end(grid)) else {
            return;
        };
        if band.start() == band.end() {
            return;
        }
        let theme = cx.theme();
        let selection = theme.selection;
        let alpha = if theme.is_dark() {
            BAND_ALPHA_DARK
        } else {
            BAND_ALPHA_LIGHT
        };
        let look = &self.month.look;
        let color = look
            .between
            .unwrap_or(Color(selection.0, selection.1, selection.2, alpha));
        let mut strip = |rect| {
            scene.primitives.push(Primitive::Quad {
                rect,
                color,
                radius: look.day_radius,
            });
        };
        for index in 0..self.month.count {
            for row in 0..WEEKS {
                let mut run: Option<Rect> = None;
                for column in 0..7 {
                    let date = self.month.date(index, row, column);
                    let cell = (band.contains(date) && self.month.shows(index, date))
                        .then(|| self.cell_at(grid, index, row, column))
                        .flatten();
                    if !look.joined {
                        // The ends have the paint of a picked day.
                        if let Some(cell) = cell
                            && matches!(self.month.mark(date), Mark::None | Mark::Between)
                        {
                            strip(cell.bounds());
                        }
                        continue;
                    }
                    let rect =
                        cell.map(|cell| Self::band_cell(cell.bounds(), date, band, cx.rtl()));
                    run = match (run, rect) {
                        (Some(so_far), Some(rect)) => Some(so_far.union(rect)),
                        (Some(done), None) => {
                            strip(done);
                            None
                        }
                        (None, rect) => rect,
                    };
                }
                if let Some(done) = run {
                    strip(done);
                }
            }
        }
    }
}

/// A ring of `width` along the edge of `cell`, `inset` inside it.
fn ring(cell: NodeRef<'_>, inset: f32, width: f32, color: Color) -> Primitive {
    // The stroke is centred on the path, so the path is half of it inside.
    let inset = inset + width / 2.0;
    let bounds = cell.bounds();
    let outline = Path::rounded_rect(
        Rect {
            x: bounds.x + inset,
            y: bounds.y + inset,
            width: (bounds.width - 2.0 * inset).max(0.0),
            height: (bounds.height - 2.0 * inset).max(0.0),
        },
        (cell.radius() - inset).max(0.0),
    );
    Primitive::Path {
        path: outline,
        fill: None,
        stroke: Some(Stroke {
            width,
            color,
            ..Stroke::default()
        }),
    }
}

impl WidgetKind for CalendarGrid {
    fn label(&self) -> Option<&str> {
        Some(&self.label)
    }

    fn value(&self) -> Option<String> {
        self.value.clone()
    }

    fn name(&self) -> &'static str {
        "Calendar"
    }

    /// The grid of one month, or the group of the months side by side.
    fn role(&self) -> Option<Role> {
        Some(if self.month.count == 1 {
            Role::Grid
        } else {
            Role::Group
        })
    }

    fn collection_info(&self) -> Option<CollectionInfo> {
        (self.month.count == 1).then(|| info(0, WEEKS + 1, None, Some(7)))
    }

    /// The grid in a date picker's popup leaves the keyboard with the field.
    fn takes_focus(&self) -> bool {
        !self.popup
    }

    /// A stop of the Tab order.
    fn focus_stop(&self) -> bool {
        true
    }

    /// The grid holds the date a `form_field` around it is about.
    fn flags(&self) -> WidgetFlags {
        WidgetFlags::TAKES_VALUE
    }

    fn active_descendant(&self, this: NodeRef<'_>) -> Option<NodeId> {
        self.cell(this, self.month.cursor).map(|cell| cell.id())
    }

    /// The arrows by day and week, Page Up and Page Down by month, Home and
    /// End to the ends of the week, and Enter or Space to pick. Escape drops
    /// the first day of a range that is not finished, and is left to what
    /// is around the calendar when there is none.
    fn key(&self, cx: &mut InputCx<'_>, key: Key) -> Option<bool> {
        let grid = cx.this().id();
        let month = self.now(cx.this());
        if key == Key::Escape {
            return month.anchor.map(|_| self.cancel(cx, grid, month));
        }
        if matches!(key, Key::Enter | Key::Space) {
            return Some(self.pick(cx, grid, month.cursor, true));
        }
        let to = month.moved(key, cx.this().rtl())?;
        Some(self.move_to(cx, grid, to, true))
    }

    /// Whether the pointer is over the day a range reaches to shows in the
    /// band, so the days up to it are painted again when it moves.
    fn follows_pointer(&self) -> bool {
        self.month.ranged
    }

    fn paint(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        self.paint_band(cx, scene);
    }

    fn paint_over(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        self.paint_today(cx, scene);
        self.paint_cursor(cx, scene);
    }
}

/// One month of a calendar that shows several side by side, as a grid of
/// weeks named by its title.
#[derive(Clone, Debug, PartialEq)]
struct CalendarMonth {
    title: String,
}

impl WidgetKind for CalendarMonth {
    fn label(&self) -> Option<&str> {
        Some(&self.title)
    }

    fn role(&self) -> Option<Role> {
        Some(Role::Grid)
    }

    fn collection_info(&self) -> Option<CollectionInfo> {
        Some(info(0, WEEKS + 1, None, Some(7)))
    }
}

/// The weekday names of a calendar, or one of its weeks.
#[derive(Clone, Debug, PartialEq)]
struct CalendarRow {
    index: usize,
}

impl WidgetKind for CalendarRow {
    fn role(&self) -> Option<Role> {
        Some(Role::Row)
    }

    fn collection_info(&self) -> Option<CollectionInfo> {
        Some(info(self.index, 0, None, None))
    }
}

#[derive(Clone, Debug, PartialEq)]
struct CalendarWeekday {
    name: String,
    column: usize,
}

impl WidgetKind for CalendarWeekday {
    fn label(&self) -> Option<&str> {
        Some(&self.name)
    }

    fn role(&self) -> Option<Role> {
        Some(Role::ColumnHeader)
    }

    fn collection_info(&self) -> Option<CollectionInfo> {
        Some(info(0, 0, Some(self.column), None))
    }
}

#[derive(Clone, Debug, PartialEq)]
struct CalendarDay {
    date: Date,
    /// The date as the locale writes it in full, which names the day.
    name: String,
    /// The word for today, on the day that is today.
    today: Option<String>,
    row: usize,
    column: usize,
    selected: bool,
}

impl WidgetKind for CalendarDay {
    fn label(&self) -> Option<&str> {
        Some(&self.name)
    }

    fn value(&self) -> Option<String> {
        self.today.clone()
    }

    fn selected(&self) -> Option<bool> {
        Some(self.selected)
    }

    fn role(&self) -> Option<Role> {
        Some(Role::Cell)
    }

    fn collection_info(&self) -> Option<CollectionInfo> {
        Some(info(self.row + 1, 0, Some(self.column), None))
    }

    fn takes_focus(&self) -> bool {
        false
    }

    fn keyboard_owner(&self, this: NodeRef<'_>) -> Option<NodeId> {
        keyboard_owner(this, day_grid(this)?)
    }

    fn activate(&self, cx: &mut InputCx<'_>) -> Option<bool> {
        let (id, grid) = grid_of(cx, day_grid)?;
        Some(grid.pick(cx, id, self.date, false))
    }
}

/// A button that shows the month `months` away. The keyboard has page keys
/// for it, so it takes no focus.
#[derive(Clone, Debug, PartialEq)]
struct CalendarStep {
    months: i32,
}

impl WidgetKind for CalendarStep {
    fn takes_focus(&self) -> bool {
        false
    }

    fn keyboard_owner(&self, this: NodeRef<'_>) -> Option<NodeId> {
        keyboard_owner(this, step_grid(this)?)
    }

    fn activate(&self, cx: &mut InputCx<'_>) -> Option<bool> {
        let (id, grid) = grid_of(cx, step_grid)?;
        Some(grid.step(cx, id, self.months))
    }
}

/// The popup of a date picker.
#[derive(Clone, Debug, PartialEq)]
struct CalendarPopup {
    label: String,
}

impl WidgetKind for CalendarPopup {
    fn label(&self) -> Option<&str> {
        Some(&self.label)
    }

    fn role(&self) -> Option<Role> {
        Some(Role::Dialog)
    }

    /// A press anywhere in the popup leaves the keyboard with the field.
    fn keyboard_owner(&self, this: NodeRef<'_>) -> Option<NodeId> {
        Some(this.parent()?.id())
    }
}

/// A field showing a date, which opens a calendar in a popup to pick
/// another. The keyboard stays with the field: while the popup is open, its
/// keys go to the calendar.
#[derive(Clone, Debug, PartialEq)]
struct DatePickerField {
    label: String,
    /// The date as the field writes it, when there is one.
    written: Option<String>,
}

impl DatePickerField {
    /// The calendar in the popup, while it is open.
    fn grid<'a>(&self, field: NodeRef<'a>) -> Option<NodeRef<'a>> {
        field
            .popup_open()
            .then(|| field.child(POPUP)?.child(GRID))
            .flatten()
    }
}

impl WidgetKind for DatePickerField {
    fn label(&self) -> Option<&str> {
        Some(&self.label)
    }

    fn value(&self) -> Option<String> {
        self.written.clone()
    }

    fn shows_placeholder(&self) -> bool {
        self.written.is_none()
    }

    /// A calendar has no rows to highlight: its own cursor is the one.
    fn free_popup(&self) -> bool {
        true
    }

    /// The day the keys act on, while the popup is open.
    fn active_descendant(&self, this: NodeRef<'_>) -> Option<NodeId> {
        let grid = self.grid(this)?;
        grid.widget::<CalendarGrid>()?.active_descendant(grid)
    }

    /// Escape closes the popup, Tab closes it and moves on, and the rest
    /// are the calendar's.
    fn popup_key(&self, cx: &mut InputCx<'_>, key: Key) -> Option<bool> {
        match key {
            Key::Escape => Some(cx.close_popup()),
            Key::Tab => {
                cx.close_popup();
                None
            }
            _ => {
                let grid = self.grid(cx.this())?.id();
                cx.forward_key(grid, key)
            }
        }
    }

    /// Alt+Down opens the calendar.
    fn shortcut(&self, cx: &mut InputCx<'_>, shortcut: &Shortcut) -> bool {
        let alt_down = Shortcut {
            key: ShortcutKey::Named(Key::ArrowDown),
            control: false,
            alt: true,
            shift: false,
            super_key: false,
        };
        let field = cx.this();
        let (id, open) = (field.id(), field.popup_open());
        *shortcut == alt_down && !open && cx.open_popup(id)
    }
}

/// The nodes from `node` up to the root.
fn ancestors(node: NodeRef<'_>) -> impl Iterator<Item = NodeRef<'_>> {
    core::iter::successors(Some(node), NodeRef::parent)
}

/// The grid of a day: a day is in a week, which is in the grid, or in a
/// month of it.
fn day_grid(day: NodeRef<'_>) -> Option<NodeRef<'_>> {
    ancestors(day).find(|node| node.widget::<CalendarGrid>().is_some())
}

/// The grid beside the header a step button is in.
fn step_grid(button: NodeRef<'_>) -> Option<NodeRef<'_>> {
    ancestors(button).find_map(|node| node.child(GRID))
}

/// The grid that `find` finds from the node answering, with its widget.
fn grid_of(
    cx: &InputCx<'_>,
    find: impl for<'a> Fn(NodeRef<'a>) -> Option<NodeRef<'a>>,
) -> Option<(NodeId, CalendarGrid)> {
    let grid = find(cx.this())?;
    Some((grid.id(), grid.widget::<CalendarGrid>()?.clone()))
}

/// Where a press on part of a calendar leaves the keyboard: with the date
/// picker whose popup it is in, or else with the calendar.
fn keyboard_owner(this: NodeRef<'_>, grid: NodeRef<'_>) -> Option<NodeId> {
    let mut at = Some(this);
    while let Some(node) = at {
        if node.widget::<CalendarPopup>().is_some() {
            return Some(node.parent()?.id());
        }
        at = node.parent();
    }
    Some(grid.id())
}

/// Where a part of the calendar sits in its grid, for assistive technology.
fn info(
    index: usize,
    total: usize,
    column: Option<usize>,
    columns: Option<usize>,
) -> CollectionInfo {
    let mut info = CollectionInfo::default();
    info.index = index;
    info.total = total;
    info.column = column;
    info.columns = columns;
    info
}
