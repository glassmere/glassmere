//! Declares the toast stack. The context declares it after the
//! application's view; what the toast buttons did goes back in a
//! `ToastOutbox`, which the context applies after the declaration.

use super::*;
#[cfg(feature = "std")]
use crate::ToastSender;
use crate::{Align, Effect, Length, Theme, Toast, ToastId, ToastKind, Transition};
use alloc::format;
use alloc::vec::Vec;
use glassmere_scene::{Color, TextWrap};

/// What a declaration did with toasts; applied by the context afterwards.
#[derive(Default)]
pub(crate) struct ToastOutbox {
    pub raised: Vec<(ToastId, Toast)>,
    /// Dismissed toasts, and whether through their action button.
    pub closed: Vec<(ToastId, bool)>,
}

/// The colour of the mark beside a toast's text, from the theme's tokens.
fn accent(kind: ToastKind, theme: &Theme) -> Color {
    match kind {
        ToastKind::Info => theme.accent,
        ToastKind::Success => theme.success,
        ToastKind::Warning => theme.warning,
        ToastKind::Error => theme.danger,
    }
}

impl<'a, M: 'static> Ui<'a, M> {
    /// For raising toasts in this window from other threads.
    #[cfg(feature = "std")]
    #[track_caller]
    #[must_use]
    pub fn toast_sender(&self) -> ToastSender {
        self.context.toast_sender()
    }

    /// The toast stack, declared by the context after the app's view as the
    /// topmost layer.
    #[track_caller]
    pub(crate) fn declare_toasts(&mut self) {
        let toasts: Vec<(ToastId, Toast)> = self
            .context
            .toasts()
            .map(|(id, toast)| (id, toast.clone()))
            .collect();
        if toasts.is_empty() {
            return;
        }
        let theme = self.context.theme().clone();
        let stack = Style {
            gap: 8.0,
            align_items: Align::End,
            ..Style::default()
        };
        let mut closed = Vec::new();
        self.group(WidgetKey::named("$toasts"), Kind::Toasts, stack, |ui| {
            for (id, toast) in &toasts {
                let panel = Style {
                    width: Length::Px(360.0),
                    padding: 12.0,
                    gap: 10.0,
                    radius: 10.0,
                    align_items: Align::Center,
                    background: Some(theme.popup),
                    enter: Some(Box::new(Effect::slide(0.0, 16.0, 180))),
                    exit: Some(Box::new(Effect::fade(160))),
                    layout_transition: Some(Box::new(Transition::new(160))),
                    ..Style::default()
                };
                ui.group(
                    WidgetKey::named(format!("{}", id.0)),
                    Kind::Toast,
                    panel,
                    |ui| {
                        ui.container_at(
                            "$accent",
                            Style {
                                width: Length::Px(4.0),
                                align_self: Some(Align::Stretch),
                                radius: 2.0,
                                background: Some(accent(toast.kind, &theme)),
                                ..Style::default()
                            },
                            |_| {},
                        );
                        ui.label_at(
                            "$text",
                            toast.text.clone(),
                            Style {
                                grow: 1.0,
                                shrink: 1.0,
                                wrap: TextWrap::Word,
                                ..Style::default()
                            },
                        );
                        let compact = Style {
                            padding: 8.0,
                            ..Style::button()
                        };
                        if let Some(action) = &toast.action {
                            if ui.clicked_at("$action") {
                                closed.push((*id, true));
                            }
                            ui.button_at("$action", action.clone(), true, compact.clone());
                        }
                        if ui.clicked_at("$close") {
                            closed.push((*id, false));
                        }
                        ui.button_at("$close", "\u{00d7}", true, compact);
                        ui.tooltip(ui.context.tr("glassmere-toast-dismiss", &[]));
                    },
                );
                ui.set_control(Control::Toast {
                    label: toast.text.clone(),
                    assertive: toast.kind == ToastKind::Error,
                });
            }
        });
        // Above dialogs: a toast raised from a modal dialog must be visible.
        if let Some(stack) = self.take_declared() {
            self.layers.push(stack);
        }
        self.host.toasts.closed.extend(closed);
    }
}
