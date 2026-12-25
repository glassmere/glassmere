//! What reaches a window from winit and the desktop: window events, pointer
//! queries, accessibility requests and the wakeups between them.

use super::Application;
use crate::{RunError, accessibility, input, os_drag, reduced_motion::apply_system_motion};
use glassmere_core::{DragPayload, Event, Modifiers, PointerButton, TextEdit};
use glassmere_scene::Point;
use std::time::Instant;
use winit::{
    dpi::{LogicalPosition, LogicalSize},
    event::{ElementState, Ime, MouseButton, MouseScrollDelta, StartCause, WindowEvent},
    event_loop::ActiveEventLoop,
    keyboard::ModifiersState,
};

/// How far one notch of a mouse wheel that counts in lines scrolls, in
/// logical pixels.
const WHEEL_LINE_PIXELS: f32 = 40.0;

impl Application {
    pub(crate) fn input(&mut self, event: Event) {
        self.offer(event);
    }

    /// The pointer left the window, or a native modal it owns took the
    /// pointer from it: nothing in it is hovered any more.
    pub(crate) fn pointer_left(&mut self) {
        self.pointer_inside = false;
        self.input(Event::PointerLeft);
    }

    /// A mouse button press or release, for event areas and widgets that hear
    /// it, and for the secondary button a request for a context menu once it
    /// is released.
    fn mouse_button(&mut self, state: ElementState, button: MouseButton) {
        let pressed = state == ElementState::Pressed;
        let modifiers = self.held();
        let button = pointer_button(button);
        if pressed {
            // A pointer that left the window and came back to the very spot
            // it left from (a jump by assistive or remote input, or from
            // another window) gets no CursorMoved: winit drops a move to the
            // position it last reported. The context forgot the pointer when
            // it left, so the press would land nowhere. Windows is asked.
            if !self.pointer_inside
                && let Some(at) = self.state.as_ref().and_then(|state| {
                    let at = cursor_position(&state.window, state.scale())?;
                    Some(LogicalPosition::new(at.x, at.y).to_physical(state.scale()))
                })
            {
                self.cursor_moved(at);
            }
            self.input(Event::PointerDown { button, modifiers });
        } else {
            self.input(Event::PointerUp { button, modifiers });
            if button == PointerButton::Secondary {
                self.input(Event::ContextMenu(self.pointer));
            }
        }
    }

    /// The modifiers held, as the context reads them.
    pub(crate) fn held(&self) -> Modifiers {
        modifiers_of(self.modifiers)
    }

    /// Where the pointer is on the desktop, in physical pixels, which is the
    /// only frame of reference two windows share.
    pub(crate) fn screen_pointer(&self) -> Option<(f64, f64)> {
        let state = self.state.as_ref()?;
        let origin = state.window.inner_position().ok()?;
        let scale = state.scale();
        Some((
            f64::from(origin.x) + f64::from(self.pointer.x) * scale,
            f64::from(origin.y) + f64::from(self.pointer.y) * scale,
        ))
    }

    /// That point back in this window's own logical coordinates.
    pub(crate) fn local_pointer(&self, (x, y): (f64, f64)) -> Option<Point> {
        let state = self.state.as_ref()?;
        let origin = state.window.inner_position().ok()?;
        let scale = state.scale();
        Some(Point {
            x: ((x - f64::from(origin.x)) / scale) as f32,
            y: ((y - f64::from(origin.y)) / scale) as f32,
        })
    }

    /// Whether that point is inside this window.
    pub(crate) fn covers(&self, (x, y): (f64, f64)) -> bool {
        let Some(state) = &self.state else {
            return false;
        };
        let Ok(origin) = state.window.inner_position() else {
            return false;
        };
        let size = state.window.inner_size();
        let (left, top) = (f64::from(origin.x), f64::from(origin.y));
        x >= left
            && y >= top
            && x < left + f64::from(size.width)
            && y < top + f64::from(size.height)
    }

