//! How the days of a calendar look.

use glassmere_core::Paint;
use glassmere_scene::Color;

/// How the days of a calendar look: [`Calendar`](crate::Calendar),
/// [`RangeCalendar`](crate::RangeCalendar) and the popup of a
/// [`DatePicker`](crate::DatePicker) take one with `look`. What is not set
/// stays as it is without one.
///
/// The box around the calendar is not part of it: that is the `style` of a
/// `Calendar` or a `RangeCalendar`.
///
/// # Examples
///
/// ```
/// use glassmere_core::{Date, Paint};
/// use glassmere_scene::Color;
/// use glassmere_widgets::{Calendar, CalendarLook, UiWidgets};
/// # use glassmere_core::{Context, MonospaceMeasurer};
/// # use glassmere_scene::Size;
/// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
/// let look = CalendarLook::default()
///     .day_size(34.0, 30.0)
///     .gap(2.0)
///     .day_radius(6.0)
///     .selected(Paint {
///         background: Some(Color::rgb(230, 230, 230)),
///         foreground: Some(Color::rgb(20, 20, 20)),
///         ..Paint::default()
///     })
///     .outside_days(false);
/// ui.calendar(Calendar::new("Departure").look(look), Date::new(2026, 9, 21), |_day| ());
/// # });
/// ```
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct CalendarLook {
    pub(crate) day_width: f32,
    pub(crate) day_height: f32,
    pub(crate) gap: f32,
    pub(crate) day_radius: f32,
    pub(crate) selected: Paint,
    pub(crate) between: Option<Color>,
    pub(crate) today: Option<Color>,
    pub(crate) today_ring: bool,
    pub(crate) outside_days: bool,
    pub(crate) weekday_font_size: f32,
    pub(crate) weekday_height: f32,
    pub(crate) arrow_font_size: Option<f32>,
    pub(crate) selected_font_weight: u16,
    pub(crate) joined: bool,
}

impl Default for CalendarLook {
    fn default() -> Self {
        Self {
            day_width: 40.0,
            day_height: 36.0,
            gap: 0.0,
            day_radius: 8.0,
            selected: Paint::default(),
            between: None,
            today: None,
            today_ring: false,
            outside_days: true,
            weekday_font_size: 13.0,
            weekday_height: 28.0,
            arrow_font_size: None,
            selected_font_weight: 700,
            joined: true,
        }
    }
}

impl CalendarLook {
    /// The size of a day in logical pixels, 40 by 36 by default. The header
    /// is as tall and its two buttons are as large, and the calendar is as
    /// wide as seven days and the gaps between them, unless its `style` says
    /// otherwise.
    pub fn day_size(mut self, width: f32, height: f32) -> Self {
        // `max` also takes what is not a number to 0.
        self.day_width = width.max(0.0);
        self.day_height = height.max(0.0);
        self
    }

    /// The room between two days, and between two weeks, in logical pixels;
    /// none by default.
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap.max(0.0);
        self
    }

    /// The corner radius of a day, of the band between the ends of a range and
    /// of the two buttons of the header, in logical pixels; 8 by default.
    pub fn day_radius(mut self, radius: f32) -> Self {
        self.day_radius = radius.max(0.0);
        self
    }

    /// The paint of the picked day, and of both ends of a range. It keeps it
    /// under the pointer and when it is disabled. What the paint leaves out is
    /// as by default: the theme's `selection` behind the text colour of any
    /// other day. The contrast between the two is the application's to keep.
    pub fn selected(mut self, paint: Paint) -> Self {
        self.selected = paint;
        self
    }

    /// The colour of the band between the ends of a range, drawn as it is
    /// given. By default it is the theme's `selection`, thinned so that the
    /// text on it stays readable, whatever [`selected`](Self::selected) says:
    /// the days on the band keep their text colour.
    pub fn between(mut self, color: Color) -> Self {
        self.between = Some(color);
        self
    }

    /// The colour of the mark of today. By default it is the
    /// [`accent_color`](glassmere_core::Style::accent_color) of the calendar's
    /// `style`, or else the theme's `accent`.
    pub fn today(mut self, color: Color) -> Self {
        self.today = Some(color);
        self
    }

    /// Marks today with a ring around the day instead of a dot under it.
    pub fn today_ring(mut self, ring: bool) -> Self {
        self.today_ring = ring;
        self
    }

    /// Whether the days of the months beside the one shown are there, dimmed,
    /// as by default. Without them their cells are empty, and there are still
    /// six weeks, so that the calendar keeps its height.
    pub fn outside_days(mut self, shown: bool) -> Self {
        self.outside_days = shown;
        self
    }

    /// The text size of the weekday names in logical pixels, 13 by default.
    pub fn weekday_font_size(mut self, size: f32) -> Self {
        self.weekday_font_size = size.max(0.0);
        self
    }

    /// The height of the row of weekday names in logical pixels, 28 by
    /// default.
    pub fn weekday_height(mut self, height: f32) -> Self {
        self.weekday_height = height.max(0.0);
        self
    }

    /// The text size of the arrows on the two buttons of the header, in
    /// logical pixels. By default it is that of the title between them.
    pub fn arrow_font_size(mut self, size: f32) -> Self {
        self.arrow_font_size = Some(size.max(0.0));
        self
    }

    /// The font weight of the picked day, and of both ends of a range, on the
    /// usual 100 to 900 scale; 700 by default.
    pub fn selected_font_weight(mut self, weight: u16) -> Self {
        self.selected_font_weight = weight;
        self
    }

    /// Whether the days between the ends of a range are one band, as by
    /// default. Otherwise each is a filled cell like the ends, with the
    /// [`gap`](Self::gap) between them, in the colour of the band.
    pub fn joined(mut self, joined: bool) -> Self {
        self.joined = joined;
        self
    }

    /// The width of the weekday names, the days and the header over them.
    pub(crate) fn grid_width(&self) -> f32 {
        7.0 * self.day_width + 6.0 * self.gap
    }
}
