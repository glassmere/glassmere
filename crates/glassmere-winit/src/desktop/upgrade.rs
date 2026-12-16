//! An adaptive application's move from the CPU renderer to the GPU. Surfaces
//! are made and configured on the event loop's thread, the only one the window
//! system answers; the device, its pipelines and the fonts are made on a
//! thread of their own while the windows go on painting on the CPU.

use super::{Desktop, MAIN, MAIN_KEY, WindowKey};
use crate::{
    Result, RunError,
    application::{Application, equip, set_up_gpu},
    graphics::{self, Demand, GraphicsBackend, GraphicsOptions},
    window::{
        GpuRouting, Painter, SharedRenderer, WindowState, gpu_surfaces, instance_and_surface,
        open_device, srgb_format,
    },
};
use glassmere_render_wgpu::{Pipelines, Renderer, TextSystem};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender, TryRecvError},
    },
    thread::JoinHandle,
};
use winit::{event_loop::ActiveEventLoop, window::Window};

/// How far the application has got towards a device.
pub(super) enum Upgrade {
    /// No window has needed one.
    Unneeded,
    Making(Making),
    /// Made, or not to be had: there is no second attempt and no way back.
    Over,
}

/// A device on its way.
pub(super) struct Making {
    /// The main window, which lasts as long as the application: the surface
    /// the adapter is asked for is its.
    window: Arc<Window>,
    backend: wgpu::Backends,
    /// The backends not tried yet.
    backends: std::vec::IntoIter<wgpu::Backends>,
    failures: Vec<String>,
    made: Receiver<std::result::Result<Made, String>>,
    thread: JoinHandle<()>,
}

/// What the thread hands back.
struct Made {
    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: Pipelines,
    text: TextSystem,
}

/// What takes the time.
async fn make(
    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    options: &GraphicsOptions,
) -> Result<Made> {
    let (adapter, device, queue) = open_device(&instance, &surface, options).await?;
    let format = srgb_format(&surface, &adapter)?;
    let pipelines = graphics::checked(&device, || Pipelines::new(&device, format))
        .await
        .map_err(RunError::Graphics)?;
    Ok(Made {
        instance,
        surface,
        adapter,
        device,
        queue,
        pipelines,
        text: TextSystem::default(),
    })
}

/// Sends what `make` returns and wakes the loop, also when `make` panics: the
/// loop then finds the channel closed and tries the next backend, instead of
/// waiting for input to find that out.
fn deliver<T>(send: Sender<T>, wake: impl FnMut(), make: impl FnOnce() -> T) {
    struct OnDrop<F: FnMut()>(F);
    impl<F: FnMut()> Drop for OnDrop<F> {
        fn drop(&mut self) {
            (self.0)();
        }
    }
    let _wake = OnDrop(wake);
    // Dropped before `_wake`: a panic closes the channel before the wake.
    let send = send;
    // Nothing is received only when the application is ending.
    send.send(make()).ok();
}

impl Making {
    /// Waits for the thread as the application ends: a process that exits
    /// while a driver is starting can crash in it.
    pub(super) fn wait(self) {
        self.window.set_visible(false);
        // A panic in it has been printed, and there is nothing left to do.
        drop(self.thread.join());
    }
}

impl Desktop {
    pub(super) fn main_key(&self) -> WindowKey {
        self.app_windows.get(&MAIN).copied().unwrap_or(MAIN_KEY)
    }

    fn main_window(&self) -> Option<&Arc<Window>> {
        let app = self.windows.get(&self.main_key())?;
        Some(&app.state.as_ref()?.window)
    }

    /// Takes the next step towards the GPU, if there is one to take.
    pub(super) fn follow_upgrade(&mut self, event_loop: &ActiveEventLoop) {
        self.upgrade = match std::mem::replace(&mut self.upgrade, Upgrade::Over) {
            Upgrade::Unneeded => self.start_if_wanted(event_loop),
            Upgrade::Making(making) => self.advance(event_loop, making),
            Upgrade::Over => Upgrade::Over,
        };
    }

    fn start_if_wanted(&self, event_loop: &ActiveEventLoop) -> Upgrade {
        let wanted = self
            .windows
            .values()
            .filter_map(|app| app.state.as_ref()?.demand.as_ref())
            .any(Demand::wanted);
        match self.main_window().filter(|_| wanted) {
            Some(window) => {
                let backends = self
                    .graphics
                    .candidates(wgpu::Instance::enabled_backend_features(), None);
                self.try_next(event_loop, window.clone(), backends.into_iter(), Vec::new())
            }
            None => Upgrade::Unneeded,
        }
    }

