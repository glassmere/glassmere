//! Gestures: a photo that fingers move, scale and turn. One finger pans, two
//! pinch and rotate about the point between them, and a pinch on a trackpad
//! or Ctrl with the wheel zooms about the pointer. The mouse pans as well:
//! drag with the primary button, or turn the wheel (with Shift, sideways).
//! A double click or a double tap puts the photo back, as the button does.
//! The two sliders above the photo can be dragged at the same time, one
//! finger each.
use glassmere::UiWidgets;
use glassmere::{
    Align, App, AppOptions, AreaBuilder, Button, Effects, EventArea, GestureBuilder,
    GestureResponse, ImageFit, ImageOptions, Justify, Label, Length, Size, Style, TextWrap,
    Transform, Ui, UiEvent, run,
};

const PHOTO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/dusk.png");
const CANVAS: Size = Size::new(720.0, 440.0);

#[derive(Clone)]
enum Msg {
    Corners(f64),
    Opacity(f64),
    Reset,
    OverCanvas(bool),
    Gesture(GestureResponse),
}

struct Gestures {
    smoke: bool,
    /// Where the photo's centre is, from the canvas centre; its size; its turn.
    x: f32,
    y: f32,
    zoom: f32,
    turn: f32,
    corners: f64,
    opacity: f64,
    taps: u32,
    /// Whether the pointer is over the canvas.
    over: bool,
}

impl Gestures {
    fn reset(&mut self) {
        (self.x, self.y, self.zoom, self.turn) = (0.0, 0.0, 1.0, 0.0);
    }
}

impl App for Gestures {
    type Message = Msg;

