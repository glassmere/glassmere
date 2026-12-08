//! Toasts: short messages a window shows over its content, their ids and
//! action clicks, and (with the `std` feature) a sender that raises them from
//! other threads.
use alloc::string::String;
use core::time::Duration;
#[cfg(feature = "std")]
use {
    alloc::{boxed::Box, sync::Arc, vec::Vec},
    std::sync::Mutex,
};

/// What a toast is about; it picks the accent colour and how urgently
/// assistive technology announces it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ToastKind {
    /// Neutral news.
    #[default]
    Info,
    /// Something worked.
    Success,
    /// Something needs attention but did not fail.
    Warning,
    /// Announced assertively. `Toast::kind` and `Toast::error` give it eight
    /// seconds in place of the default five.
    Error,
}

/// A short message in the bottom corner of the window at the end of the
/// reading direction. It leaves when its `duration` is up, or stays until it is
/// dismissed when that is `None`.
///
/// Build one with [`Toast::new`] and its relatives, or as a literal that ends
/// with `..Toast::default()`, so that a later release can add a field without
/// breaking it.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct Toast {
    /// What the toast says.
    pub text: String,
    /// Its [`ToastKind`], which picks its accent.
    pub kind: ToastKind,
    /// Label of one button, such as "Undo"; a click sends the message
    /// `Effects::toast_with` was given, once, and dismisses the toast.
    pub action: Option<String>,
    /// Anything the app wants back with the action, for toasts raised where
    /// their `ToastId` is not at hand, such as other threads.
    pub tag: String,
    /// How long it stays once visible; `None` stays until dismissed.
    pub duration: Option<Duration>,
}

impl Default for Toast {
    /// An informational toast with no text that stays for five seconds, as
    /// [`Toast::new`] makes.
    fn default() -> Self {
        Self::new("")
    }
}

impl Toast {
    /// An informational toast that stays for five seconds.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            kind: ToastKind::Info,
            action: None,
            tag: String::new(),
            duration: Some(Duration::from_secs(5)),
        }
    }

    /// A [`ToastKind::Success`] toast.
    pub fn success(text: impl Into<String>) -> Self {
        Self::new(text).kind(ToastKind::Success)
    }

    /// A [`ToastKind::Warning`] toast.
    pub fn warning(text: impl Into<String>) -> Self {
        Self::new(text).kind(ToastKind::Warning)
    }

    /// A [`ToastKind::Error`] toast, announced assertively and shown for
    /// eight seconds.
    pub fn error(text: impl Into<String>) -> Self {
        Self::new(text).kind(ToastKind::Error)
    }

    /// Sets the kind. An error whose duration is the default five seconds gets
    /// eight.
    pub fn kind(mut self, kind: ToastKind) -> Self {
        self.kind = kind;
        if kind == ToastKind::Error && self.duration == Some(Duration::from_secs(5)) {
            self.duration = Some(Duration::from_secs(8));
        }
        self
    }

    /// Something to act on needs time to be read: at least eight seconds.
    pub fn action(mut self, label: impl Into<String>) -> Self {
        self.action = Some(label.into());
        self.duration = self.duration.map(|time| time.max(Duration::from_secs(8)));
        self
    }

    /// Sets [`Toast::tag`].
    pub fn tag(mut self, tag: impl Into<String>) -> Self {
        self.tag = tag.into();
        self
    }

    /// How long the toast stays once it is visible.
    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = Some(duration);
        self
    }

    /// Keeps the toast until the user dismisses it.
    pub fn sticky(mut self) -> Self {
        self.duration = None;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
/// Names one toast of a window: `Context::push_toast` returns it,
/// `Context::dismiss_toast` takes it, and [`ToastAction::id`] carries it.
pub struct ToastId(pub(crate) u64);

/// A toast's action button was clicked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastAction {
    /// Which toast the button belonged to.
    pub id: ToastId,
    /// The toast's [`Toast::tag`].
    pub tag: String,
}

/// Raises toasts in one window from any thread and wakes that window. Get it
/// from `Ui::toast_sender` during a declaration and hand clones to workers.
#[cfg(feature = "std")]
#[derive(Clone)]
pub struct ToastSender {
    pub(crate) inbox: Arc<Mutex<Vec<Toast>>>,
    pub(crate) wake: Arc<Mutex<Box<dyn Fn() + Send>>>,
}

/// How many toasts wait for the window to take them.
#[cfg(feature = "std")]
const MAX_WAITING: usize = 256;

#[cfg(feature = "std")]
impl ToastSender {
    /// Raises `toast` in the window this sender was made for, from any thread.
    /// At most 256 toasts wait for the window to take them; past that the
    /// oldest is dropped. The window's wake function, which
    /// `Context::set_toast_wake` installs, runs on the calling thread.
    pub fn send(&self, toast: Toast) {
        {
            // A worker that panicked while holding the lock must not silence the rest.
            let mut inbox = self
                .inbox
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if inbox.len() >= MAX_WAITING {
                drop(inbox.remove(0));
            }
            inbox.push(toast);
        }
        (self
            .wake
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner))();
    }
}

#[cfg(feature = "std")]
impl core::fmt::Debug for ToastSender {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ToastSender")
    }
}
