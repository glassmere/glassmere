//! The value controls: text input, checkbox, radio, slider, combo box and
//! menus, and the command button. Each shows a value the application
//! passes in and sends a message when the user changes it. Also declares
//! the popup rows of a combo box or menu while it is open.

use super::*;
use crate::{
    Length, MenuItem,
    app::Handler,
    controls::slider_value,
    editor::{single_line, single_line_owned},
};
use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use core::ops::RangeInclusive;

/// What makes a text field a number or autocomplete field.
#[derive(Default)]
pub(super) struct FieldExtra {
    pub number: Option<crate::NumericValue>,
    pub suggestions: Option<Vec<MenuItem>>,
    /// The suggestion popup while it is open.
    pub children: Vec<Element>,
    /// See `Control::TextInput::draft`.
    pub draft: bool,
    pub password: bool,
}

impl<'a, M: 'static> Ui<'a, M> {
    /// What reached the widget the framework is about to declare under `key`
    /// since the last declaration, for its own composites, whose state is not
    /// the application's.
    #[track_caller]
    pub(super) fn take_update(&mut self, key: &WidgetKey, kind: Kind) -> Option<ControlUpdate> {
        let id = self.context.child(self.parent, key, kind)?;
        let update = self.updates.remove(&id);
        self.enabled.then_some(update).flatten()
    }

    /// The steps an arrow key, the wheel or assistive technology asked of the
    /// number field declared under `key` since the last declaration. Typed
    /// text that arrived stays for `take_update`.
    #[track_caller]
    pub(super) fn take_steps(&mut self, key: &WidgetKey) -> Option<f64> {
        let id = self.context.child(self.parent, key, Kind::TextInput)?;
        let Some(ControlUpdate::Number(steps)) = self.updates.get(&id) else {
            return None;
        };
        let steps = *steps;
        self.updates.remove(&id);
        self.enabled.then_some(steps)
    }

    #[track_caller]
    fn control(
        &mut self,
        key: WidgetKey,
        kind: Kind,
        text: String,
        style: Style,
        control: Control,
    ) -> Response<'a> {
        self.push(Element {
            handler: None,
            seq: 0,
            key,
            kind,
            text,
            style,
            enabled: self.enabled,
            children: Vec::new(),
            custom: None,
            tooltip: None,
            control,
        })
    }

    /// A single-line text field showing `value`: an edit sends
    /// `on_change(text)`, and Enter what [`TextInput::on_submit`] names.
    #[track_caller]
    pub fn text_input(
        &mut self,
        input: impl Into<TextInput<M>>,
        value: &str,
        on_change: impl Fn(String) -> M + 'static,
    ) -> Response<'a> {
        let input = input.into();
        let key = self.next_key();
        let style = input.style.unwrap_or_else(Self::field_style);
        let extra = FieldExtra {
            password: input.password,
            ..FieldExtra::default()
        };
        let handler = Handler::Field {
            change: Some(Box::new(move |update| match update {
                ControlUpdate::Text(text) => Some(on_change(single_line(&text))),
                _ => None,
            })),
            submit: input.on_submit,
        };
        if !input.reveal {
            let response =
                self.text_field(key, input.label, value, &input.placeholder, style, extra);
            self.set_handler(handler);
            return response;
        }
        // The row takes the place the field would have had; the field fills
        // what the button leaves.
        let row = Style {
            width: style.width,
            height: Length::Auto,
            padding: 0.0,
            gap: 4.0,
            grow: style.grow,
            shrink: style.shrink,
            ..Style::default()
        };
        let field_style = Style {
            width: Length::Auto,
            grow: 1.0,
            ..style
        };
        let mut result = Response::default();
        let context = self.context;
        self.group(key, Kind::Row, row, |ui| {
            let revealed = ui
                .context
                .child(ui.parent, &WidgetKey::named("$field"), Kind::TextInput)
                .and_then(|id| ui.context.field_state(id))
                .is_some_and(|state| state.revealed);
            result = ui
                .text_field(
                    WidgetKey::named("$field"),
                    input.label,
                    value,
                    &input.placeholder,
                    field_style.clone(),
                    extra,
                )
                .rebind(context);
            ui.set_handler(handler);
            let (text, name, other) = if revealed {
                (
                    "glassmere-password-hide",
                    "glassmere-password-hide-name",
                    "glassmere-password-show",
                )
            } else {
                (
                    "glassmere-password-show",
                    "glassmere-password-show-name",
                    "glassmere-password-hide",
                )
            };
            let name = ui.context.tr(name, &[]);
            let other = ui.context.tr(other, &[]);
            ui.push(Element {
                text: ui.context.tr(text, &[]),
                style: Style {
                    height: field_style.height,
                    padding: 10.0,
                    ..Style::button()
                },
                enabled: ui.enabled,
                tooltip: Some(Box::new(crate::Tooltip::new(name.clone()))),
                control: Control::Reveal { name, other },
                ..Element::new(WidgetKey::named("$reveal"), Kind::Button)
            });
        });
        result
    }

    /// The look of a default text field.
    #[track_caller]
    pub(super) fn field_style() -> Style {
        Style {
            width: Length::Px(280.0),
            height: Length::Px(44.0),
            padding: 10.0,
            ..Style::button()
        }
    }

    /// Every single-line field: plain, number and autocomplete.
    #[track_caller]
    pub(super) fn text_field(
        &mut self,
        key: WidgetKey,
        label: String,
        value: &str,
        placeholder: &str,
        mut style: Style,
        extra: FieldExtra,
    ) -> Response<'a> {
        style.wrap = glassmere_scene::TextWrap::None;
        self.push(Element {
            handler: None,
            seq: 0,
            key,
            kind: Kind::TextInput,
            text: String::new(),
            style,
            enabled: self.enabled,
            children: extra.children,
            custom: None,
            tooltip: None,
            control: Control::TextInput {
                label,
                value: single_line_owned(value),
                placeholder: placeholder.into(),
                number: extra.number,
                suggestions: extra.suggestions,
                draft: extra.draft,
                password: extra.password,
            },
        })
    }

    /// A checkbox showing `checked`; a click sends `on_toggle(!checked)`.
    #[track_caller]
    pub fn checkbox(
        &mut self,
        label: impl Into<String>,
        checked: bool,
        on_toggle: impl Fn(bool) -> M,
    ) -> Response<'a> {
        let label = label.into();
        let shown = label.clone();
        let response = self.checkbox_shown(label, &shown, checked, None);
        self.set_handler(Handler::Message(on_toggle(!checked)));
        response
    }

    /// [`checkbox`](Self::checkbox) with a style of its own, for a box that
    /// is not as tall as the default: `Checkbox::new("Notify").style(..)`.
    #[track_caller]
    pub fn checkbox_with(
        &mut self,
        checkbox: impl Into<crate::Checkbox>,
        checked: bool,
        on_toggle: impl Fn(bool) -> M,
    ) -> Response<'a> {
        let checkbox = checkbox.into();
        let shown = checkbox.label.clone();
        let response = self.checkbox_shown(checkbox.label, &shown, checked, checkbox.style);
        self.set_handler(Handler::Message(on_toggle(!checked)));
        response
    }

    /// A checkbox whose visible text differs from its accessible label, for
    /// layouts that show the name elsewhere.
    #[track_caller]
    pub(super) fn checkbox_shown(
        &mut self,
        label: impl Into<String>,
        shown: &str,
        checked: bool,
        style: Option<Style>,
    ) -> Response<'a> {
        let key = self.next_key();
        let label = label.into();
        self.control(
            key,
            Kind::Checkbox,
            shown.to_owned(),
            style.unwrap_or_else(Style::button),
            Control::Checkbox { label, checked },
        )
    }

    /// One of a set of choices, selected while `selected == option`; a click
    /// sends `on_select(option)`.
    #[track_caller]
    pub fn radio(
        &mut self,
        label: impl Into<String>,
        selected: usize,
        option: usize,
        on_select: impl Fn(usize) -> M,
    ) -> Response<'a> {
        let key = self.next_key();
        let response = self.radio_shown(key, label.into(), selected == option, None);
        // Choosing what is already chosen changes nothing, so it sends
        // nothing, as a web page's `change` and a Qt `toggled` do not either.
        if selected != option {
            self.set_handler(Handler::Message(on_select(option)));
        }
        response
    }

    /// [`radio`](Self::radio) with a style of its own: `Radio::new("Quiet").style(..)`.
    #[track_caller]
    pub fn radio_with(
        &mut self,
        radio: impl Into<crate::Radio>,
        selected: usize,
        option: usize,
        on_select: impl Fn(usize) -> M,
    ) -> Response<'a> {
        let radio = radio.into();
        let key = self.next_key();
        let response = self.radio_shown(key, radio.label, selected == option, radio.style);
        if selected != option {
            self.set_handler(Handler::Message(on_select(option)));
        }
        response
    }

    #[track_caller]
    fn radio_shown(
        &mut self,
        key: WidgetKey,
        label: String,
        selected: bool,
        style: Option<Style>,
    ) -> Response<'a> {
        self.control(
            key,
            Kind::Radio,
            label.clone(),
            style.unwrap_or_else(Style::button),
            Control::Radio { label, selected },
        )
    }

    /// A slider showing `value` over `range`: a drag sends `on_change` of
    /// the value it reaches, snapped to `step`.
    #[track_caller]
    pub fn slider(
        &mut self,
        label: impl Into<String>,
        value: f64,
        range: RangeInclusive<f64>,
        step: f64,
        on_change: impl Fn(f64) -> M + 'static,
    ) -> Response<'a> {
        let (min, max) = (*range.start(), *range.end());
        if !(min.is_finite() && max.is_finite() && min < max && step.is_finite() && step > 0.0) {
            self.misuse("slider requires finite ordered bounds and a positive step".to_owned());
            return Response::default();
        }
        let key = self.next_key();
        let label = label.into();
        let value = slider_value(value, min, max, step);
        let response = self.control(
            key,
            Kind::Slider,
            format!("{label}: {value:.2}"),
            Style {
                width: Length::Px(280.0),
                // A narrower box takes the track with it, rather than
                // cutting off its end and the thumb there.
                max_width: Length::Percent(1.0),
                height: Length::Px(64.0),
                padding: 10.0,
                ..Style::button()
            },
            Control::Slider {
                label,
                value,
                min,
                max,
                step,
                span: None,
            },
        );
        self.set_handler(Handler::Map(Box::new(move |update| match update {
            ControlUpdate::Number(number) => Some(on_change(slider_value(number, min, max, step))),
            _ => None,
        })));
        response
    }

    /// A drop-down showing `selected` over `items`; a choice sends
    /// `on_choose(index)`. `ui.combo_box("Theme", choice, &items, Msg::Theme)`
    /// is the whole of it, and [`ComboBox::new`] carries a style.
    #[track_caller]
    pub fn combo_box(
        &mut self,
        combo: impl Into<ComboBox>,
        selected: usize,
        items: &[&str],
        on_choose: impl Fn(usize) -> M + 'static,
    ) -> Response<'a> {
        let combo = combo.into();
        let key = self.next_key();
        let selected = selected.min(items.len().saturating_sub(1));
        let response = self.combo_shown(combo, key, selected, items, "—");
        // Choosing what is already chosen changes nothing, so it sends
        // nothing, as a `<select>`'s `change` does not fire either.
        self.set_handler(Handler::Map(Box::new(move |update| match update {
            ControlUpdate::Choice(index) if index != selected => Some(on_choose(index)),
            _ => None,
        })));
        response
    }

    #[track_caller]
    pub(super) fn combo_shown(
        &mut self,
        combo: ComboBox,
        key: WidgetKey,
        selected: usize,
        items: &[&str],
        none: &str,
    ) -> Response<'a> {
        let style = combo.style.unwrap_or_else(Self::field_style);
        let entries = items
            .iter()
            .map(|label| MenuItem::new(*label))
            .collect::<Vec<_>>();
        let children = self.popup_children(
            &key,
            Kind::ComboBox,
            &entries,
            selected,
            false,
            Length::Percent(1.0),
        );
        self.push(Element {
            text: format!("{}  ▾", items.get(selected).copied().unwrap_or(none)),
            style,
            enabled: self.enabled && !items.is_empty(),
            children,
            control: Control::Combo {
                label: combo.label,
                selected,
                items: entries,
            },
            ..Element::new(key, Kind::ComboBox)
        })
    }

    /// A popup menu; a pick sends `on_pick(index)`.
    #[track_caller]
    pub fn menu(
        &mut self,
        label: impl Into<String>,
        items: &[MenuItem],
        on_pick: impl Fn(usize) -> M + 'static,
    ) -> Response<'a> {
        let key = self.next_key();
        let response = self.menu_shown(
            key,
            format!("{}  ▾", label.into()),
            items,
            Self::menu_style(),
            Length::Percent(1.0),
        );
        self.set_handler(Handler::Map(Box::new(move |update| match update {
            ControlUpdate::Choice(index) => Some(on_pick(index)),
            _ => None,
        })));
        response
    }

    /// A menu button whose popup is `menu`: its commands, separators and
    /// submenus, which open beside the menu they are in to any depth. A
    /// command shows its shortcut as a hint, and choosing one activates that
    /// command, exactly as in [`Ui::menu_bar`]: through the command the view
    /// declared, with [`Ui::command_button`]. A command that is disabled
    /// cannot be chosen.
    #[track_caller]
    pub fn command_menu(&mut self, label: impl Into<String>, menu: &crate::Menu) -> Response<'a> {
        let key = self.next_key();
        let (response, chosen) = self.menu_tree(
            key,
            format!("{}  ▾", label.into()),
            &menu.entries,
            Self::menu_style(),
            Length::Percent(1.0),
        );
        if let Some(id) = chosen {
            self.host.commands.push(id);
        }
        response
    }

    /// The look of a menu button.
    #[track_caller]
    fn menu_style() -> Style {
        Style {
            width: Length::Px(220.0),
            height: Length::Px(44.0),
            padding: 10.0,
            ..Style::button()
        }
    }

    /// A menu with a caller-chosen button look and popup width.
    #[track_caller]
    pub(super) fn menu_shown(
        &mut self,
        key: WidgetKey,
        text: impl Into<String>,
        items: &[MenuItem],
        style: Style,
        popup_width: Length,
    ) -> Response<'a> {
        let children =
            self.popup_children(&key, Kind::MenuButton, items, usize::MAX, true, popup_width);
        self.push(Element {
            text: text.into(),
            style,
            enabled: self.enabled && items.iter().any(|item| item.enabled),
            children,
            control: Control::Menu {
                items: items.to_vec(),
            },
            ..Element::new(key, Kind::MenuButton)
        })
    }

    /// The popup of the combo box or menu declared under `key`: a panel
    /// with one row per item, or nothing while the popup is closed.
    #[track_caller]
    pub(super) fn popup_children(
        &mut self,
        key: &WidgetKey,
        kind: Kind,
        items: &[MenuItem],
        selected: usize,
        menu: bool,
        width: Length,
    ) -> Vec<Element> {
        let owner = self.context.child(self.parent, key, kind);
        let Some(popup) = owner
            .and_then(|owner| self.context.popup_of(owner))
            .filter(|_| self.enabled)
        else {
            return Vec::new();
        };
        let selection = self.context.theme().selection;
        let rule = {
            let Color(r, g, b, _) = self.context.theme().text;
            Color(r, g, b, 48)
        };
        let rows = items
            .iter()
            .map(|item| if item.is_separator() { 11.0 } else { 34.0 })
            .sum::<f32>()
            + 8.0;
        // A list is cut short and scrolls; a menu shows every row the window
        // has room for.
        let height = if menu { rows } else { rows.min(280.0) };
        let lead = crate::MenuItem::lead(items);
        let mut child = self.scope(owner);
        child.group(
            WidgetKey::named("$popup"),
            Kind::Popup,
            Style {
                // Percent widths match the owner; compact owners pass pixels.
                width,
                height: Length::Px(height),
                gap: 2.0,
                padding: 4.0,
                ..Style::default()
            },
            |ui| {
                for (index, item) in items.iter().enumerate() {
                    if item.is_separator() {
                        // A rule across the middle of a short row. The row
                        // keeps its index, so the keyboard and the highlight
                        // count it like any other, and it is no choice, so
                        // nothing can pick it.
                        ui.push(Element {
                            style: Style {
                                width: Length::Percent(1.0),
                                height: Length::Px(9.0),
                                justify_content: crate::Justify::Center,
                                ..Style::default()
                            },
                            enabled: false,
                            children: vec![Element {
                                style: Style {
                                    width: Length::Percent(1.0),
                                    height: Length::Px(1.0),
                                    background: Some(rule),
                                    ..Style::default()
                                },
                                ..Element::new(WidgetKey::named("$rule"), Kind::Container)
                            }],
                            ..Element::new(WidgetKey::Named(index.to_string()), Kind::Container)
                        });
                        continue;
                    }
                    ui.push(Element {
                        text: item.label.clone(),
                        style: Style {
                            width: Length::Percent(1.0),
                            height: Length::Px(32.0),
                            padding: 5.0,
                            background: (index == popup.highlighted).then_some(selection),
                            ..Style::default()
                        },
                        enabled: item.enabled,
                        control: Control::Choice {
                            hint: item.hint.clone(),
                            icon: item.icon.clone(),
                            checked: item.checked,
                            lead,
                            index,
                            selected: selected == index,
                            menu,
                        },
                        ..Element::new(WidgetKey::Named(index.to_string()), Kind::Choice)
                    });
                }
            },
        );
        child.elements[0].control = Control::Popup { menu };
        child.elements
    }
}

impl<'a, M: 'static> Ui<'a, M> {
    /// One command declaration per window, whose click sends `message`. Its
    /// shortcut and a menu pick of the command reach the same message, since
    /// they activate this button.
    #[track_caller]
    pub fn command_button(&mut self, command: &crate::Command, message: M) -> Response<'a> {
        let command = self.command(command);
        let response = self.button(
            Button::new(&command.label)
                .enabled(command.enabled)
                .style(Style::button()),
        );
        self.set_control(Control::Command {
            id: command.id,
            shortcut: command.shortcut,
            while_editing: command.while_editing,
            scoped: command.scoped,
        });
        self.set_handler(Handler::Message(message));
        response
    }

    /// The command as the user's bindings leave it. `command_button` applies
    /// this itself; menus and palettes go through it to show the shortcut the
    /// user will actually press.
    #[track_caller]
    pub fn command(&self, command: &crate::Command) -> crate::Command {
        match self.context.binding(&command.id) {
            Some(shortcut) => crate::Command {
                shortcut: shortcut.clone(),
                ..command.clone()
            },
            None => command.clone(),
        }
    }
}