    /// Like `input`, and says whether the event was taken.
    fn offer(&mut self, event: Event) -> bool {
        self.sync_clock();
        let recorder = self.options.devtools.then_some(&mut self.recorder);
        let handled = input::deliver(&mut self.context, recorder, event);
        if handled {
            self.request_redraw();
        }
        handled
    }

    /// Tells the source of a system drag how it ended, once that is known.
    fn poll_os_drag(&mut self) {
        use std::sync::mpsc::TryRecvError;
        let outcome = match self
            .os_drag
            .as_ref()
            .map(std::sync::mpsc::Receiver::try_recv)
        {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(Ok(outcome)) => outcome,
            Some(Err(TryRecvError::Disconnected)) => glassmere_core::DragOutcome::Cancelled,
        };
        self.os_drag = None;
        self.context.finish_exported_drag(outcome);
        self.request_redraw();
    }

    /// Notes that this window failed. The desktop decides what that means
    /// for the application, and closes the window.
    pub(super) fn fail(&mut self, error: RunError) {
        self.error = Some(error);
    }

    pub(crate) fn accessibility(
        &mut self,
        event_loop: &ActiveEventLoop,
        event: accesskit_winit::Event,
    ) {
        let Some(state) = &self.state else {
            return;
        };
        if state.window.id() != event.window_id {
            return;
        }
        match event.window_event {
            accesskit_winit::WindowEvent::InitialTreeRequested => {
                self.accessibility_requested = true;
                if let Err(error) = self.redraw(event_loop) {
                    self.fail(error);
                }
            }
            accesskit_winit::WindowEvent::ActionRequested(request) => {
                let focus_window = request.action == accesskit::Action::Focus;
                if accessibility::action(&mut self.context, request, state.scale()) {
                    if focus_window {
                        state.window.focus_window();
                    }
                    self.request_redraw();
                }
            }
            accesskit_winit::WindowEvent::AccessibilityDeactivated => {}
        }
    }

    pub(crate) fn new_events(&mut self, cause: StartCause) {
        self.poll_os_drag();
        if self
            .redraw_asked
            .get()
            .is_some_and(|at| at.elapsed() >= super::UNDRAWN_AFTER)
        {
            self.turn_due.set(true);
        }
        // Whatever woke the loop: input arriving faster than the frames must
        // not hold back the animation.
        if self.frame_due.is_some_and(|at| Instant::now() >= at) {
            self.frame_due = None;
            self.request_redraw();
        }
        if matches!(cause, StartCause::ResumeTimeReached { .. }) {
            if std::mem::take(&mut self.retry_pending) {
                self.request_redraw();
            }
            if self
                .context
                .next_wake()
                .is_some_and(|at| self.started.elapsed() >= at)
            {
                self.request_redraw();
            }
        }
        // By the clock, not by timer wakeups: a window that redraws every frame
        // (an animation) never sleeps, and its files must still be polled.
        let now = Instant::now();
        let (files, rest) = self.follows();
        if files
            && self
                .schedule
                .files_due(now, self.poller.settle_deadline(self.followed_paths()))
        {
            self.schedule.looked_files(now);
            self.poll_followed(now);
        }
        if rest && self.schedule.rest_due(now) {
            self.schedule.looked_rest(now);
            self.poll_rest();
        }
    }

    pub(crate) fn suspended(&mut self) {
        // The window goes with the state, so where it was is saved now.
        self.remember_window();
        self.context.event(Event::FocusLost);
        self.state = None;
    }

