//! The error `run` returns.

#[cfg(feature = "gpu")]
use glassmere_render_wgpu::RenderError;
use std::{error::Error, fmt};

/// Why [`run`](crate::run) or [`run_with`](crate::run_with) stopped with an
/// error instead of running the application to its end.
#[derive(Debug)]
#[non_exhaustive]
pub enum RunError {
    /// The OS event loop could not be created, or ended with an error.
    EventLoop(Box<dyn Error + Send + Sync>),
    /// The OS refused a window.
    Window(Box<dyn Error + Send + Sync>),
    /// wgpu failed to set up graphics for a window: the surface, the adapter or the
    /// device.
    Gpu(Box<dyn Error + Send + Sync>),
    /// No graphics could be set up, or a window cannot present through the ones
    /// that were; the text says why.
    Graphics(String),
    /// A frame could not be rendered.
    #[cfg(feature = "gpu")]
    Render(RenderError),
    /// The stylesheet could not be loaded; the text says why.
    Stylesheet(String),
}

impl RunError {
    pub(crate) fn event_loop(error: impl Error + Send + Sync + 'static) -> Self {
        Self::EventLoop(Box::new(error))
    }

    #[cfg(feature = "gpu")]
    pub(crate) fn gpu(error: impl Error + Send + Sync + 'static) -> Self {
        Self::Gpu(Box::new(error))
    }
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EventLoop(error) => write!(f, "event loop: {error}"),
            Self::Window(error) => write!(f, "window: {error}"),
            Self::Gpu(error) => write!(f, "graphics: {error}"),
            Self::Graphics(text) | Self::Stylesheet(text) => f.write_str(text),
            #[cfg(feature = "gpu")]
            Self::Render(error) => error.fmt(f),
        }
    }
}

impl Error for RunError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::EventLoop(error) | Self::Window(error) | Self::Gpu(error) => Some(error.as_ref()),
            #[cfg(feature = "gpu")]
            Self::Render(error) => Some(error),
            Self::Graphics(_) | Self::Stylesheet(_) => None,
        }
    }
}

#[cfg(feature = "gpu")]
impl From<RenderError> for RunError {
    fn from(error: RenderError) -> Self {
        Self::Render(error)
    }
}
