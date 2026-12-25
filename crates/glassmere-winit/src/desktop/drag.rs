//! A drag carried from the window it started in over the application's other
//! windows.

use super::{Desktop, WindowKey};
use crate::application::Application;
use glassmere_core::Event;

/// A drag that has left the window it started in. The pointer stays
/// captured by that window while a button is held, so its events are what
/// carry the payload over the others.
pub(super) struct Crossing {
    source: WindowKey,
    /// The window holding the payload now, if the pointer is over one.
    over: Option<WindowKey>,
    payload: glassmere_core::DragPayload,
}

/// What a window event says about the pointer, which is all the carrying
/// needs to know.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PointerNews {
    Moved,
    Released,
    Nothing,
}

impl Desktop {
    /// Carries a drag that has left its window over the application's other
    /// windows, and finishes it when the button comes up. Called after the
    /// window's own handling, so the source has already seen the event.
    pub(super) fn carry_drag(&mut self, key: WindowKey, news: PointerNews) {
        let escaped = self
            .windows
            .get_mut(&key)
            .is_some_and(|app| std::mem::take(&mut app.drag_escaped));
        let Some(at) = self.windows.get(&key).and_then(Application::screen_pointer) else {
            return;
        };
        if self.crossing.is_none() {
            // Nothing starts unless another window is actually under it.
            if !escaped || self.window_at(at, Some(key)).is_none() {
                return;
            }
            let Some(payload) = self
                .windows
                .get_mut(&key)
                .and_then(|app| app.context.export_drag())
            else {
                return;
            };
            self.crossing = Some(Crossing {
                source: key,
                over: None,
                payload,
            });
        }
        let Some(mut crossing) = self.crossing.take() else {
            return;
        };
        match news {
            PointerNews::Moved => {
                let target = self.window_at(at, None);
                if target != crossing.over {
                    if let Some(old) = crossing.over
                        && let Some(app) = self.windows.get_mut(&old)
                    {
                        app.context.withdraw_drag();
                        app.request_redraw();
                    }
                    if let Some(new) = target
                        && let Some(app) = self.windows.get_mut(&new)
                        && let Some(local) = app.local_pointer(at)
                    {
                        app.context.adopt_drag(crossing.payload.clone(), local);
                        app.request_redraw();
                    }
                    crossing.over = target;
                } else if let Some(over) = target.filter(|over| *over != key)
                    && let Some(app) = self.windows.get_mut(&over)
                    && let Some(local) = app.local_pointer(at)
                {
                    // A window the pointer is merely over has no events of
                    // its own while another holds the pointer, so its moves
                    // come from here. The source window moved itself.
                    app.input(Event::pointer_moved(local));
                }
                self.crossing = Some(crossing);
            }
            PointerNews::Released => {
                let mut dropped = false;
                if let Some(over) = crossing.over
                    && let Some(app) = self.windows.get_mut(&over)
                    && let Some(local) = app.local_pointer(at)
                {
                    dropped = app.context.accepts_drop(local, &crossing.payload);
                    app.input(Event::pointer_up());
                }
                if let Some(source) = self.windows.get_mut(&crossing.source) {
                    source.context.finish_exported_drag(if dropped {
                        glassmere_core::DragOutcome::Dropped
                    } else {
                        glassmere_core::DragOutcome::Cancelled
                    });
                    source.request_redraw();
                }
            }
            PointerNews::Nothing => self.crossing = Some(crossing),
        }
    }

    /// Which window that point on the desktop is inside. Overlapping windows
    /// are not ordered here, so the first match wins.
    fn window_at(&self, at: (f64, f64), except: Option<WindowKey>) -> Option<WindowKey> {
        self.windows
            .iter()
            // A window blocked by a modal dialog takes no drop either.
            .filter(|(key, _)| Some(**key) != except && !self.blocked(**key))
            .find(|(_, app)| app.covers(at))
            .map(|(key, _)| *key)
    }
}