    pub(crate) fn window_event(&mut self, event_loop: &ActiveEventLoop, event: WindowEvent) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        if let Some(adapter) = &mut state.accessibility {
            adapter.process_event(&state.window, &event);
        }
        // The compositor's answer to the frame going off is the first other
        // size. A size the user makes is theirs.
        match event {
            WindowEvent::Resized(size) => {
                if let Some(kept) = self.frame_kept
                    && let Some(kept) =
                        size_after_frame_off(kept, size.to_logical(state.window.scale_factor()))
                {
                    self.frame_kept = None;
                    if !state.window.is_maximized() {
                        #[expect(
                            clippy::let_underscore_must_use,
                            reason = "Wayland applies the size at once"
                        )]
                        let _ = state.window.request_inner_size(kept);
                    }
                }
            }
            WindowEvent::MouseInput { .. } => self.frame_kept = None,
            _ => {}
        }
        match event {
            WindowEvent::CloseRequested => self.close_asked = true,
            // Another client destroyed the window (`xdotool windowclose` on
            // X11). winit 0.30 panics when asked about a destroyed window, so
            // it goes now, before anything asks, and the app is not asked.
            WindowEvent::Destroyed => {
                self.state = None;
                self.close_requested = true;
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if matches!(event, WindowEvent::ScaleFactorChanged { .. }) {
                    self.view.invalidate();
                }
                self.accessibility_requested = true;
                state.resize();
                state.window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                if let Err(error) = self.redraw(event_loop) {
                    self.fail(error);
                }
            }
            WindowEvent::Occluded(false) => state.window.request_redraw(),
            WindowEvent::ThemeChanged(theme) => {
                state.window.request_redraw();
                // On Windows a contrast theme going on or off can come as this.
                self.contrast.take(&mut self.context);
                self.system_theme(Some(theme));
            }
            WindowEvent::Focused(focused) => self.focus_changed(focused),
            WindowEvent::CursorMoved { position, .. } => self.cursor_moved(position),
            // winit 0.30 carries no drop position and Windows sends no
            // CursorMoved during an OLE drag, so Windows is asked where the
            // cursor is. Elsewhere this uses the last known pointer.
            WindowEvent::DroppedFile(path) => {
                let position =
                    cursor_position(&state.window, state.scale()).unwrap_or(self.pointer);
                self.input(Event::DropAt {
                    position,
                    payload: DragPayload::Files(vec![path]),
                });
            }
            WindowEvent::CursorLeft { .. } => self.pointer_left(),
            // Trackpad gestures, which winit reports on macOS only.
            WindowEvent::PinchGesture { delta, .. } => {
                self.input(Event::Zoom(1.0 + delta as f32));
            }
            // winit counts counterclockwise degrees; the core clockwise radians.
            WindowEvent::RotationGesture { delta, .. } => {
                self.input(Event::Rotate(-delta.to_radians()));
            }
            // Fingers and pens. Windows does not repeat them as mouse events
            // once winit has taken the pointer messages.
            WindowEvent::Touch(touch) => self.touched(touch),
            WindowEvent::MouseWheel { delta, .. } => self.wheel(delta),
            WindowEvent::MouseInput { state, button, .. } => self.mouse_button(state, button),
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            // Focus synchronization reports already-held keys as synthetic
            // presses. They must not type characters or activate controls.
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                self.keyboard(event);
            }
            WindowEvent::Ime(ime) => match ime {
                Ime::Enabled => {
                    state.ime_enabled = true;
                    state.window.request_redraw();
                }
                Ime::Disabled => {
                    state.ime_enabled = false;
                    self.input(Event::Text(TextEdit::CancelComposition));
                }
                Ime::Preedit(text, selection) => {
                    self.input(Event::Text(TextEdit::Preedit { text, selection }));
                }
                Ime::Commit(text) => self.input(Event::Text(TextEdit::Commit(text))),
            },
            _ => {}
        }
    }

    /// The window gained or lost the keyboard focus.
    fn focus_changed(&mut self, focused: bool) {
        let Some(state) = &self.state else {
            return;
        };
        if !focused {
            self.modifiers = ModifiersState::empty();
        }
        if focused {
            // The setting may have changed while another window had
            // focus. The host asked for it in the background when the
            // focus event came in (`desktop.rs`); this takes what is
            // known now.
            apply_system_motion(
                &mut self.context,
                &mut self.motion_seen,
                self.options.reduced_motion,
            );
            self.contrast.take(&mut self.context);
            // Windows is asked on the spot; the next frame applies it.
            let (seen, text) = super::system_text(self.text_follows);
            self.text_seen = seen;
            if self.system_text != text {
                self.system_text = text;
                state.window.request_redraw();
            }
        }
        if input::window_focus(&mut self.context, &mut self.restore_focus, focused) {
            self.request_redraw();
            if !focused {
                // What a field sends when it is left comes before the press
                // on another window that took the focus: that window may be
                // drawn first, and what was typed is for what it shows still.
                self.turn();
                self.turn_while(|context| context.event_waits(&Event::FocusLost));
            }
        }
    }

    /// The pointer moved over the window.
    fn cursor_moved(&mut self, position: winit::dpi::PhysicalPosition<f64>) {
        let Some(state) = &self.state else {
            return;
        };
        let position = position.to_logical::<f32>(state.scale());
        self.pointer = Point {
            x: position.x,
            y: position.y,
        };
        let size = state.window.inner_size().to_logical::<f32>(state.scale());
        let outside = position.x < 0.0
            || position.y < 0.0
            || position.x >= size.width
            || position.y >= size.height;
        self.pointer_inside = !outside;
        self.input(Event::PointerMoved {
            position: self.pointer,
            modifiers: self.held(),
        });
        // A drag that leaves the window becomes the system's, if the
        // platform can carry its payload; otherwise it stays ours and
        // may still come back.
        if outside && self.os_drag.is_none() && self.context.dragging().is_some() {
            let exported = self
                .state
                .as_ref()
                .and_then(|state| os_drag::start(&state.window, self.context.dragging()?));
            if let Some(done) = exported {
                self.context.export_drag();
                self.os_drag = Some(done);
                self.poll_os_drag();
            } else {
                // Another window of this application may be under the
                // pointer. Only the desktop knows where they are.
                self.drag_escaped = true;
            }
        }
    }

    /// A finger or a pen touched, moved on or left the window.
    fn touched(&mut self, touch: winit::event::Touch) {
        let Some(state) = &self.state else {
            return;
        };
        let position = touch.location.to_logical::<f32>(state.scale());
        self.input(Event::Touch {
            id: touch.id,
            phase: match touch.phase {
                winit::event::TouchPhase::Started => glassmere_core::TouchPhase::Started,
                winit::event::TouchPhase::Moved => glassmere_core::TouchPhase::Moved,
                winit::event::TouchPhase::Ended => glassmere_core::TouchPhase::Ended,
                winit::event::TouchPhase::Cancelled => glassmere_core::TouchPhase::Cancelled,
            },
            position: Point {
                x: position.x,
                y: position.y,
            },
            force: touch.force.map(|force| force.normalized() as f32),
            // winit reports no tilt or barrel button in 0.30.
            pen: None,
        });
    }

    /// The wheel turned: a scroll, or a zoom with Ctrl.
    fn wheel(&mut self, delta: MouseScrollDelta) {
        let Some(state) = &self.state else {
            return;
        };
        let (mut delta_x, mut delta_y) = match delta {
            MouseScrollDelta::LineDelta(x, y) => (-x * WHEEL_LINE_PIXELS, -y * WHEEL_LINE_PIXELS),
            MouseScrollDelta::PixelDelta(position) => {
                let scale = state.scale();
                (-(position.x / scale) as f32, -(position.y / scale) as f32)
            }
        };
        // Ctrl with the wheel zooms a gesture area, and so does a
        // pinch on a Windows touchpad, which arrives as exactly that.
        // One notch is a tenth. Elsewhere the wheel scrolls as usual.
        if self.modifiers.control_key()
            && delta_y != 0.0
            && self.offer(Event::Zoom((-delta_y / 400.0).exp()))
        {
            return;
        }
        // Shift turns a plain wheel into a sideways one.
        if self.modifiers.shift_key() && delta_x == 0.0 {
            (delta_x, delta_y) = (delta_y, 0.0);
        }
        self.input(Event::Scroll {
            delta_x,
            delta_y,
            modifiers: self.held(),
        });
    }
}

