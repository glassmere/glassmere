//! Dialogs: a layer over the whole window, declared after the normal
//! content as a child of the root.

use super::*;
use alloc::format;
use alloc::string::String;

impl<M: 'static> Ui<'_, M> {
    /// A dialog layer over the whole window while `open`. Modal dialogs paint
    /// a scrim, block pointer and wheel input behind them, trap Tab and keep
    /// the commands declared outside them from running (see
    /// [`DialogOptions::modal`](crate::DialogOptions::modal)); focus
    /// moves inside on open and returns to the previously focused node on
    /// close. Escape or a scrim click sends `on_open(false)`. Dialog keys are
    /// unique across the whole view, and later dialogs stack on top.
    ///
    /// # Panics
    ///
    /// In a debug build, if another dialog of the view has the same `key`. A
    /// release build leaves the later one out and reports a
    /// [`DiagnosticKind::Misuse`](crate::DiagnosticKind::Misuse)
    /// diagnostic.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_core::DialogOptions;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # #[derive(Clone)]
    /// # enum Msg { Confirm(bool) }
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| ui.map(|_: Msg| (), |ui| {
    /// let open = true;
    /// ui.dialog("confirm", open, DialogOptions::new("Discard changes?"), Msg::Confirm, |ui| {
    ///     ui.label("Unsaved edits are lost.");
    /// });
    /// # }));
    /// ```
    #[track_caller]
    pub fn dialog(
        &mut self,
        key: impl Into<String>,
        open: bool,
        options: crate::DialogOptions,
        on_open: impl Fn(bool) -> M + 'static,
        content: impl FnOnce(&mut Ui<'_, M>),
    ) {
        self.dialog_declared(
            key.into(),
            open,
            options,
            content,
            super::overlays::closing(on_open),
        );
    }

    /// A dialog layer whose dismissal sends what `dismiss` makes of it.
    #[track_caller]
    pub(super) fn dialog_declared(
        &mut self,
        key: String,
        open: bool,
        options: crate::DialogOptions,
        content: impl FnOnce(&mut Ui<'_, M>),
        dismiss: crate::app::Handler<M>,
    ) {
        let key = WidgetKey::Named(format!("$dialog:{key}"));
        let layer = self
            .context
            .child(Some(self.context.root()), &key, Kind::Dialog);
        if !open {
            return;
        }
        let popup = self.context.theme().popup;
        let mut panel = options.style;
        panel.width = options.width;
        // A window narrower than the panel gets one that fits, short of its
        // edges by the layer's padding.
        if panel.max_width == crate::Length::Auto {
            panel.max_width = crate::Length::Percent(1.0);
        }
        if !options.bare {
            if panel.background.is_none() {
                panel.background = Some(popup);
            }
            if panel.radius == 0.0 {
                panel.radius = 12.0;
            }
            if panel.padding == 0.0 {
                panel.padding = 20.0;
            }
            // It floats over the window: a shadow and an edge set it apart.
            if panel.shadow.is_none() {
                panel.shadow = Some(alloc::boxed::Box::new(self.context.theme().dialog_shadow()));
            }
            if panel.border == 0.0 && panel.border_color.is_none() {
                panel.border = 1.0;
                panel.border_color = Some(self.context.theme().popup_border);
            }
        }
        // The scrim fades as the panel does, but stays where it is.
        let fade = |effect: &Option<alloc::boxed::Box<crate::Effect>>| {
            effect.as_deref().filter(|_| options.modal).map(|&effect| {
                alloc::boxed::Box::new(crate::Effect {
                    transform: crate::Transform::IDENTITY,
                    ..effect
                })
            })
        };
        let (enter, exit) = (fade(&panel.enter), fade(&panel.exit));
        let index = self.layers.len();
        let enabled = self.enabled;
        let mut child = self.scope(layer);
        // The layer is a child of the root, whatever it is declared in.
        child.text = child.context.inherited_at_root();
        child.zoom = 1.0;
        // A bare panel draws no heading; the title still names the dialog.
        let title = if options.bare {
            String::new()
        } else {
            options.title.clone()
        };
        child.group(WidgetKey::named("$panel"), Kind::Container, panel, |ui| {
            if !title.is_empty() {
                ui.label_at(
                    "$title",
                    title,
                    Style {
                        font_size: Some(20.0),
                        font_weight: Some(700),
                        ..Style::default()
                    },
                );
            }
            content(ui);
        });
        let mut element = Element {
            style: Style {
                width: crate::Length::Percent(1.0),
                height: crate::Length::Percent(1.0),
                align_items: crate::Align::Center,
                justify_content: crate::Justify::Center,
                padding: 12.0,
                gap: 0.0,
                enter,
                exit,
                ..Style::default()
            },
            enabled,
            children: child.elements,
            control: Control::Dialog {
                title: options.title,
                modal: options.modal,
                dismissible: options.dismissible,
            },
            ..Element::new(key, Kind::Dialog)
        };
        // Nested dialogs declared inside `content` were pushed meanwhile; keep
        // this one below them so children stack on top of their parents.
        element.handler = Some(self.handler_index(dismiss));
        self.layers.insert(index, element);
        self.host.outside += 1;
    }
}
