//! Tabs: a strip of tabs over the panel of the selected one. The
//! application owns which tab is selected; a click, the arrows, Home and End
//! on the focused tab ask for another, and Delete closes a closable one.
//!
//! The strip scrolls when its tabs do not fit, with a button over each edge
//! that has tabs hidden past it. That scrolling is the kernel's, as a
//! scroll box's is, and the dock's tab strips use it too: the buttons stay a
//! `Control` of their own.

use crate::controls::{Control, ControlUpdate};
use crate::ui::{Element, Kind, Ui, WidgetKey};
use crate::widget_kind::{InputCx, NodeRef, PaintCx, WidgetKind};
use crate::{Align, CollectionInfo, Key, Length, NodeId, Role, Style, Tooltip};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use glassmere_scene::{Color, Primitive, Rect, Scene};

/// How thick the accent line under the selected tab is.
const TAB_UNDERLINE: f32 = 3.0;

/// One entry of a tab strip, as taken by `Ui::tabs` and its variants.
///
/// Build one with [`Tab::new`] or [`Tab::closable`], or as a literal that ends
/// with `..Tab::default()`, so that a later release can add a field without
/// breaking it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tab {
    /// Text shown on the tab.
    pub label: String,
    /// Whether the tab has a close button ("×") beside it. Pressing it, or
    /// Delete on the focused tab, is reported to the handler given to
    /// `Ui::tabs_close`; the tab is not removed by the framework.
    pub closable: bool,
    /// A picture before the label. `None` unless set.
    pub icon: Option<crate::Icon>,
}

impl Tab {
    /// A tab with `label` and no close button.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            ..Self::default()
        }
    }
    /// A tab with `label` and a close button.
    pub fn closable(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            closable: true,
            ..Self::default()
        }
    }

    /// Sets the picture before the label.
    #[must_use]
    pub fn icon(mut self, icon: crate::Icon) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// How the tabs of [`Ui::tabs_styled`](crate::Ui::tabs_styled) look: the style of every tab, and the
/// style of the selected one in its place. The default tabs give the selected
/// one a surface behind it and an accent underline, and the others a hover; a
/// style of your own brings whatever it needs, such as an underline for the
/// selected tab, in `active` and states in `tab`, and draws no underline of
/// the default look.
#[derive(Clone, Debug, Default)]
pub struct TabStyle {
    /// The style of every tab.
    pub tab: Style,
    /// The style of the selected tab, in place of `tab`.
    pub active: Style,
}

impl TabStyle {
    /// A tab style from the style of every tab and the style of the selected
    /// one.
    #[must_use]
    pub fn new(tab: Style, active: Style) -> Self {
        Self { tab, active }
    }
}

/// What a tab strip takes beyond its tabs and its content.
pub(crate) struct TabsExtra<'a, M> {
    /// A dock group gives the id of the panel it shows.
    pub(crate) dock_panel: Option<&'a str>,
    /// Sends the index of a tab whose close button was pressed.
    pub(crate) on_close: Option<&'a dyn Fn(usize) -> M>,
    /// The look of the tabs, instead of the default one.
    pub(crate) style: Option<&'a crate::TabStyle>,
}

