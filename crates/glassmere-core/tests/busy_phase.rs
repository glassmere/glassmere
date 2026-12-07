//! A busy indicator asks the kernel how far through its loop the clock is.

use glassmere_core::kernel::{Control, Element, Kind, PaintCx, WidgetKind};
use glassmere_core::{App, AppDriver, Context, Effects, Length, MonospaceMeasurer, Style, Ui};
use glassmere_scene::{Scene, Size};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// What `busy_phase` answered while the widget painted, as `f32` bits; all ones until it did.
static PHASE: AtomicU32 = AtomicU32::new(u32::MAX);

/// Asks for the phase of a loop that takes no time.
#[derive(Clone, Debug, PartialEq)]
struct EmptyLoop;

impl WidgetKind for EmptyLoop {
    fn busy(&self) -> bool {
        true
    }

    fn paint(&self, cx: &PaintCx<'_>, _scene: &mut Scene) {
        PHASE.store(cx.busy_phase(Duration::ZERO).to_bits(), Ordering::SeqCst);
    }
}

struct Page;

impl App for Page {
    type Message = ();

    fn update(&mut self, (): (), _: &mut Effects<'_, ()>) {}

    fn view(&self, ui: &mut Ui<'_, ()>) {
        let key = ui.next_key();
        ui.push(Element {
            style: Style::default()
                .width(Length::Px(24.0))
                .height(Length::Px(24.0)),
            control: Control::Widget(Box::new(EmptyLoop)),
            ..Element::new(key, Kind::Spinner)
        });
    }
}

#[test]
fn a_loop_of_no_length_stands_at_its_start() {
    let mut context = Context::new();
    context.set_now(Duration::from_millis(10));
    AppDriver::new(|| true).frame(
        &mut Page,
        &mut context,
        Size::new(100.0, 100.0),
        &mut MonospaceMeasurer,
    );
    assert_eq!(f32::from_bits(PHASE.load(Ordering::SeqCst)), 0.0);
}
