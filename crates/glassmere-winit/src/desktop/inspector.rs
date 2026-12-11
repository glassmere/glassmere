//! The inspector window: the application it runs as, its view, and what the
//! desktop does to open it, feed it its target and apply what it asks.

use super::{Desktop, View, WindowKey};
use crate::{AppOptions, Declare};
use glassmere_core::{App, AppDriver, Context, Effects, FrameStats, Pacing, Ui};
use glassmere_devtools::{
    ExportStatus, Inspector, InspectorModel, InspectorMsg, InspectorResponse,
};
use glassmere_render_wgpu::TextSystem;
use glassmere_scene::Size;
use std::{cell::RefCell, rc::Rc};
use winit::event_loop::ActiveEventLoop;

struct InspectorShared {
    inspector: Inspector,
    model: InspectorModel,
    response: InspectorResponse,
}

/// The inspector's window as an application: its messages are
/// `InspectorMsg`, and what it asks of the inspected window collects in the
/// shared response.
struct InspectorApp {
    shared: Rc<RefCell<InspectorShared>>,
}

impl App for InspectorApp {
    type Message = InspectorMsg;

    fn update(&mut self, message: InspectorMsg, _: &mut Effects<'_, InspectorMsg>) {
        let shared = &mut *self.shared.borrow_mut();
        let response = shared.inspector.update(message, &shared.model);
        shared.response.export_csv |= response.export_csv;
        shared.response.focus = response.focus.or(shared.response.focus);
    }

    fn view(&self, ui: &mut Ui<'_, InspectorMsg>) {
        let shared = self.shared.borrow();
        shared.inspector.view(ui, &shared.model);
    }
}

/// The inspector window's declaration. The model is replaced before every
/// frame, so its view is always due.
struct InspectorView {
    app: InspectorApp,
    driver: AppDriver<InspectorMsg>,
    pacing: Pacing,
}

impl Declare for InspectorView {
    fn frame(&mut self, context: &mut Context, size: Size, text: &mut TextSystem) -> FrameStats {
        let (messages, _) = self.driver.batch(&mut self.app, context);
        self.pacing.invalidate();
        self.driver.declare(
            &self.app,
            context,
            size,
            text,
            None,
            &mut self.pacing,
            messages,
        )
    }

    fn hot_state(&mut self, _: &mut Context, _: Size, _: &mut TextSystem) -> String {
        String::new()
    }
}

pub(super) struct InspectorLink {
    target: WindowKey,
    shared: Rc<RefCell<InspectorShared>>,
}

impl Desktop {
    pub(super) fn inspector_of(&self, target: WindowKey) -> Option<WindowKey> {
        self.inspectors
            .iter()
            .find(|(_, link)| link.target == target)
            .map(|(key, _)| *key)
    }

    pub(super) fn sync_inspectors(&mut self, event_loop: &ActiveEventLoop) {
        // A closed inspector window releases its target's overlay.
        let closed: Vec<_> = self
            .inspectors
            .keys()
            .filter(|key| !self.windows.contains_key(key))
            .copied()
            .collect();
        for key in closed {
            let link = self.inspectors.remove(&key).unwrap();
            if let Some(target) = self.windows.get_mut(&link.target) {
                target.set_overlay(Vec::new());
            }
        }
        // An inspector does not outlive its target.
        let orphaned: Vec<_> = self
            .inspectors
            .iter()
            .filter(|(_, link)| !self.windows.contains_key(&link.target))
            .map(|(key, _)| *key)
            .collect();
        for key in orphaned {
            self.inspectors.remove(&key);
            self.windows.remove(&key);
        }
        let requested: Vec<_> = self
            .windows
            .iter_mut()
            .filter_map(|(key, app)| std::mem::take(&mut app.inspector_requested).then_some(*key))
            .collect();
        for target in requested {
            if self.inspectors.contains_key(&target) {
                continue;
            }
            match self.inspector_of(target) {
                Some(existing) => {
                    if let Some(state) = self
                        .windows
                        .get(&existing)
                        .and_then(|app| app.state.as_ref())
                    {
                        state.window.focus_window();
                    }
                }
                None => self.open_inspector(event_loop, target),
            }
        }
    }

    fn open_inspector(&mut self, event_loop: &ActiveEventLoop, target: WindowKey) {
        let Some(app) = self.windows.get(&target) else {
            return;
        };
        let options = AppOptions {
            title: format!("Inspector · {}", app.options.title),
            size: Size::new(760.0, 820.0),
            frame_limit: app.options.frame_limit,
            devtools: false,
            ..AppOptions::default()
        };
        let shared = Rc::new(RefCell::new(InspectorShared {
            inspector: Inspector::default(),
            model: InspectorModel::default(),
            response: InspectorResponse::default(),
        }));
        let view: View = Box::new(InspectorView {
            app: InspectorApp {
                shared: shared.clone(),
            },
            driver: AppDriver::new(|| true),
            pacing: Pacing::default(),
        });
        let key = self.allocate_key();
        if self.open(event_loop, key, options, view, None) {
            self.inspectors
                .insert(key, InspectorLink { target, shared });
            self.refresh_inspector(key);
        }
    }

    /// Copies the target's current tree and history before the inspector declares.
    pub(super) fn refresh_inspector(&self, key: WindowKey) {
        let Some(link) = self.inspectors.get(&key) else {
            return;
        };
        let (Some(target), Some(own)) = (self.windows.get(&link.target), self.windows.get(&key))
        else {
            return;
        };
        let mut shared = link.shared.borrow_mut();
        let export = shared.model.export.take();
        let viewport = shared.model.viewport;
        shared.model = InspectorModel::capture(
            &target.context,
            &target.options.title,
            target.logical_size,
            &target.recorder,
        );
        shared.model.viewport = if own.logical_size.width > 0.0 {
            own.logical_size
        } else {
            viewport
        };
        shared.model.export = export;
        let shared = &mut *shared;
        shared.inspector.sync(&shared.model);
    }

    /// Applies the inspector's overlay and requests to its target after it declared.
    pub(super) fn apply_inspector(&mut self, key: WindowKey) {
        let Some(link) = self.inspectors.get(&key) else {
            return;
        };
        let target_key = link.target;
        let (overlay, response) = {
            let mut shared = link.shared.borrow_mut();
            let overlay = shared.inspector.overlay(&shared.model);
            (overlay, std::mem::take(&mut shared.response))
        };
        let Some(target) = self.windows.get_mut(&target_key) else {
            return;
        };
        target.set_overlay(overlay);
        if let Some(id) = response.focus
            && target.context.action(id, glassmere_core::Action::Focus)
        {
            target.request_redraw();
        }
        if response.export_csv {
            let path = std::env::current_dir()
                .unwrap_or_default()
                .join(format!("glassmere-frames-{}.csv", target_key.0));
            let written = match std::fs::write(&path, target.recorder.csv()) {
                Ok(()) => ExportStatus::Written(path),
                Err(error) => ExportStatus::Failed(error.to_string()),
            };
            link.shared.borrow_mut().model.export = Some(written);
            if let Some(state) = self.windows.get(&key).and_then(|app| app.state.as_ref()) {
                state.window.request_redraw();
            }
        }
    }
}