impl<M: 'static> Ui<'_, M> {
    /// A tab strip over one panel, showing tab `selected`. Clicking or
    /// Arrow/Home/End on the focused tab sends `on_select(index)`; only the
    /// selected tab is in the Tab order, and Tab moves on into the panel.
    /// Closing a closable tab is not reported here; `tabs_close` reports it.
    ///
    /// Tabs that do not fit make the strip scroll, given a box with a limit
    /// around it. A column with no width of its own is as wide as its widest
    /// content, the strip included: give each such column
    /// `max_width(Length::Percent(1.0))`.
    #[track_caller]
    pub fn tabs(
        &mut self,
        selected: usize,
        tabs: &[Tab],
        on_select: impl Fn(usize) -> M + 'static,
        content: impl FnOnce(&mut Ui<'_, M>, usize),
    ) {
        self.tabs_close_with(selected, tabs, on_select, None, None, content);
    }

    /// [`tabs`](Self::tabs) with a [`TabStyle`](crate::TabStyle) for the tabs
    /// in place of the default look: the selected tab takes `active` and the
    /// others `tab`. The panel and the keyboard are the same.
    #[track_caller]
    pub fn tabs_styled(
        &mut self,
        selected: usize,
        tabs: &[Tab],
        style: &crate::TabStyle,
        on_select: impl Fn(usize) -> M + 'static,
        content: impl FnOnce(&mut Ui<'_, M>, usize),
    ) {
        self.tabs_close_with(selected, tabs, on_select, None, Some(style), content);
    }

    /// `tabs` that also sends `on_close(index)` when the close button of a
    /// closable tab is pressed, or Delete on the focused tab.
    #[track_caller]
    pub fn tabs_close(
        &mut self,
        selected: usize,
        tabs: &[Tab],
        on_select: impl Fn(usize) -> M + 'static,
        on_close: impl Fn(usize) -> M,
        content: impl FnOnce(&mut Ui<'_, M>, usize),
    ) {
        self.tabs_close_with(selected, tabs, on_select, Some(&on_close), None, content);
    }

    #[track_caller]
    fn tabs_close_with(
        &mut self,
        selected: usize,
        tabs: &[Tab],
        on_select: impl Fn(usize) -> M + 'static,
        on_close: Option<&dyn Fn(usize) -> M>,
        style: Option<&crate::TabStyle>,
        content: impl FnOnce(&mut Ui<'_, M>, usize),
    ) {
        let extra = TabsExtra {
            dock_panel: None,
            on_close,
            style,
        };
        self.tabs_with(selected, tabs, extra, |_, _| {}, content);
        // The strip's choices reach the tabs group, which `tabs` declared last.
        self.set_handler(crate::app::Handler::Map(Box::new(
            move |update| match update {
                ControlUpdate::Choice(index) => Some(on_select(index)),
                _ => None,
            },
        )));
    }

    /// `tabs` with extra strip content after the tabs. A dock group gives the
    /// id of the panel it shows: the panel then stretches over the parent's
    /// remaining height, and follows the dock panel when the dock moves it.
    #[track_caller]
    pub(crate) fn tabs_with(
        &mut self,
        selected: usize,
        tabs: &[Tab],
        extra: TabsExtra<'_, M>,
        strip_extra: impl FnOnce(&mut Ui<'_, M>, usize),
        content: impl FnOnce(&mut Ui<'_, M>, usize),
    ) {
        let TabsExtra {
            dock_panel,
            on_close,
            style: tab_style,
        } = extra;
        let key = self.next_key();
        let current = selected.min(tabs.len().saturating_sub(1));
        let (surface, hover) = {
            let theme = self.context.theme();
            (theme.surface, theme.control_hover)
        };
        let count = tabs.len();
        let fill = dock_panel.is_some();
        self.group(key, Kind::Tabs, tabs_look(fill), |ui| {
            ui.group(
                WidgetKey::named("$strip"),
                Kind::TabList,
                strip_look(fill),
                |ui| {
                    for (index, tab) in tabs.iter().enumerate() {
                        let active = index == current;
                        ui.push(Element {
                            text: tab.label.clone(),
                            style: tab_look(tab_style, active, surface, hover),
                            enabled: ui.enabled,
                            control: Control::Widget(Box::new(TabWidget {
                                index,
                                count,
                                selected: active,
                                closable: tab.closable,
                                icon: tab.icon.clone(),
                                // A style of its own draws the selected tab.
                                underlined: active && tab_style.is_none(),
                            })),
                            ..Element::new(WidgetKey::Named(index.to_string()), Kind::Tab)
                        });
                        if tab.closable {
                            close_tab_button(ui, index, tab, on_close);
                        }
                    }
                    strip_extra(ui, current);
                    scroll_buttons(ui);
                },
            );
            ui.set_control(Control::Widget(Box::new(Strip)));
            ui.group(
                dock_panel.map_or_else(
                    || WidgetKey::named("$panel"),
                    |id| WidgetKey::Panel(id.into()),
                ),
                Kind::TabPanel,
                panel_look(fill, surface),
                |ui| content(ui, current),
            );
            ui.set_control(Control::Widget(Box::new(Panel)));
        });
        self.set_control(Control::Widget(Box::new(TabsWidget {
            count,
            selected: current,
        })));
    }
}

// The three styles below are built in functions of their own: `tabs_with` and
// the closure that declares the panel are on the stack once for each level of
// nested tabs, and the temporaries of a builder chain, over half a kilobyte
// each, would stay in their frames in a build that does not optimise.

/// The tabs group: the strip over the panel.
#[inline(never)]
fn tabs_look(fill: bool) -> Style {
    stretch(fill, Style::default().width(Length::Percent(1.0)).gap(0.0))
}

/// The strip that holds the tabs.
#[inline(never)]
fn strip_look(fill: bool) -> Style {
    let strip = Style::default().gap(2.0).align_items(Align::End);
    if fill {
        strip.width(Length::Percent(1.0))
    } else {
        // As wide as its tabs, up to the width there is: past that the strip
        // scrolls.
        strip.max_width(Length::Percent(1.0))
    }
}

/// The panel of the selected tab.
#[inline(never)]
fn panel_look(fill: bool, surface: Color) -> Style {
    stretch(
        fill,
        Style::default()
            .width(Length::Percent(1.0))
            .padding(if fill { 10.0 } else { 16.0 })
            .radius(8.0)
            .background(surface),
    )
}

/// `style`, grown to take the room the parent has left when `fill`.
fn stretch(fill: bool, style: Style) -> Style {
    if fill {
        style.grow(1.0).shrink(1.0)
    } else {
        style
    }
}

/// How a tab looks: from the styles the strip was given, or the default.
fn tab_look(
    tab_style: Option<&crate::TabStyle>,
    active: bool,
    surface: Color,
    hover: Color,
) -> Style {
    match tab_style {
        Some(styles) if active => styles.active.clone(),
        Some(styles) => styles.tab.clone(),
        None => Style {
            padding: 10.0,
            radius: 6.0,
            background: active.then_some(surface),
            states: (!active).then(|| {
                Box::new(crate::StateStyles {
                    hover: crate::Paint::background(hover),
                    ..Default::default()
                })
            }),
            ..Style::default()
        },
    }
}

/// The close button of a closable tab; its tooltip names the tab.
fn close_tab_button<M: 'static>(
    ui: &mut Ui<'_, M>,
    index: usize,
    tab: &Tab,
    on_close: Option<&dyn Fn(usize) -> M>,
) {
    ui.button_at(
        format!("$close-{index}"),
        "×",
        true,
        Style {
            padding: 6.0,
            radius: 6.0,
            background: Some(Color::TRANSPARENT),
            // Level with the tab's label, not
            // on the strip's bottom edge.
            align_self: Some(Align::Center),
            ..Style::default()
        },
    );
    if let Some(on_close) = on_close {
        ui.set_handler(crate::app::Handler::Message(on_close(index)));
    }
    // The button shows only a symbol; this names it.
    ui.tooltip(ui.context.tr(
        "glassmere-tab-close",
        &[("name", tab.label.as_str().into())],
    ));
}

/// The buttons that scroll the strip.
fn scroll_buttons<M: 'static>(ui: &mut Ui<'_, M>) {
    // The strip puts these over its edges while tabs are
    // hidden past them, and hides them otherwise.
    let rtl = ui.context.direction() == crate::Direction::Rtl;
    for (key, end, name) in [
        ("$scroll-start", false, "glassmere-tab-scroll-start"),
        ("$scroll-end", true, "glassmere-tab-scroll-end"),
    ] {
        let name = ui.context.tr(name, &[]);
        ui.push(Element {
            text: if end == rtl { "‹" } else { "›" }.into(),
            style: Style {
                width: Length::Px(crate::tree::STRIP_BUTTON),
                height: Length::Percent(1.0),
                padding: 4.0,
                radius: 6.0,
                justify_content: crate::Justify::Center,
                align_items: Align::Center,
                offset: Some((0.0, 0.0)),
                ..Style::button()
            },
            tooltip: Some(Box::new(Tooltip::new(name))),
            control: Control::StripScroll { end },
            ..Element::new(WidgetKey::Named(key.into()), Kind::Button)
        });
    }
}

/// The tabs group, which the strip's choices reach.
#[derive(Clone, Debug, PartialEq)]
struct TabsWidget {
    count: usize,
    selected: usize,
}

impl WidgetKind for TabsWidget {}

/// The strip that holds the tabs.
#[derive(Clone, Debug, PartialEq)]
struct Strip;

impl WidgetKind for Strip {
    fn role(&self) -> Option<Role> {
        Some(Role::TabList)
    }
}

/// The panel of the selected tab.
#[derive(Clone, Debug, PartialEq)]
struct Panel;

impl WidgetKind for Panel {
    fn role(&self) -> Option<Role> {
        Some(Role::TabPanel)
    }
}

/// One tab of the strip.
#[derive(Clone, Debug, PartialEq)]
struct TabWidget {
    index: usize,
    /// How many tabs the strip has.
    count: usize,
    selected: bool,
    closable: bool,
    icon: Option<crate::Icon>,
    /// Whether it draws the accent underline of the default look's selected
    /// tab.
    underlined: bool,
}

impl TabWidget {
    /// The enabled tabs of the strip `tab` is in, in order.
    fn siblings(tab: NodeRef<'_>) -> Vec<NodeId> {
        let Some(strip) = tab.parent() else {
            return Vec::new();
        };
        strip
            .children()
            .filter(|node| node.enabled() && node.widget::<TabWidget>().is_some())
            .map(|node| node.id())
            .collect()
    }

    /// Asks the tabs group for tab `tab` and gives it the keyboard.
    fn select(cx: &mut InputCx<'_>, tab: NodeId) -> bool {
        let Some(node) = cx.node(tab).filter(NodeRef::enabled) else {
            return false;
        };
        let Some(index) = node.widget::<TabWidget>().map(|tab| tab.index) else {
            return false;
        };
        let Some(owner) = node.parent().and_then(|strip| strip.parent()) else {
            return false;
        };
        let owner = owner.id();
        cx.update(owner, ControlUpdate::Choice(index));
        cx.focus(tab);
        true
    }
}

impl WidgetKind for TabWidget {
    fn role(&self) -> Option<Role> {
        Some(Role::Tab)
    }

    fn selected(&self) -> Option<bool> {
        Some(self.selected)
    }

    fn collection_info(&self) -> Option<CollectionInfo> {
        Some(CollectionInfo {
            item: None,
            index: self.index,
            total: self.count,
            level: 0,
            column: None,
            columns: None,
            sort: None,
        })
    }

    fn icon(&self) -> Option<&crate::Icon> {
        self.icon.as_ref()
    }

    /// The surface behind the selected tab is under 3:1 against the window,
    /// so an accent line along its bottom edge, held in from the rounded
    /// corners, shows which tab it is. The focus ring is drawn over it and is
    /// the accent's colour in the built-in themes, so the two merge along the
    /// bottom edge of a focused tab, by design: only the selected tab is a
    /// focus stop and the arrows select the tab they move to, so a ring is
    /// always on the selected tab.
    fn paint(&self, cx: &PaintCx<'_>, scene: &mut Scene) {
        if !self.underlined {
            return;
        }
        let bounds = cx.bounds();
        let inset = cx.radius().min(bounds.width / 4.0);
        scene.primitives.push(Primitive::Quad {
            rect: Rect {
                x: bounds.x + inset,
                y: bounds.y + bounds.height - TAB_UNDERLINE,
                width: bounds.width - inset * 2.0,
                height: TAB_UNDERLINE,
            },
            color: cx.theme().accent,
            radius: TAB_UNDERLINE / 2.0,
        });
    }

    /// Only the selected tab is in the Tab order; the arrows move between
    /// the others.
    fn focus_stop(&self) -> bool {
        self.selected
    }

    fn activate(&self, cx: &mut InputCx<'_>) -> Option<bool> {
        let id = cx.this().id();
        Some(Self::select(cx, id))
    }

    fn key(&self, cx: &mut InputCx<'_>, key: Key) -> Option<bool> {
        let this = cx.this();
        let tab = this.id();
        let siblings = Self::siblings(this);
        let current = siblings.iter().position(|id| *id == tab)?;
        // In a right-to-left strip the next tab is on the left.
        let key = match key {
            Key::ArrowLeft if this.rtl() => Key::ArrowRight,
            Key::ArrowRight if this.rtl() => Key::ArrowLeft,
            other => other,
        };
        let target = match key {
            Key::ArrowLeft | Key::ArrowUp => {
                siblings[(current + siblings.len() - 1) % siblings.len()]
            }
            Key::ArrowRight | Key::ArrowDown => siblings[(current + 1) % siblings.len()],
            Key::Home => siblings[0],
            Key::End => siblings[siblings.len() - 1],
            Key::Delete => {
                if !self.closable {
                    return Some(false);
                }
                let close = this
                    .parent()?
                    .child(&format!("$close-{}", self.index))?
                    .id();
                cx.click(close);
                return Some(true);
            }
            _ => return None,
        };
        if target == tab {
            return Some(false);
        }
        Some(Self::select(cx, target))
    }
}
