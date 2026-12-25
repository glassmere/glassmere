//! The value controls: text input, slider, combo box and
//! menus, and the command button. Each shows a value the application
//! passes in and sends a message when the user changes it. Also declares
//! the popup rows of a combo box or menu while it is open.

use super::*;
// Needed where `core` lacks the method (the MSRV); unused where `core` has it.
#[cfg(not(feature = "std"))]
#[allow(
    unused_imports,
    reason = "newer compilers have these float methods in `core`; older ones, down to the MSRV, need the trait"
)]
use crate::float::FloatExt as _;
use crate::{
    Align, Length, MenuItem,
    app::Handler,
    controls::PopupState,
    editor::{single_line, single_line_into},
};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use core::cmp::Reverse;
use core::ops::Range;

/// What makes a text field a number or autocomplete field.
#[derive(Default)]
#[doc(hidden)]
pub struct FieldExtra {
    pub number: Option<crate::NumericValue>,
    pub suggestions: Option<Vec<MenuItem>>,
    /// The suggestion popup while it is open.
    pub children: Vec<Element>,
    /// See `Control::TextInput::draft`.
    pub draft: bool,
    /// See `Control::TextInput::commit`.
    pub commit: bool,
    pub password: bool,
    /// What is wrong with the text: the field is outlined, reported as
    /// invalid and described by it, as a form field with an error is.
    pub error: Option<String>,
}