/// Where the cursor is in a window's logical coordinates, where the platform
/// can be asked.
#[cfg(windows)]
fn cursor_position(window: &winit::window::Window, scale: f64) -> Option<Point> {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|handle| handle.as_raw())
    else {
        return None;
    };
    let (x, y) = glassmere_win32::cursor_position(isize::from(handle.hwnd))?;
    let scale = scale as f32;
    Some(Point {
        x: x as f32 / scale,
        y: y as f32 / scale,
    })
}

#[cfg(not(windows))]
fn cursor_position(_: &winit::window::Window, _: f64) -> Option<Point> {
    None
}

/// A winit mouse button as the context names it.
fn pointer_button(button: MouseButton) -> PointerButton {
    match button {
        MouseButton::Left => PointerButton::Primary,
        MouseButton::Right => PointerButton::Secondary,
        MouseButton::Middle => PointerButton::Middle,
        MouseButton::Back => PointerButton::Back,
        MouseButton::Forward => PointerButton::Forward,
        MouseButton::Other(number) => PointerButton::Other(number),
    }
}

/// The winit modifier state as the context names it.
pub(crate) fn modifiers_of(state: ModifiersState) -> Modifiers {
    Modifiers {
        control: state.control_key(),
        alt: state.alt_key(),
        shift: state.shift_key(),
        super_key: state.super_key(),
    }
}

