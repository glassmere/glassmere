//! A busy indicator for work that cannot say how far it is: dots that turn
//! while the work goes on, still when motion is reduced.

use glassmere_core::kernel::Control;
// Needed where `core` lacks the method (the MSRV); unused where `core` has it.
#[cfg(not(feature = "std"))]
#[allow(
    unused_imports,
    reason = "newer compilers have these float methods in `core`; older ones, down to the MSRV, need the trait"
)]
use crate::float::FloatExt as _;
use alloc::boxed::Box;
use alloc::string::String;
use core::time::Duration;
use glassmere_core::Ui;
use glassmere_core::kernel::{Element, Kind};
use glassmere_core::kernel::{PaintCx, WidgetKind};
use glassmere_core::{Length, Role, Style};
use glassmere_scene::{Color, Primitive, Rect, Scene};

/// A busy indicator for work that cannot say how far it is, drawn as dots
/// that turn. `ui.spinner("Loading")` is the short form of
/// `Spinner::new("Loading")`; the label is what a screen reader announces,
/// and is not drawn.
///
/// # Examples
///
/// ```
/// use glassmere_core::Style;
/// use glassmere_widgets::{Spinner, UiWidgets};
/// # use glassmere_core::{Context, MonospaceMeasurer};
/// # use glassmere_scene::Size;
/// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| {
/// let spinner = Spinner::new("Loading").style(Style::default().padding(4.0));
/// ui.spinner(spinner);
/// # });
/// ```
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct Spinner {
    label: String,
    style: Option<Style>,
}

impl Spinner {
    /// A spinner. The label is what a screen reader announces, and is not
    /// drawn.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            style: None,
        }
    }

    /// Replaces the default style, which is 24 square. The smaller side is
    /// the diameter, and the foreground colors the dots.
    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }
}

from_text!(Spinner);

/// A busy indicator: dots that turn while the work goes on, still when
/// motion is reduced. It is read as a progress bar without a value.
#[track_caller]
pub(crate) fn spinner<M: 'static>(ui: &mut Ui<'_, M>, spinner: impl Into<Spinner>) {
    let spinner = spinner.into();
    let key = ui.next_key();
    ui.push(Element {
        style: spinner.style.unwrap_or(Style {
            width: Length::Px(24.0),
            height: Length::Px(24.0),
            ..Style::default()
        }),
        enabled: ui.enabled,
        control: Control::Widget(Box::new(SpinnerWidget {
            label: spinner.label,
        })),
        ..Element::new(key, Kind::Widget)
    });
}

/// What a declared spinner holds between declarations.
#[derive(Clone, Debug, PartialEq)]
struct SpinnerWidget {
    label: String,
}

impl WidgetKind for SpinnerWidget {
    fn name(&self) -> &'static str {
        "Spinner"
    }

    fn label(&self) -> Option<&str> {
        Some(&self.label)
    }

    fn role(&self) -> Option<Role> {
        Some(Role::ProgressBar)
    }

    fn busy(&self) -> bool {
        true
    }

    /// Ten dots on a circle as wide as the smaller side, the one at the head
    /// strongest and the ones behind it fading, a turn every 900 ms.
    fn paint(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        const DOTS: usize = 10;
        let bounds = cx.bounds();
        let diameter = bounds.width.min(bounds.height);
        let dot = (diameter / 6.0).max(1.0);
        let orbit = (diameter - dot) / 2.0;
        let (center_x, center_y) = (
            bounds.x + bounds.width / 2.0,
            bounds.y + bounds.height / 2.0,
        );
        let color = cx.busy_color();
        let head = cx.busy_phase(Duration::from_millis(900)) * DOTS as f32;
        for index in 0..DOTS {
            let angle = index as f32 / DOTS as f32 * core::f32::consts::TAU;
            let behind = (head - index as f32).rem_euclid(DOTS as f32) / DOTS as f32;
            let strength = 1.0 - 0.85 * behind;
            scene.primitives.push(Primitive::Quad {
                rect: Rect {
                    x: center_x + orbit * angle.sin() - dot / 2.0,
                    y: center_y - orbit * angle.cos() - dot / 2.0,
                    width: dot,
                    height: dot,
                },
                color: Color(
                    color.0,
                    color.1,
                    color.2,
                    (f32::from(color.3) * strength) as u8,
                ),
                radius: dot / 2.0,
            });
        }
    }
}