/// Splits the style of a password field that has a reveal button beside it,
/// into the row and the field. The row takes the place the plain field would
/// have had, so it gets what places, sizes and hides the control in its
/// parent; the field keeps what styles it, and fills what the button leaves.
/// Its enter, exit, animation and transition effects stay on the field.
fn reveal_styles(mut field: Style) -> (Style, Style) {
    let (mut row, plain) = (Style::default(), Style::default());
    macro_rules! lift {
        ($($name:ident),+) => {
            $(row.$name = core::mem::replace(&mut field.$name, plain.$name);)+
        };
    }
    lift!(
        width,
        height,
        min_width,
        max_width,
        min_height,
        max_height,
        aspect_ratio,
        margin,
        margin_auto,
        grow,
        shrink,
        basis,
        align_self,
        justify_self,
        area,
        area_name,
        hidden,
        opacity,
        transform,
        offset,
        offset_end,
        blocks_pointer,
        z_index
    );
    row.gap = 4.0;
    // The field and the button take the height of the row.
    row.align_items = Align::Stretch;
    field.grow = 1.0;
    (row, field)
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

    /// What was typed in the number field declared under `key` since the last
    /// declaration, and the steps from there that an arrow key, the wheel or
    /// assistive technology asked of it.
    #[track_caller]
    pub(crate) fn take_number(&mut self, key: &WidgetKey) -> Option<(String, Option<f64>)> {
        let id = self.context.child(self.parent, key, Kind::TextInput)?;
        let steps = match self.updates.remove(&id)? {
            ControlUpdate::Number(steps) => Some(steps),
            _ => None,
        };
        let text = self.context.field_state(id)?.text;
        self.enabled.then_some((text, steps))
    }

    #[doc(hidden)]
    #[track_caller]
    pub fn control(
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
            field: None,
            control,
        })
    }

    /// A single-line text field showing `value`: an edit sends
    /// `on_change(text)`, and Enter what [`TextInput::on_submit`] names.
    ///
    /// # Examples
    ///
    /// ```
    /// use glassmere_core::TextInput;
    /// # use glassmere_core::{Context, MonospaceMeasurer};
    /// # use glassmere_scene::Size;
    /// # #[derive(Clone)]
    /// # enum Msg { Name(String), Submit }
    /// # Context::new().run(Size::new(320.0, 240.0), &mut MonospaceMeasurer, |ui| ui.map(|_: Msg| (), |ui| {
    /// ui.text_input("Name", "Ada", Msg::Name);
    /// ui.text_input(TextInput::new("Search").placeholder("Type to filter").on_submit(Msg::Submit), "", Msg::Name);
    /// # }));
    /// ```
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
        let (row, field_style) = reveal_styles(style);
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

    /// The look of a default text field: 280 px wide, or as wide as its
    /// parent when that is narrower.
    #[track_caller]
    #[doc(hidden)]
    pub fn field_style() -> Style {
        Style {
            width: Length::Px(280.0),
            max_width: Length::Percent(1.0),
            height: Length::Px(44.0),
            padding: 10.0,
            ..Style::button()
        }
    }

    /// Every single-line field: plain, number and autocomplete.
    #[track_caller]
    #[doc(hidden)]
    pub fn text_field(
        &mut self,
        key: WidgetKey,
        label: String,
        value: &str,
        placeholder: &str,
        mut style: Style,
        extra: FieldExtra,
    ) -> Response<'a> {
        style.wrap = glassmere_scene::TextWrap::None;
        let (mut shown, mut hint) = self.context.take_texts();
        single_line_into(value, &mut shown);
        hint.clear();
        hint.push_str(placeholder);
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
            field: extra.error.map(|error| {
                Box::new(FieldNote {
                    error: Some(error),
                    ..FieldNote::default()
                })
            }),
            control: Control::TextInput {
                label,
                value: shown,
                placeholder: hint,
                number: extra.number,
                suggestions: extra.suggestions,
                draft: extra.draft,
                commit: extra.commit,
                password: extra.password,
            },
        })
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
        let shown = selected.min(items.len().saturating_sub(1));
        let response = self.combo_shown(combo, key, shown, items, "—");
        // Choosing what is already chosen changes nothing, so it sends
        // nothing, as a `<select>`'s `change` does not fire either. A
        // selection past the list is none of the items, so any of them sends.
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
        self.menu_with(MenuButton::new(label), items, on_pick)
    }

    /// [`menu`](Self::menu) with a [`MenuButton`] that sets the button's
    /// style and the popup's width.
    #[track_caller]
    pub fn menu_with(
        &mut self,
        button: impl Into<MenuButton>,
        items: &[MenuItem],
        on_pick: impl Fn(usize) -> M + 'static,
    ) -> Response<'a> {
        let button = button.into();
        let key = self.next_key();
        let response = self.menu_shown(
            key,
            format!("{}  ▾", button.label),
            items,
            button.style.unwrap_or_else(Self::menu_style),
            button.popup_width.unwrap_or(Length::Percent(1.0)),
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
    /// cannot be chosen, and in a modal dialog neither can one declared
    /// outside it.
    #[track_caller]
    pub fn command_menu(&mut self, label: impl Into<String>, menu: &crate::Menu) -> Response<'a> {
        self.command_menu_with(MenuButton::new(label), menu)
    }

    /// [`command_menu`](Self::command_menu) with a [`MenuButton`] that sets
    /// the button's style and the width of the popup and its submenus:
    /// `ui.command_menu_with(MenuButton::new("Menu").style(Style::button())
    /// .popup_width(Length::Px(220.0)), &menu)` is a button as wide as its
    /// label.
    #[track_caller]
    pub fn command_menu_with(
        &mut self,
        button: impl Into<MenuButton>,
        menu: &crate::Menu,
    ) -> Response<'a> {
        let button = button.into();
        let key = self.next_key();
        let (response, chosen) = self.menu_tree(
            key,
            format!("{}  ▾", button.label),
            &menu.entries,
            button.style.unwrap_or_else(Self::menu_style),
            super::window::MenuWidth::Set(button.popup_width.unwrap_or(Length::Percent(1.0))),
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
    pub(crate) fn menu_shown(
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

    /// How wide the menu of `items` that `owner` has open has to be for no
    /// label to lie under what is at the other end of its row, such as a
    /// shortcut: `least` or more, and no wider than the window. Nothing is
    /// measured while the menu is closed.
    pub(super) fn menu_width(&self, owner: Option<NodeId>, items: &[MenuItem], least: f32) -> f32 {
        let Some(style) = owner
            .filter(|owner| self.enabled && self.context.popup_of(*owner).is_some())
            .and_then(|owner| self.context.text_inside(owner))
        else {
            return least;
        };
        let row = |item: &MenuItem| {
            let hint = if item.hint.is_empty() {
                0.0
            } else {
                HINT_GAP + self.measure_text(&item.hint, &style).width
            };
            self.measure_text(&item.label, &style).width + hint
        };
        // Of a long menu only the items with the most characters: shaping
        // thousands of them would hold every frame up.
        let mut longest: Vec<&MenuItem> = items.iter().collect();
        if self.context.shows_part_of(items) {
            let characters =
                |item: &&MenuItem| Reverse(item.label.chars().count() + item.hint.chars().count());
            longest.select_nth_unstable_by_key(MEASURED, characters);
            longest.truncate(MEASURED);
        }
        let widest = longest.into_iter().map(row).fold(0.0, f32::max);
        // The padding of the panel and of a row, on both sides.
        let around = 2.0 * (4.0 + 5.0) + crate::MenuItem::lead(items);
        let window = self.window_size().width;
        (widest + around).ceil().min(window).max(least)
    }

    /// The popup of the combo box or menu declared under `key`: a panel
    /// with one row per item, or nothing while the popup is closed.
    #[track_caller]
    #[doc(hidden)]
    pub fn popup_children(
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
        let rows = popup_rows_height(items);
        // A list is cut short and scrolls; a menu shows every row the window
        // has room for.
        let height = if menu { rows } else { rows.min(280.0) };
        let lead = crate::MenuItem::lead(items);
        let mut child = self.scope(owner);
        child.group(
            WidgetKey::named("$popup"),
            Kind::Popup,
            // Percent widths match the owner; compact owners pass pixels.
            child.popup_style(width, height),
            |ui| {
                ui.popup_rows(items, popup, height, |ui, index, key| {
                    let item = &items[index];
                    ui.push(Element {
                        text: item.label.clone(),
                        style: item_style(index == popup.highlighted, selection),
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
                        ..Element::new(key, Kind::Choice)
                    });
                });
            },
        );
        child.elements[0].control = Control::Popup { menu };
        child.elements
    }

    /// The rows of the open `popup` over `items`, inside its panel of
    /// `height`: `row` declares the one of an item, and separators are
    /// declared here. A long popup has only the rows in view, with the room
    /// of the others left free, and always the highlighted one, which the
    /// keyboard goes on from and which may have a menu of its own open.
    #[track_caller]
    pub(super) fn popup_rows(
        &mut self,
        items: &[MenuItem],
        popup: PopupState,
        height: f32,
        mut row: impl FnMut(&mut Self, usize, WidgetKey),
    ) {
        // From where to where rows are declared, from the top of the first.
        let mut shown = [0.0..f32::INFINITY, 0.0..0.0];
        if self.context.shows_part_of(items) {
            // The panel is as high as it is told, or as the window.
            let height = height.min(self.context.size().height);
            let scroll = self
                .parent
                .and_then(|panel| self.context.node(panel)?.scroll);
            // The layout scrolls a list back that has become shorter.
            let end = popup_rows_height(items) - ROW_GAP - height;
            let offset = scroll.map_or(0.0, |scroll| scroll.offset.min(end.max(0.0)));
            // With a row to spare at both ends.
            shown[0] = offset - ROW..offset + height + ROW;
            // The highlighted row is scrolled to after the layout, and comes
            // into view with what is around it.
            if popup.reveal_highlight && popup.highlighted < items.len() {
                let top: f32 = items[..popup.highlighted].iter().map(row_room).sum();
                shown[1] = top - height..top + height;
            }
        }
        let text = self.context.theme().text;
        let mut gaps = 0;
        let mut leave_free = |ui: &mut Self, room: f32| {
            if room > 0.0 {
                let height = Length::Px(room - ROW_GAP);
                ui.spacer_at(format!("$gap{gaps}"), Style::default().height(height));
                gaps += 1;
            }
        };
        let (mut bottom, mut free) = (0.0, 0.0);
        for (index, item) in items.iter().enumerate() {
            let top = bottom;
            bottom += row_room(item);
            let in_view = |shown: &Range<f32>| bottom > shown.start && top < shown.end;
            if index != popup.highlighted && !shown.iter().any(in_view) {
                free += row_room(item);
                continue;
            }
            leave_free(self, core::mem::take(&mut free));
            let key = WidgetKey::Named(index.to_string());
            if item.is_separator() {
                self.push(separator_row(key, text));
            } else {
                row(self, index, key);
            }
        }
        leave_free(self, free);
    }

    /// The panel of a combo box or menu popup, `height` tall.
    pub(super) fn popup_style(&self, width: Length, height: f32) -> Style {
        let mut style = Style {
            width,
            height: Length::Px(height),
            gap: ROW_GAP,
            padding: POPUP_PADDING,
            ..Style::default()
        };
        self.give_popup_effects(&mut style);
        style
    }
}

/// The mark of a collapsed row or of a submenu. It points toward what opens:
/// right in a left-to-right window, left in a right-to-left one.
pub(super) fn forward_mark(direction: crate::Direction) -> &'static str {
    match direction {
        crate::Direction::Ltr => "\u{25b8}",
        crate::Direction::Rtl => "\u{25c2}",
    }
}

