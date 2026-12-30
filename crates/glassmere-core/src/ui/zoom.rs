//! Containers whose content has a scale of its own.

use super::*;
use crate::{Edges, Length};

/// How [`Ui::scale_to_fit`] scales a page into the room there is for it: the
/// size the page is designed for, and the scale it is not drawn under.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScaleToFit {
    design: Size,
    min_scale: f32,
}

impl ScaleToFit {
    /// For a page that needs `design`, in its own logical pixels, to be laid
    /// out in. It is made as small as it takes.
    #[must_use]
    pub const fn new(design: Size) -> Self {
        Self {
            design,
            min_scale: 0.0,
        }
    }

    /// The scale the page is not drawn under, 0.8 for 80 %: where there is
    /// less room than that takes, the page keeps this scale and scrolls.
    #[must_use]
    pub const fn min_scale(mut self, scale: f32) -> Self {
        self.min_scale = scale;
        self
    }

    fn valid(self) -> bool {
        let side = |side: f32| side.is_finite() && side > 0.0;
        side(self.design.width) && side(self.design.height) && (0.0..=1.0).contains(&self.min_scale)
    }

    /// The scale in a viewport of `room`: 1 at the most.
    fn scale(self, room: Size) -> f32 {
        let fits = (room.width / self.design.width).min(room.height / self.design.height);
        // Too little for a page to be told from nothing, and still a scale.
        fits.min(1.0).max(self.min_scale).max(0.01)
    }
}

impl<M: 'static> Ui<'_, M> {
    /// A container drawn at `scale`, 0.8 for 80 %, with everything in it, as
    /// `Effects::set_zoom` does for the window. The two multiply, and so do
    /// containers inside each other.
    ///
    /// `style` and all that `content` declares are in the container's own
    /// logical pixels: a width of 500 takes 400 of the page around it at 0.8,
    /// and a container that fills its parent has more room for its content
    /// the smaller the scale is. Text and vector images are drawn at the size
    /// they end up at, so they stay sharp. The pointer reaches a widget in
    /// its own pixels, and the menus, tooltips and popovers opened inside
    /// have the scale too. Dialogs and toasts, which belong to the window, do
    /// not.
    ///
    /// Snapshots and the bounds told to assistive technology stay in the
    /// window's logical pixels, as does [`Ui::window_size`].
    ///
    /// ```
    /// use glassmere_core::{Length, Style};
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// ui.zoomed(Style::default().width(Length::Px(200.0)), 0.5, |ui| {
    ///     // 100 pixels wide on the page, with text of half the size.
    ///     ui.label("A preview");
    /// });
    /// # });
    /// ```
    ///
    /// # Panics
    ///
    /// In a debug build, if `scale` is not finite and positive. A release
    /// build draws the content at 1 and reports a
    /// [`DiagnosticKind::Misuse`](crate::DiagnosticKind::Misuse) diagnostic.
    #[track_caller]
    pub fn zoomed(&mut self, style: Style, scale: f32, content: impl FnOnce(&mut Ui<'_, M>)) {
        let key = self.next_key();
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            self.misuse(format!("a scale must be finite and positive, not {scale}"));
            1.0
        };
        self.zoom_group(key, style, scale, content);
    }

    /// A page that is laid out at its design size or more, and drawn as large
    /// as it fits, never larger than 1:1: the content of a window or a pane
    /// that may be smaller than the page was made for. Under
    /// [`ScaleToFit::min_scale`] the page stays at that scale and the area
    /// scrolls. Room that is left at the scale goes to the page, which is as
    /// wide and as high as the area then. Returns the scale.
    ///
    /// `style` is the area's, in the pixels around it. Give it both sizes from
    /// outside, as [`Ui::responsive_size`] asks for its height: the whole
    /// width and [`Style::flex`] in a column. With `grow` alone it does not
    /// get smaller than the page. The scale follows the size, in the same
    /// frame under an [`App`](crate::App). What a scale does to the content is
    /// told at [`Ui::zoomed`].
    ///
    /// ```
    /// use glassmere_core::{Length, ScaleToFit, Style};
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
    /// let page = ScaleToFit::new(Size::new(1146.0, 766.0)).min_scale(0.8);
    /// let rest = Style::default().width(Length::Percent(1.0)).flex(1.0);
    /// ui.scale_to_fit(rest, page, |ui| {
    ///     ui.label("Settings");
    /// });
    /// # });
    /// ```
    ///
    /// # Panics
    ///
    /// In a debug build, if the design size is not finite and positive, or
    /// the least scale is not from 0 to 1. A release build draws the content
    /// at 1 and reports a
    /// [`DiagnosticKind::Misuse`](crate::DiagnosticKind::Misuse) diagnostic.
    #[track_caller]
    pub fn scale_to_fit(
        &mut self,
        style: Style,
        page: ScaleToFit,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) -> f32 {
        let key = self.next_key();
        // As in `responsive`.
        self.host.outside += 1;
        let valid = page.valid();
        if !valid {
            self.misuse(format!("a page cannot be scaled to fit by {page:?}"));
        }
        let size = self
            .context
            .child(self.parent, &key, Kind::Scroll)
            .and_then(|id| self.context.read_size_to_fit(id));
        if size.is_none() {
            self.host.fits_new = true;
            self.await_layout();
        }
        let padding = style.padding_sides.unwrap_or(Edges::all(style.padding));
        let border = style.border_sides.unwrap_or(Edges::all(style.border));
        let size = size.unwrap_or_else(|| self.window_room());
        let scale = if valid {
            page.scale(Size::new(
                size.width - padding.left - padding.right - border.left - border.right,
                size.height - padding.top - padding.bottom - border.top - border.bottom,
            ))
        } else {
            1.0
        };
        let whole = Style {
            width: Length::Percent(1.0),
            height: Length::Percent(1.0),
            shrink: 0.0,
            ..Style::default()
        };
        let whole = if valid {
            whole
                .min_width(Length::Px(page.design.width))
                .min_height(Length::Px(page.design.height))
        } else {
            whole
        };
        self.group(key, Kind::Scroll, style, |ui| {
            ui.zoom_group(WidgetKey::named("$page"), whole, scale, content);
        });
        scale
    }

    #[track_caller]
    fn zoom_group(
        &mut self,
        key: WidgetKey,
        style: Style,
        scale: f32,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) {
        self.group(key, Kind::Container, style, |ui| {
            ui.zoom *= scale;
            content(ui);
        });
        self.set_control(Control::Zoom(scale));
    }

    /// The window's size in the pixels of what is declared here.
    pub(crate) fn window_room(&self) -> Size {
        let size = self.context.size();
        Size::new(size.width / self.zoom, size.height / self.zoom)
    }
}