/// The client size to ask for again when the compositor answers a frame that
/// went off with another size: `KWin` keeps the frame's outer size and so hands
/// the window its title bar's height as well.
fn size_after_frame_off(kept: LogicalSize<u32>, got: LogicalSize<u32>) -> Option<LogicalSize<u32>> {
    (got != kept).then_some(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_modifier_lands_in_its_own_field() {
        let only = |state, expected: Modifiers| assert_eq!(modifiers_of(state), expected);
        only(ModifiersState::empty(), Modifiers::default());
        only(
            ModifiersState::CONTROL,
            Modifiers {
                control: true,
                ..Modifiers::default()
            },
        );
        only(
            ModifiersState::ALT,
            Modifiers {
                alt: true,
                ..Modifiers::default()
            },
        );
        only(
            ModifiersState::SHIFT,
            Modifiers {
                shift: true,
                ..Modifiers::default()
            },
        );
        only(
            ModifiersState::SUPER,
            Modifiers {
                super_key: true,
                ..Modifiers::default()
            },
        );
    }

    #[test]
    fn a_frame_that_went_off_gives_back_the_room_the_compositor_added() {
        let kept = LogicalSize::new(640, 460);
        // KWin keeps the frame's outer size: its 36 px title bar stays.
        let kwin = LogicalSize::new(640, 496);
        assert_eq!(size_after_frame_off(kept, kwin), Some(kept));
        // Before that answer the window reports the size it kept.
        assert_eq!(size_after_frame_off(kept, kept), None);
    }

    #[test]
    fn mouse_buttons_keep_their_names() {
        assert_eq!(pointer_button(MouseButton::Left), PointerButton::Primary);
        assert_eq!(pointer_button(MouseButton::Right), PointerButton::Secondary);
        assert_eq!(pointer_button(MouseButton::Middle), PointerButton::Middle);
        assert_eq!(pointer_button(MouseButton::Back), PointerButton::Back);
        assert_eq!(pointer_button(MouseButton::Forward), PointerButton::Forward);
        assert_eq!(
            pointer_button(MouseButton::Other(9)),
            PointerButton::Other(9)
        );
    }
}