/// Room around the rows of a popup, and between two of them.
const POPUP_PADDING: f32 = 4.0;
const ROW_GAP: f32 = 2.0;
/// The height of a popup's row and of a separator in it, with the gap after.
const ROW: f32 = 34.0;
const SEPARATOR: f32 = 11.0;

/// The room the row of `item` takes, with the gap after it.
fn row_room(item: &MenuItem) -> f32 {
    if item.is_separator() { SEPARATOR } else { ROW }
}

/// The height of a popup that shows every one of `items`, with its padding.
pub(super) fn popup_rows_height(items: &[MenuItem]) -> f32 {
    items.iter().map(row_room).sum::<f32>() + POPUP_PADDING * 2.0
}

/// A rule across the middle of a short row, in the text colour `text` made
/// faint. The row keeps its index, so the keyboard and the highlight count it
/// like any other, and it is no choice, so nothing can pick it.
pub(super) fn separator_row(key: WidgetKey, text: Color) -> Element {
    let Color(r, g, b, _) = text;
    Element {
        style: Style {
            width: Length::Percent(1.0),
            height: Length::Px(SEPARATOR - ROW_GAP),
            justify_content: crate::Justify::Center,
            ..Style::default()
        },
        enabled: false,
        children: vec![Element {
            style: Style {
                width: Length::Percent(1.0),
                height: Length::Px(1.0),
                background: Some(Color(r, g, b, 48)),
                ..Style::default()
            },
            ..Element::new(WidgetKey::named("$rule"), Kind::Container)
        }],
        ..Element::new(key, Kind::Container)
    }
}

/// How many items of a long menu are measured for its width.
const MEASURED: usize = 50;

/// The least room between the label of a menu item and its hint.
const HINT_GAP: f32 = 24.0;

/// The row of one choice of a popup.
pub(super) fn item_style(highlighted: bool, selection: Color) -> Style {
    Style {
        width: Length::Percent(1.0),
        height: Length::Px(ROW - ROW_GAP),
        padding: 5.0,
        background: highlighted.then_some(selection),
        radius: 4.0,
        ..Style::default()
    }
}

impl<'a, M: 'static> Ui<'a, M> {
    /// One command declaration per window, whose click sends `message`. Its
    /// shortcut and a menu pick of the command reach the same message, since
    /// they activate this button. It is `Button::new("").command(command)
    /// .on_click(message)`: declare that to style the button.
    ///
    /// # Panics
    ///
    /// In a debug build, once the view is declared, if another enabled command
    /// of the same scope has this shortcut. A release build reports a
    /// [`DiagnosticKind::Misuse`](crate::DiagnosticKind::Misuse) diagnostic and
    /// leaves both in the view.
    #[track_caller]
    pub fn command_button(&mut self, command: &crate::Command, message: M) -> Response<'a> {
        self.button(Button::new("").command(command).on_click(message))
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
