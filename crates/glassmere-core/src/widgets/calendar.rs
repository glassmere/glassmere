//! The parts of a calendar, which `Ui::calendar` and `Ui::date_picker`
//! declare: the grid of days with its rows, weekday names and days, the
//! buttons that step the month, and a date picker's field and popup. What the
//! keys, the buttons and the days do is here too; the month on show is kept
//! on the grid's node between declarations, because a declaration is made
//! again from the application's state and the calendar's own is not in it.

use crate::calendar::{Month, View, WEEKS};
use crate::controls::{Control, ControlUpdate};
use crate::widget_kind::{InputCx, NodeRef, PaintCx, WidgetKind};
use crate::{CollectionInfo, Date, Key, NodeId, Role, Shortcut, ShortcutKey};
use alloc::boxed::Box;
use alloc::string::String;
use glassmere_scene::{Path, Point, Primitive, Rect, Scene, Stroke};

/// The month a calendar grid shows now, from what it kept on `grid`.
pub(crate) fn view(grid: NodeRef<'_>) -> Option<View> {
    grid.state::<View>().copied()
}

/// The control of the grid of days: rows of a week, the weekday names first.
pub(crate) fn grid(label: String, month: Month, popup: bool) -> Control {
    Control::Widget(Box::new(CalendarGrid {
        label,
        month,
        popup,
    }))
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
pub(crate) fn day(date: Date, name: String, row: usize, column: usize, selected: bool) -> Control {
    Control::Widget(Box::new(CalendarDay {
        date,
        name,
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

/// The days of a calendar, in rows of a week. It has the keyboard, and the
/// day under the cursor is what it reports as active.
#[derive(Clone, Debug, PartialEq)]
struct CalendarGrid {
    label: String,
    month: Month,
    /// In the popup of a date picker, whose field has the keyboard and is
    /// told of a pick.
    popup: bool,
}

impl CalendarGrid {
    /// The month on show now: as it was declared, moved by what has reached
    /// the grid since.
    fn now(&self, grid: NodeRef<'_>) -> Month {
        let month = &self.month;
        Month::new(
            view(grid),
            month.selected,
            month.today,
            month.min,
            month.max,
            month.first,
        )
    }

    /// The cell of `date`, when the grid shows it.
    fn cell<'a>(&self, grid: NodeRef<'a>, date: Date) -> Option<NodeRef<'a>> {
        let (row, column) = self.month.position(date)?;
        // The weekday names are the first row.
        grid.nth_child(row + 1)?.nth_child(column)
    }

    /// The date picker whose popup holds the grid.
    fn field(&self, grid: NodeRef<'_>) -> Option<NodeId> {
        let field = self.popup.then(|| grid.parent()?.parent()).flatten();
        field.map(|field| field.id())
    }

    /// Moves the cursor, and with it the month on show.
    fn move_to(&self, cx: &mut InputCx<'_>, grid: NodeId, to: Date) -> bool {
        let Some(month) = cx.node(grid).map(|node| self.now(node)) else {
            return false;
        };
        cx.set_state(grid, month.at(to).view());
        cx.repaint(grid);
        true
    }

    /// Picks `date`: the cursor goes to it, and the application is told.
    fn pick(&self, cx: &mut InputCx<'_>, grid: NodeId, date: Date) -> bool {
        let Some(node) = cx.node(grid) else {
            return false;
        };
        if !self.now(node).enabled(date) {
            return false;
        }
        // The calendar of a date picker leaves the pick to the field, which
        // closes it.
        if let Some(field) = self.field(node) {
            cx.update(field, ControlUpdate::Date(date));
            cx.close_popup();
            return true;
        }
        self.move_to(cx, grid, date);
        cx.update(grid, ControlUpdate::Date(date));
        true
    }

    /// Shows the month `months` away.
    fn step(&self, cx: &mut InputCx<'_>, grid: NodeId, months: i32) -> bool {
        let Some(month) = cx
            .node(grid)
            .map(|node| self.now(node))
            .filter(|month| month.can_step(months))
        else {
            return false;
        };
        self.move_to(cx, grid, month.stepped(months))
    }

    /// A dot under today, in the accent colour. It is drawn over the day, so
    /// that a selection, a dimmed day and the cursor's ring leave it showing.
    fn paint_today(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        let Some(cell) = self
            .month
            .today
            .and_then(|today| self.cell(cx.this(), today))
        else {
            return;
        };
        const SIZE: f32 = 4.0;
        const FROM_BOTTOM: f32 = 4.0;
        let bounds = cell.bounds();
        scene.primitives.push(Primitive::Quad {
            rect: Rect {
                x: bounds.x + (bounds.width - SIZE) / 2.0,
                y: bounds.y + bounds.height - FROM_BOTTOM - SIZE,
                width: SIZE,
                height: SIZE,
            },
            color: cx.theme().accent,
            radius: SIZE / 2.0,
        });
    }

    /// A ring around the day the keys act on, while the calendar has them.
    fn paint_cursor(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        let grid = cx.this();
        let field = self.popup.then(|| grid.parent()?.parent()).flatten();
        let keys = match field {
            Some(field) => field.focused() && field.popup_open(),
            None => grid.focused(),
        };
        if !keys || grid.quiet() {
            return;
        }
        let Some(cell) = self.cell(grid, self.month.cursor) else {
            return;
        };
        const WIDTH: f32 = 2.0;
        // The stroke is centred on the path, so the path is half of it inside.
        let Rect {
            x,
            y,
            width,
            height,
        } = cell.bounds();
        let (left, top) = (x + WIDTH / 2.0, y + WIDTH / 2.0);
        let (right, bottom) = (x + width - WIDTH / 2.0, y + height - WIDTH / 2.0);
        let radius = (cell.radius() - WIDTH / 2.0)
            .max(0.0)
            .min((right - left) / 2.0)
            .min((bottom - top) / 2.0);
        let at = |x, y| Point { x, y };
        let mut outline = Path::new();
        outline
            .move_to(at(left + radius, top))
            .line_to(at(right - radius, top))
            .quad_to(at(right, top), at(right, top + radius))
            .line_to(at(right, bottom - radius))
            .quad_to(at(right, bottom), at(right - radius, bottom))
            .line_to(at(left + radius, bottom))
            .quad_to(at(left, bottom), at(left, bottom - radius))
            .line_to(at(left, top + radius))
            .quad_to(at(left, top), at(left + radius, top))
            .close();
        scene.primitives.push(Primitive::Path {
            path: outline,
            fill: None,
            stroke: Some(Stroke {
                width: WIDTH,
                color: cx.theme().focus,
                ..Stroke::default()
            }),
        });
    }
}

impl WidgetKind for CalendarGrid {
    fn label(&self) -> Option<&str> {
        Some(&self.label)
    }

    fn role(&self) -> Option<Role> {
        Some(Role::Grid)
    }

    fn collection_info(&self) -> Option<CollectionInfo> {
        Some(CollectionInfo {
            item: None,
            index: 0,
            total: WEEKS + 1,
            level: 0,
            column: None,
            columns: Some(7),
            sort: None,
        })
    }

    /// The grid in a date picker's popup leaves the keyboard with the field.
    fn takes_focus(&self) -> bool {
        !self.popup
    }

    fn active_descendant(&self, this: NodeRef<'_>) -> Option<NodeId> {
        self.cell(this, self.month.cursor).map(|cell| cell.id())
    }

    /// The arrows by day and week, Page Up and Page Down by month, Home and
    /// End to the ends of the week, and Enter or Space to pick.
    fn key(&self, cx: &mut InputCx<'_>, key: Key) -> Option<bool> {
        let grid = cx.this().id();
        let month = self.now(cx.this());
        if matches!(key, Key::Enter | Key::Space) {
            return Some(self.pick(cx, grid, month.cursor));
        }
        let to = month.moved(key, cx.this().rtl())?;
        Some(self.move_to(cx, grid, to))
    }

    fn paint_over(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        self.paint_today(cx, scene);
        self.paint_cursor(cx, scene);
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
        Some(CollectionInfo {
            item: None,
            index: self.index,
            total: 0,
            level: 0,
            column: None,
            columns: None,
            sort: None,
        })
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
        Some(CollectionInfo {
            item: None,
            index: 0,
            total: 0,
            level: 0,
            column: Some(self.column),
            columns: None,
            sort: None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
struct CalendarDay {
    date: Date,
    /// The date as the locale writes it in full, which names the day.
    name: String,
    row: usize,
    column: usize,
    selected: bool,
}

impl WidgetKind for CalendarDay {
    fn label(&self) -> Option<&str> {
        Some(&self.name)
    }

    fn selected(&self) -> Option<bool> {
        Some(self.selected)
    }

    fn role(&self) -> Option<Role> {
        Some(Role::Cell)
    }

    fn collection_info(&self) -> Option<CollectionInfo> {
        Some(CollectionInfo {
            item: None,
            index: self.row + 1,
            total: 0,
            level: 0,
            column: Some(self.column),
            columns: None,
            sort: None,
        })
    }

    fn takes_focus(&self) -> bool {
        false
    }

    fn keyboard_owner(&self, this: NodeRef<'_>) -> Option<NodeId> {
        keyboard_owner(this, day_grid(this)?)
    }

    fn activate(&self, cx: &mut InputCx<'_>) -> Option<bool> {
        let (id, grid) = grid_of(cx, day_grid)?;
        Some(grid.pick(cx, id, self.date))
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
            .then(|| field.child("$popup")?.child("$grid"))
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

/// The grid of a day: a day is in a week, which is in the grid.
fn day_grid<'a>(day: NodeRef<'a>) -> Option<NodeRef<'a>> {
    day.parent()?.parent()
}

/// The grid beside the header a step button is in.
fn step_grid<'a>(button: NodeRef<'a>) -> Option<NodeRef<'a>> {
    button.parent()?.parent()?.child("$grid")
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