    fn update(&mut self, message: Msg, _effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Corners(corners) => self.corners = corners,
            Msg::Opacity(opacity) => self.opacity = opacity,
            Msg::Reset => self.reset(),
            Msg::OverCanvas(over) => self.over = over,
            Msg::Gesture(gesture) => {
                if gesture.changed() {
                    // What was under the fingers stays under them: the photo's
                    // centre is scaled and turned about the point the fingers
                    // came from, and lands relative to where they are.
                    let about = gesture.center.unwrap_or_default();
                    let (cx, cy) = (about.x - CANVAS.width / 2.0, about.y - CANVAS.height / 2.0);
                    let factor = gesture.scale.clamp(0.2 / self.zoom, 8.0 / self.zoom);
                    let (sin, cos) = gesture.rotation.sin_cos();
                    let (dx, dy) = (
                        (self.x - (cx - gesture.pan_x)) * factor,
                        (self.y - (cy - gesture.pan_y)) * factor,
                    );
                    self.x = cx + dx * cos - dy * sin;
                    self.y = cy + dx * sin + dy * cos;
                    self.zoom *= factor;
                    self.turn += gesture.rotation;
                }
                if gesture.tapped.is_some() {
                    self.taps += 1;
                }
                if gesture.double_tapped.is_some() {
                    self.reset();
                }
            }
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        if self.smoke {
            ui.request_redraw();
        }
        let page = Style {
            padding: 24.0,
            gap: 14.0,
            width: Length::Percent(1.0),
            height: Length::Percent(1.0),
            ..Style::default()
        };
        // A scroll view, so that a window smaller than the canvas can reach
        // all of it and what is above it.
        ui.scroll(page, |ui| {
            // A region hears of the pointer and the focus anywhere inside it,
            // whichever of its controls has them.
            let bar = ui.region(Style::default(), |ui| {
                ui.row(Style::default().gap(16.0).wrap_items(true), |ui| {
                    ui.column(Style::default().width(Length::Px(220.0)), |ui| {
                        ui.slider("Corners", self.corners, 0.0..=100.0, 1.0, Msg::Corners);
                    });
                    ui.column(Style::default().width(Length::Px(220.0)), |ui| {
                        ui.slider("Opacity", self.opacity, 0.0..=100.0, 1.0, Msg::Opacity);
                    });
                    ui.button(Button::new("Reset view").on_click(Msg::Reset));
                });
            });
            let hint = if bar.focused() && ui.focus_from_keyboard() {
                "  ·  arrows move a slider"
            } else if bar.hovered() {
                "  ·  drag a slider"
            } else if self.over {
                "  ·  double click to reset"
            } else {
                ""
            };
            ui.label(
                Label::new(format!(
                    "Zoom {:.2}  ·  turned {:.0}°  ·  moved {:.0}, {:.0}  ·  taps {}  ·  \
                     sliders {:.0} / {:.0}{hint}",
                    self.zoom,
                    self.turn.to_degrees(),
                    self.x,
                    self.y,
                    self.taps,
                    self.corners,
                    self.opacity,
                ))
                .style(Style {
                    width: Length::Percent(1.0),
                    wrap: TextWrap::Word,
                    ..Style::default()
                }),
            );

            // Square: an area clips what it holds to its bounds, so a radius
            // would round the fill only and the photo would poke past it.
            let canvas = Style {
                width: Length::Px(CANVAS.width),
                height: Length::Px(CANVAS.height),
                background: Some(ui.theme().surface),
                align_items: Align::Center,
                justify_content: Justify::Center,
                ..Style::default()
            };
            // The gesture area keeps the fingers to itself and reports their
            // double tap; the mouse's double click is heard around it.
            let resets = AreaBuilder::new(EventArea::pointer())
                .on_event(|event| {
                    matches!(event, UiEvent::DoubleClick { .. }).then_some(Msg::Reset)
                })
                .on_hover(Msg::OverCanvas);
            let pans = GestureBuilder::new()
                .mouse_pans(true)
                .on_gesture(Msg::Gesture);
            ui.event_area(Style::default(), resets, |ui| {
                ui.gesture_area(canvas, pans, |ui| {
                    let photo = Style {
                        width: Length::Px(320.0),
                        height: Length::Px(200.0),
                        radius: self.corners as f32,
                        // Never quite gone, so that there is something to find again.
                        opacity: 0.15 + 0.85 * (self.opacity / 100.0) as f32,
                        transform: Transform {
                            translate: (self.x, self.y),
                            scale: (self.zoom, self.zoom),
                            rotate: self.turn.to_degrees(),
                        },
                        ..Style::default()
                    };
                    ui.image_file(
                        PHOTO,
                        ImageOptions::new("Hills at dusk")
                            .fit(ImageFit::Cover)
                            .style(photo),
                    );
                });
            });
        });
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    // `--demo` starts moved, enlarged and turned, for a screenshot.
    let (x, y, zoom, turn) = if std::env::args().any(|arg| arg == "--demo") {
        (60.0f32, -20.0f32, 1.6f32, 0.35f32)
    } else {
        (0.0, 0.0, 1.0, 0.0)
    };
    run(
        AppOptions {
            title: "Glassmere / Gestures".into(),
            size: Size::new(780.0, 640.0),
            frame_limit: smoke.then_some(20),
            ..AppOptions::default()
        },
        Gestures {
            smoke,
            x,
            y,
            zoom,
            turn,
            corners: 10.0,
            opacity: 100.0,
            taps: 0,
            over: false,
        },
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "tests/reachable/mod.rs"]
mod reachable;

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere::{Event, Point, TouchPhase};
    use glassmere_testing::Harness;

    fn gestures(size: Size) -> Harness<Gestures> {
        let mut harness = Harness::app(
            size,
            Gestures {
                smoke: false,
                x: 0.0,
                y: 0.0,
                zoom: 1.0,
                turn: 0.0,
                corners: 10.0,
                opacity: 100.0,
                taps: 0,
                over: false,
            },
        );
        harness.run();
        harness
    }

    #[test]
    fn the_default_window_shows_the_whole_page() {
        let harness = gestures(Size::new(780.0, 640.0));
        let scroll = reachable::scroll(harness.context());
        assert_eq!((scroll.maximum, scroll.maximum_x), (0.0, 0.0));
    }

    #[test]
    fn a_tiny_window_scrolls_to_the_status_and_across_the_whole_canvas() {
        let mut harness = gestures(Size::new(320.0, 240.0));
        assert_eq!(
            reachable::out_of_reach(harness.context()),
            Vec::<String>::new()
        );
        // The canvas keeps its size, which the gesture maths is written for.
        let scroll = reachable::scroll(harness.context());
        assert!(
            scroll.maximum_x >= CANVAS.width - (320.0 - 48.0) - 0.5,
            "{scroll:?}"
        );
        // The status wraps within the window and the controls stack above it.
        let status = harness
            .by_label("Zoom 1.00  ·  turned 0°  ·  moved 0, 0  ·  taps 0  ·  sliders 10 / 100");
        assert!(harness.bounds(status).width <= 320.0 - 48.0 + 0.5);
        reachable::scroll_to_end(&mut harness);
        let canvas = harness.bounds(harness.by_label("Hills at dusk"));
        assert!(
            canvas.y + canvas.height <= 240.0,
            "the photo ends at {}",
            canvas.y + canvas.height
        );
    }

    fn dragged() -> Harness<Gestures> {
        let mut harness = gestures(Size::new(780.0, 640.0));
        let photo = harness.by_label("Hills at dusk");
        let start = harness.center(photo);
        harness.event(Event::pointer_moved(start));
        harness.event(Event::pointer_down());
        harness.event(Event::pointer_moved(Point {
            x: start.x + 40.0,
            y: start.y + 30.0,
        }));
        harness.event(Event::pointer_up());
        harness.run();
        harness
    }

    #[test]
    fn a_mouse_drag_moves_the_photo() {
        let harness = dragged();
        assert_eq!((harness.state().x, harness.state().y), (40.0, 30.0));
        assert_eq!(harness.state().taps, 0);
    }

    #[test]
    fn a_double_click_and_a_double_tap_put_the_photo_back() {
        let click = |_, _| [Event::pointer_down(), Event::pointer_up()];
        let tap = |id, position| {
            [TouchPhase::Started, TouchPhase::Ended].map(|phase| Event::Touch {
                id,
                phase,
                position,
                force: None,
                pen: None,
            })
        };
        let ways: [fn(u64, Point) -> [Event; 2]; 2] = [click, tap];
        for events in ways {
            let mut harness = dragged();
            let at = harness.center(harness.by_label("Hills at dusk"));
            harness.event(Event::pointer_moved(at));
            for (time, x) in [(1, 40.0), (2, 0.0)] {
                for event in events(time, at) {
                    harness.event(event);
                }
                harness.run();
                assert_eq!(harness.state().x, x);
            }
        }
    }
}