    /// Sets the next backend on its way, or gives up.
    fn try_next(
        &self,
        event_loop: &ActiveEventLoop,
        window: Arc<Window>,
        mut backends: std::vec::IntoIter<wgpu::Backends>,
        mut failures: Vec<String>,
    ) -> Upgrade {
        for backend in backends.by_ref() {
            let started = instance_and_surface(&window, event_loop, backend)
                .map_err(|error| error.to_string())
                .and_then(|(instance, surface)| {
                    let (send, made) = mpsc::channel();
                    let (options, wake) = (self.graphics.clone(), self.wake.clone());
                    std::thread::Builder::new()
                        .name("glassmere gpu".into())
                        .spawn(move || {
                            let wake = move || {
                                wake.wake();
                            };
                            deliver(send, wake, move || {
                                pollster::block_on(make(instance, surface, &options))
                                    .map_err(|error| error.to_string())
                            });
                        })
                        .map(|thread| (made, thread))
                        .map_err(|error| error.to_string())
                });
            match started {
                Ok((made, thread)) => {
                    return Upgrade::Making(Making {
                        window,
                        backend,
                        backends,
                        failures,
                        made,
                        thread,
                    });
                }
                Err(error) => failures.push(format!("{backend:?}: {error}")),
            }
        }
        crate::report(format_args!(
            "glassmere: no graphics backend could be started ({}). Staying on the CPU renderer.",
            failures.join("; ")
        ));
        Upgrade::Over
    }

    fn advance(&mut self, event_loop: &ActiveEventLoop, making: Making) -> Upgrade {
        let made = match making.made.try_recv() {
            Err(TryRecvError::Empty) => return Upgrade::Making(making),
            Ok(made) => made,
            Err(TryRecvError::Disconnected) => Err("the thread making the device stopped".into()),
        };
        // A suspension dropped the window the device was made for.
        if !self
            .main_window()
            .is_some_and(|window| Arc::ptr_eq(window, &making.window))
        {
            return Upgrade::Unneeded;
        }
        match made.and_then(|made| self.switch(made).map_err(|error| error.to_string())) {
            Ok(()) => {
                // Windows made from here on start where these are now.
                self.graphics.backend = GraphicsBackend::Auto;
                Upgrade::Over
            }
            Err(error) => {
                let mut failures = making.failures;
                failures.push(format!("{:?}: {error}", making.backend));
                self.try_next(event_loop, making.window, making.backends, failures)
            }
        }
    }

    /// Moves every window that waits for the device to it. An error leaves
    /// them all where they were.
    fn switch(&mut self, made: Made) -> Result<()> {
        let key = self.main_key();
        let Some(mut main) = self.windows.remove(&key) else {
            return Ok(());
        };
        let switched = self.switch_main(&mut main, made);
        if switched.is_ok()
            && let Some(source) = &main.state
        {
            for app in self.windows.values_mut() {
                let Some(state) = app.state.as_mut().filter(|state| state.demand.is_some()) else {
                    continue;
                };
                match WindowState::sharing(state.window.clone(), source) {
                    Ok(fresh) => {
                        state.take_graphics(fresh);
                        // Each window's own drawing, as when it opened.
                        set_up_gpu(state, &app.options);
                    }
                    Err(error) => crate::report(format_args!(
                        "glassmere: a window stays on the CPU renderer: {error}"
                    )),
                }
                app.request_redraw();
            }
        }
        self.windows.insert(key, main);
        switched
    }

    /// The first window to move: it configures the device's first surface and
    /// gets the renderer the others will share.
    fn switch_main(&self, main: &mut Application, made: Made) -> Result<()> {
        let Some(state) = main.state.as_mut() else {
            return Ok(());
        };
        let (surfaces, _) = gpu_surfaces(
            &state.window,
            made.instance,
            made.adapter,
            made.device.clone(),
            made.queue.clone(),
            made.surface,
            &self.graphics,
            &self.wake,
        )?;
        let renderer =
            Renderer::with_pipelines(&made.device, &made.queue, made.pipelines, made.text);
        #[cfg(target_os = "macos")]
        state.blank_cpu_surface();
        state.surfaces = surfaces;
        state.renderer = Rc::new(RefCell::new(SharedRenderer {
            renderer: Painter::Gpu(Box::new(renderer)),
            window: None,
            gpu: GpuRouting::default(),
        }));
        state.pending_scene = true;
        state.demand = None;
        equip(state, &main.options);
        main.request_redraw();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{deliver, mpsc};

    #[test]
    fn the_loop_is_woken_once_the_result_is_there_also_when_making_it_panics() {
        for panics in [false, true] {
            let (send, made) = mpsc::channel();
            let (woke, seen) = mpsc::channel();
            let thread = std::thread::spawn(move || {
                // What the loop would find if it looked at once.
                let wake = move || woke.send(made.try_recv()).unwrap();
                deliver(send, wake, move || {
                    assert!(!panics, "a driver that panics");
                    7
                });
            });
            assert_eq!(thread.join().is_err(), panics);
            let expected = if panics {
                Err(mpsc::TryRecvError::Disconnected)
            } else {
                Ok(7)
            };
            assert_eq!(seen.try_recv(), Ok(expected), "panics: {panics}");
        }
    }
}
