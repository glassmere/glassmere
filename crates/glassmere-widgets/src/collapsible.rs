//! A collapsible section: a header with a chevron and a label that opens
//! and closes the content below it. The application owns whether it is
//! open, as it does for tabs; the content is declared only while it is.

use alloc::boxed::Box;
use alloc::string::String;
use glassmere_core::Ui;
use glassmere_core::kernel::Control;
use glassmere_core::kernel::Handler;
use glassmere_core::kernel::{Element, Kind, WidgetKey};
use glassmere_core::kernel::{InputCx, PaintCx, WidgetFlags, WidgetKind};
use glassmere_core::{Key, Role, Style, TextWrap, Theme};
use glassmere_scene::{Color, Primitive, Scene};

/// A section that its header opens and closes. `ui.collapsible("Advanced",
/// open, Msg::Advanced, |ui| ..)` is the short form of
/// `Collapsible::new("Advanced")`; the label is written in the header and is
/// its accessible name.
///
/// # Examples
///
/// ```
/// use glassmere_core::Style;
/// use glassmere_widgets::{Collapsible, UiWidgets};
/// # use glassmere_core::{Context, MonospaceMeasurer};
/// # use glassmere_scene::Size;
/// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
/// let section = Collapsible::new("Advanced").style(Style::default().padding(4.0));
/// ui.collapsible(section, false, |_open| (), |ui| ui.label("Closed, so not declared"));
/// # });
/// ```
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct Collapsible {
    label: String,
    style: Option<Style>,
}

impl Collapsible {
    /// A collapsible section. The label is written in the header and is its
    /// accessible name.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            style: None,
        }
    }

    /// Replaces the default style of the header, which is a padded row with
    /// no background of its own. The header's label stays on one line
    /// whatever the style's wrapping says; the content is styled by what the
    /// application declares in it.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

from_text!(Collapsible);

/// A section whose header, a chevron and the label, opens and closes it:
/// a click, Enter, Space, or Right to open and Left to close, send
/// `on_toggle` of the state they ask for. `content` is declared only
/// while `open`, so the application owns the state as it does for
/// [`Ui::tabs`]. The header is a button that reports whether it is
/// expanded.
#[track_caller]
pub(crate) fn collapsible<M: 'static>(
    ui: &mut Ui<'_, M>,
    section: impl Into<Collapsible>,
    open: bool,
    on_toggle: impl Fn(bool) -> M + 'static,
    content: impl FnOnce(&mut Ui<'_, M>),
) {
    let section = boxed(section);
    let key = ui.next_key();
    let message = on_toggle(!open);
    ui.group(key, Kind::Column, section_look(), |ui| {
        declare_header(ui, section, open, message);
        if open {
            ui.group(
                WidgetKey::named("$content"),
                Kind::Column,
                content_look(),
                content,
            );
        }
    });
}

/// The header: a button that reports whether the section is open.
#[inline(never)]
fn declare_header<M: 'static>(
    ui: &mut Ui<'_, M>,
    section: Box<Collapsible>,
    open: bool,
    message: M,
) {
    ui.keyed("$header", |ui| {
        let key = ui.next_key();
        ui.push(Element {
            text: section.label.clone(),
            style: Style {
                wrap: TextWrap::None,
                ..section.style.unwrap_or(Style {
                    padding: 8.0,
                    radius: 6.0,
                    ..Style::default()
                })
            },
            enabled: ui.enabled,
            control: Control::Widget(Box::new(DisclosureWidget {
                label: section.label,
                open,
            })),
            ..Element::new(key, Kind::Widget)
        });
        ui.set_handler(Handler::Message(message));
    });
}

/// `section` on the heap: it is in the closure that declares the content, and
/// the frames of that closure and of the functions around it hold it once
/// each, 576 bytes, for every level of nested sections.
#[inline(never)]
fn boxed(section: impl Into<Collapsible>) -> Box<Collapsible> {
    Box::new(section.into())
}

// Built in functions of their own, so that the temporaries of the builder
// chains are not in the frames that are on the stack once for each level of
// nested sections: an unoptimised build keeps each for over half a kilobyte.

/// The section: its header over its content.
#[inline(never)]
fn section_look() -> Style {
    Style::default().gap(4.0)
}

/// The column that holds the content.
#[inline(never)]
fn content_look() -> Style {
    Style::default().padding(8.0).gap(8.0)
}

/// What a declared section header holds between declarations.
#[derive(Clone, Debug, PartialEq)]
struct DisclosureWidget {
    label: String,
    open: bool,
}

impl WidgetKind for DisclosureWidget {
    fn name(&self) -> &'static str {
        "Disclosure"
    }

    fn label(&self) -> Option<&str> {
        Some(&self.label)
    }

    fn expanded(&self) -> Option<bool> {
        Some(self.open)
    }

    fn role(&self) -> Option<Role> {
        Some(Role::Button)
    }

    fn focus_stop(&self) -> bool {
        true
    }

    fn flags(&self) -> WidgetFlags {
        WidgetFlags::TEXT_LEAF
    }

    /// The chevron and the gap to the text.
    fn lead(&self) -> f32 {
        20.0
    }

    /// Right opens a closed section and Left closes an open one, whichever
    /// way the text runs, as they do on a tree row.
    fn key(&self, cx: &mut InputCx<'_>, key: Key) -> Option<bool> {
        match (key, self.open) {
            (Key::ArrowRight, false) | (Key::ArrowLeft, true) => {
                let id = cx.this().id();
                cx.click(id);
                Some(true)
            }
            _ => None,
        }
    }

    /// Filled in the control's colours under the pointer and while pressed,
    /// and not while disabled.
    fn background(
        &self,
        theme: &Theme,
        enabled: bool,
        hovered: bool,
        pressed: bool,
    ) -> Option<Color> {
        if !enabled {
            None
        } else if pressed {
            Some(theme.control_pressed)
        } else if hovered {
            Some(theme.control_hover)
        } else {
            None
        }
    }

    /// A chevron at the start edge: pointing along the line when the section
    /// is closed, which is toward its end, and down when it is open.
    fn paint(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        let (open, color) = (self.open, cx.foreground());
        let content = cx.content_box();
        let rtl = cx.rtl();
        let x = if rtl {
            content.x + content.width - 6.0
        } else {
            content.x + 6.0
        };
        let y = content.y + content.height / 2.0;
        let toward_end = if rtl { -1.0 } else { 1.0 };
        let point = |dx: f32, dy: f32| glassmere_scene::Point {
            x: x + dx,
            y: y + dy,
        };
        let mut path = glassmere_scene::Path::new();
        if open {
            path.move_to(point(-4.5, -2.0))
                .line_to(point(0.0, 2.5))
                .line_to(point(4.5, -2.0));
        } else {
            path.move_to(point(-2.0 * toward_end, -4.5))
                .line_to(point(2.5 * toward_end, 0.0))
                .line_to(point(-2.0 * toward_end, 4.5));
        }
        scene.primitives.push(Primitive::Path {
            path,
            fill: None,
            stroke: Some(glassmere_scene::Stroke {
                width: 1.8,
                color,
                ..glassmere_scene::Stroke::default()
            }),
        });
    }
}
