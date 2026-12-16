//! A window whose graphics were lost: making them again, and giving the new
//! renderer what the application had given the old one.

use super::Application;
use crate::{
    AppOptions, Result,
    window::{Painter, WindowState},
};
use winit::event_loop::ActiveEventLoop;

impl Application {
    /// Replaces the window's lost graphics; see `WindowState::recover`.
    pub(super) fn recover_gpu(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let Some(state) = self.state.as_mut() else {
            return Ok(());
        };
        state.recover(event_loop, &self.options.graphics, &self.wake)?;
        equip(state, &self.options);
        state.window.request_redraw();
        Ok(())
    }
}

/// The application's fonts and its own GPU drawing, which `Desktop::attach`
/// gives the renderer of the first window and a recovered window needs again
/// on its new one.
pub(crate) fn equip(state: &WindowState, options: &AppOptions) {
    let mut shared = state.renderer.borrow_mut();
    for font in &options.fonts {
        shared.renderer.text_system().add_font(font);
    }
    if let Some(setup) = &options.gpu
        && let Painter::Gpu(renderer) = &mut shared.renderer
        && let Ok(mut setup) = setup.0.lock()
    {
        setup(renderer);
    }
}
