//! Declares the widgets of a parsed file.
use crate::ast::{Component, Element, For, If, Node, PropertyKind};
use crate::eval::{Local, Scope};
use crate::parse::{MAX_DEPTH, base_style};
use crate::{Markup, MarkupEvent, ShowOptions, Value};
use glassmere_core::{
    Button, ComboBox, ImageFit, ImageOptions, Label, Length, Link, NumberOptions, Shadow, Style,
    Tab, TextInput, Ui,
};
use glassmere_widgets::{Checkbox, Collapsible, Progress, Radio, Spinner, Switch, UiWidgets};
use std::rc::Rc;

/// How deep components may use each other before one is taken to use itself.
const DEPTH: usize = 32;

/// How many elements, conditions and loops one show visits before it stops.
/// Depth alone does not bound the work: a component that uses itself twice
/// would expand 2^32 times before its depth ran out.
pub(crate) const BUDGET: usize = 100_000;

pub(crate) struct Shower<'m, M> {
    pub markup: &'m Markup,
    pub scope: Scope<'m>,
    pub on: Rc<dyn Fn(MarkupEvent) -> M>,
    pub options: &'m ShowOptions,
    pub depth: usize,
    /// How many lists of nodes enclose the one being shown, through the bodies
    /// of components as well: the parser bounds each body, not what they add up to.
    pub level: usize,
    /// What is left of `BUDGET`.
    pub budget: usize,
}

/// Where in its parent's children the elements being shown sit.
///
/// A loop adds the position of the item to `full`, so that an element without
/// `key` is told apart by it. `stable` leaves the position out, and is what an
/// element with `key` is scoped by: the name of the key says which item it is.
pub(crate) struct Path {
    full: String,
    stable: String,
}

impl Path {
    /// The top level of one `show`: `scope` is the place that called it.
    pub fn top(scope: String) -> Self {
        Self {
            stable: scope.clone(),
            full: scope,
        }
    }

    fn within(&self, full: String, stable: String) -> Self {
        Self {
            full: format!("{}{full}", self.full),
            stable: format!("{}{stable}", self.stable),
        }
    }

    /// The same part of the key for both: a condition's branch, or a component.
    fn both(&self, piece: &str) -> Self {
        self.within(piece.to_owned(), piece.to_owned())
    }
}

/// The key of the node an element becomes: the path, the element's `key` if
/// it has one, and the element's number, which comes last so that
/// [`Markup::pick`] can read it back out of the end of the key.
fn key(prefix: &str, id: usize, name: Option<&str>) -> String {
    match name {
        Some(name) => format!("{prefix}{name}~gm{id}"),
        None => format!("{prefix}gm{id}"),
    }
}

/// Declares `content` as the widget itself when the element has no style,
/// and otherwise inside a container that carries the style, for the widgets
/// whose own API takes none. The container takes the key the widget would have.
fn boxed<M: 'static>(
    ui: &mut Ui<'_, M>,
    style: Option<Style>,
    content: impl FnOnce(&mut Ui<'_, M>),
) {
    match style {
        None => content(ui),
        Some(style) => ui.container(style, |ui| ui.keyed("widget", content)),
    }
}

/// Declares a spinner.
fn declare_spinner<M: 'static>(ui: &mut Ui<'_, M>, style: Option<Style>, text: String) {
    let mut spinner = Spinner::new(text);
    if let Some(mut style) = style {
        // The spinner's own style is 24 square, and a size left
        // to the layout would be none.
        for side in [&mut style.width, &mut style.height] {
            if matches!(side, Length::Auto) {
                *side = Length::Px(24.0);
            }
        }
        spinner = spinner.style(style);
    }
    ui.spinner(spinner);
}

impl<M: 'static> Shower<'_, M> {
    /// `path` keeps the keys of siblings apart where a loop, a condition or
    /// a component puts the same elements into one parent more than once.
    pub fn nodes(&mut self, ui: &mut Ui<'_, M>, nodes: &[Node], path: &Path) {
        // The limit of the parser, for the show: each level takes stack, and
        // a file at the limit is shown in 1 MiB, but components multiply it.
        if self.level > MAX_DEPTH {
            if !nodes.is_empty() {
                ui.style_warning(format!(
                    "markup is nested more than {MAX_DEPTH} levels deep, counting the \
                     components it uses, and what is deeper was left out"
                ));
            }
            return;
        }
        self.level += 1;
        for node in nodes {
            if self.budget == 0 {
                ui.style_warning(format!(
                    "markup stopped after {BUDGET} elements, conditions and loops; \
                     does a component use itself twice?"
                ));
                break;
            }
            self.budget -= 1;
            match node {
                Node::Element(element) => self.element(ui, element, path),
                Node::If(node) => self.condition(ui, node, path),
                Node::For(node) => self.repeat(ui, node, path),
            }
        }
        self.level -= 1;
    }

    fn condition(&mut self, ui: &mut Ui<'_, M>, node: &If, path: &Path) {
        if self.scope.eval(&node.test).truthy() {
            self.nodes(ui, &node.then, &path.both(&format!("{}t/", node.id)));
        } else {
            self.nodes(ui, &node.otherwise, &path.both(&format!("{}e/", node.id)));
        }
    }

    fn repeat(&mut self, ui: &mut Ui<'_, M>, node: &For, path: &Path) {
        let items = self.scope.eval(&node.items);
        let source = self.scope.source_of(&node.items);
        for (index, item) in items.list().iter().enumerate() {
            let locals = self.scope.locals.len();
            self.scope.locals.push(Local {
                name: node.item.clone(),
                value: item.clone(),
                source: source
                    .as_ref()
                    .map(|list| [list.as_slice(), &[index.to_string()]].concat()),
            });
            if let Some(name) = &node.index {
                self.scope.locals.push(Local {
                    name: name.clone(),
                    value: index.into(),
                    source: None,
                });
            }
            let inner = path.within(format!("{}[{index}]/", node.id), format!("{}/", node.id));
            self.nodes(ui, &node.body, &inner);
            self.scope.locals.truncate(locals);
        }
    }

    fn value(&self, element: &Element, name: &str) -> Option<Value> {
        // A property written twice takes the last, as a style does.
        element
            .properties
            .iter()
            .rev()
            .find_map(|property| match &property.kind {
                PropertyKind::Value(expr) if property.name == name => Some(self.scope.eval(expr)),
                _ => None,
            })
    }

    fn number(&self, element: &Element, name: &str) -> Option<f64> {
        self.value(element, name)?.number()
    }

    /// The widget's value: what `name` says, or what `bind` names.
    fn current(&self, element: &Element, name: &str) -> Value {
        self.value(element, name)
            .or_else(|| {
                element
                    .properties
                    .iter()
                    .rev()
                    .find_map(|property| match &property.kind {
                        PropertyKind::Bind(path) => Some(self.scope.lookup(path)),
                        _ => None,
                    })
            })
            .unwrap_or_default()
    }

    fn text(&self, element: &Element) -> String {
        element
            .text
            .as_ref()
            .map_or_else(String::new, |text| self.scope.text(&text.pieces))
    }

    /// What the widget sends when `name` happens, given its new value.
    fn handler(
        &self,
        element: &Element,
        name: &str,
        bound: bool,
    ) -> impl Fn(Value) -> M + 'static + use<M> {
        let mut event = MarkupEvent::default();
        for property in &element.properties {
            match &property.kind {
                PropertyKind::Event { name: sent, args } if property.name == name => {
                    event.name.clone_from(sent);
                    event.args = args.iter().map(|arg| self.scope.eval(arg)).collect();
                }
                PropertyKind::Bind(path) if bound => {
                    event.bind = self.scope.source(path).map(|path| path.join("."));
                }
                _ => {}
            }
        }
        let on = self.on.clone();
        move |value| {
            on(MarkupEvent {
                value,
                ..event.clone()
            })
        }
    }

    fn style(&self, ui: &mut Ui<'_, M>, element: &Element) -> Option<Style> {
        let selected = self.options.selected == Some(element.id);
        if element.class.is_none() && !element.styled && !selected {
            return None;
        }
        // Fixed properties were applied as the file was read. Those are
        // applied again, in the order written, when something has to go
        // between them or under them: a class, which may have been reloaded
        // since, or a `{value}`.
        let dynamic = element
            .properties
            .iter()
            .any(|property| matches!(property.kind, PropertyKind::DynamicStyle(_)));
        let mut style = match &element.class {
            Some(class) => ui.class(class),
            None if dynamic => base_style(&element.kind),
            None => (*element.fixed).clone(),
        };
        if element.class.is_some() || dynamic {
            for property in &element.properties {
                match &property.kind {
                    PropertyKind::Style => {
                        #[expect(
                            clippy::let_underscore_must_use,
                            reason = "fixed properties were checked when the file was parsed"
                        )]
                        let _ = style.set_property(&property.name, &property.value);
                    }
                    PropertyKind::DynamicStyle(pieces) => {
                        let value = self.scope.text(pieces);
                        if let Err(message) = style.set_property(&property.name, &value) {
                            ui.style_warning(format!(
                                "markup line {}: `{}`: {message}",
                                property.line, property.name
                            ));
                        }
                    }
                    _ => {}
                }
            }
        }
        if selected {
            let mut ring = Shadow::new(ui.theme().accent, 0.0);
            // Inset, the shape that is left clear shrinks by the spread.
            ring.spread = -2.0;
            ring.inset = true;
            style.shadow = Some(Box::new(ring));
        }
        Some(style)
    }

    fn element(&mut self, ui: &mut Ui<'_, M>, element: &Element, path: &Path) {
        // With `key`, the name says which item this is, so the position of
        // the item among those of its loop is left out.
        let key = match self.value(element, "key") {
            Some(name) => key(&path.stable, element.id, Some(&name.to_string())),
            None => key(&path.full, element.id, None),
        };
        if let Some(component) = self.markup.components.get(&element.kind) {
            self.component(ui, element, component, &key);
            return;
        }
        for property in &element.properties {
            if let PropertyKind::Bind(path) = &property.kind
                && self.scope.source(path).is_none()
            {
                ui.style_warning(format!(
                    "markup line {}: `bind: {}` names a value that is worked out, and nothing \
                     stores a change to it",
                    property.line, property.value
                ));
            }
        }
        let enabled = self
            .value(element, "enabled")
            .is_none_or(|value| value.truthy());
        let tooltip = self.value(element, "tooltip");
        ui.enabled(enabled, |ui| {
            ui.keyed(key, |ui| self.widget(ui, element));
        });
        if let Some(tooltip) = tooltip {
            ui.tooltip(tooltip.to_string());
        }
    }

    fn component(
        &mut self,
        ui: &mut Ui<'_, M>,
        element: &Element,
        component: &Component,
        key: &str,
    ) {
        if self.depth >= DEPTH {
            ui.style_warning(format!(
                "component `{}` is used more than {DEPTH} levels deep and was left out; \
                 does it use itself?",
                element.kind
            ));
            return;
        }
        let locals = component
            .parameters
            .iter()
            .enumerate()
            .map(|(index, name)| {
                let value = self.value(element, name).unwrap_or_else(|| {
                    if index == 0 && element.text.is_some() {
                        Value::Text(self.text(element))
                    } else {
                        Value::None
                    }
                });
                let source =
                    element
                        .properties
                        .iter()
                        .rev()
                        .find_map(|property| match &property.kind {
                            PropertyKind::Value(expr) if property.name == *name => {
                                self.scope.source_of(expr)
                            }
                            _ => None,
                        });
                Local {
                    name: name.clone(),
                    value,
                    source,
                }
            })
            .collect();
        let outer = std::mem::replace(&mut self.scope.locals, locals);
        self.depth += 1;
        self.nodes(ui, &component.body, &Path::top(format!("{key}/")));
        self.depth -= 1;
        self.scope.locals = outer;
    }

    fn widget(&mut self, ui: &mut Ui<'_, M>, element: &Element) {
        match element.kind.as_str() {
            "column" | "row" | "box" | "grid" | "scroll" => self.container(ui, element),
            "tabs" => self.declare_tabs(ui, element),
            "collapsible" => self.declare_collapsible(ui, element),
            _ => self.leaf(ui, element),
        }
    }

    /// Declares an element that holds others. The `Ui` method is picked first
    /// and called once: a call for each kind would keep a copy of the style
    /// for each in this frame, which is on the stack once for every level of
    /// nesting.
    fn container(&mut self, ui: &mut Ui<'_, M>, element: &Element) {
        let style = self.style(ui, element).unwrap_or_default();
        let children = |ui: &mut Ui<'_, M>| {
            self.nodes(ui, &element.children, &Path::top(String::new()));
        };
        let declare = match element.kind.as_str() {
            "column" => Ui::column,
            "row" => Ui::row,
            "box" => Ui::container,
            "grid" => Ui::grid,
            // `scroll`: `widget` sends no other kind here.
            _ => Ui::scroll,
        };
        declare(ui, style, children);
    }

    /// The elements that hold no others of the file's. `widget` is on the
    /// stack once for every level of nesting, and what these need is a frame
    /// that is gone by the time the next level is reached: an unoptimised
    /// build gives every local of every arm a slot of its own, which for a
    /// `Style` is over half a kilobyte, and the arms together make a frame of
    /// tens of kilobytes.
    #[inline(never)]
    fn leaf(&mut self, ui: &mut Ui<'_, M>, element: &Element) {
        let style = self.style(ui, element);
        let text = self.text(element);
        match element.kind.as_str() {
            "spacer" => {
                let mut style = style.unwrap_or_default();
                let given = element.properties.iter().any(|p| p.name == "grow");
                if style.grow == 0.0 && !given {
                    style.grow = 1.0;
                }
                ui.container(style, |_| {});
            }
            "label" => {
                let mut label = Label::new(text);
                if let Some(style) = style {
                    label = label.style(style);
                }
                if self
                    .value(element, "selectable")
                    .is_some_and(|value| value.truthy())
                {
                    label = label.selectable();
                }
                ui.label(label);
            }
            "button" => {
                let mut button = Button::new(text)
                    .on_click(self.handler(element, "on-click", false)(Value::None));
                if let Some(style) = style {
                    button = button.style(style);
                }
                ui.button(button);
            }
            "link" => {
                let mut link =
                    Link::new(text).on_click(self.handler(element, "on-click", false)(Value::None));
                if let Some(style) = style {
                    link = link.style(style);
                }
                ui.link(link);
            }
            "checkbox" => {
                let send = self.handler(element, "on-toggle", true);
                let checked = self.current(element, "checked").truthy();
                let mut checkbox = Checkbox::new(text);
                if let Some(style) = style {
                    checkbox = checkbox.style(style);
                }
                ui.checkbox_with(checkbox, checked, move |checked| send(checked.into()));
            }
            "switch" => {
                let send = self.handler(element, "on-toggle", true);
                let mut switch = Switch::new(text);
                if let Some(style) = style {
                    switch = switch.style(style);
                }
                let on = self.current(element, "checked").truthy();
                ui.switch(switch, on, move |on| send(on.into()));
            }
            "radio" => self.declare_radio(ui, element, style, text),
            "slider" => self.declare_slider(ui, element, style, text),
            "input" => self.declare_input(ui, element, style, text),
            "number" => self.declare_number(ui, element, style, text),
            "progress" => {
                let mut progress = Progress::new(text);
                if let Some(style) = style {
                    progress = progress.style(style);
                }
                ui.progress(progress, self.number(element, "value"));
            }
            "spinner" => declare_spinner(ui, style, text),
            "combo" => self.declare_combo(ui, element, style, text),
            "image" => self.declare_image(ui, element, style, text),
            // The parser reads the names in `KINDS`, and a `tab` is shown by its `tabs`;
            // a test shows every kind, so a kind without an arm is found there.
            kind => ui.style_warning(format!(
                "`{kind}` is not shown: this is a bug in glassmere-markup"
            )),
        }
    }

    /// Declares a radio button.
    fn declare_radio(
        &mut self,
        ui: &mut Ui<'_, M>,
        element: &Element,
        style: Option<Style>,
        text: String,
    ) {
        let send = self.handler(element, "on-select", true);
        let option = self.number(element, "option").unwrap_or(0.0) as usize;
        let selected = self
            .current(element, "selected")
            .number()
            // `as` would make a negative number, or NaN, the first option.
            .filter(|selected| *selected >= 0.0)
            .map_or(usize::MAX, |selected| selected as usize);
        let mut radio = Radio::new(text);
        if let Some(style) = style {
            radio = radio.style(style);
        }
        ui.radio_with(radio, selected, option, move |option| send(option.into()));
    }

    /// Declares a slider.
    fn declare_slider(
        &mut self,
        ui: &mut Ui<'_, M>,
        element: &Element,
        style: Option<Style>,
        text: String,
    ) {
        let send = self.handler(element, "on-change", true);
        let minimum = self.number(element, "min").unwrap_or(0.0);
        let maximum = self.number(element, "max").unwrap_or(100.0).max(minimum);
        let step = self.number(element, "step").unwrap_or(1.0);
        let value = self.current(element, "value").number().unwrap_or(minimum);
        boxed(ui, style, |ui| {
            ui.slider(text, value, minimum..=maximum, step, move |value| {
                send(value.into())
            });
        });
    }

    /// Declares a text input.
    fn declare_input(
        &mut self,
        ui: &mut Ui<'_, M>,
        element: &Element,
        style: Option<Style>,
        text: String,
    ) {
        let send = self.handler(element, "on-change", true);
        let value = self.current(element, "value").to_string();
        let mut input = TextInput::new(text);
        if let Some(placeholder) = self.value(element, "placeholder") {
            input = input.placeholder(placeholder.to_string());
        }
        if self
            .value(element, "password")
            .is_some_and(|value| value.truthy())
        {
            input = input.password();
        }
        if element
            .properties
            .iter()
            .any(|property| property.name == "on-submit")
        {
            input = input.on_submit(self.handler(element, "on-submit", false)(
                value.as_str().into(),
            ));
        }
        if let Some(style) = style {
            input = input.style(style);
        }
        ui.text_input(input, &value, move |text| send(text.into()));
    }

    /// Declares a number input.
    fn declare_number(
        &mut self,
        ui: &mut Ui<'_, M>,
        element: &Element,
        style: Option<Style>,
        text: String,
    ) {
        let send = self.handler(element, "on-change", true);
        let mut options = NumberOptions::default();
        if let Some(minimum) = self.number(element, "min") {
            options.min = minimum;
        }
        if let Some(maximum) = self.number(element, "max") {
            options.max = maximum;
        }
        if let Some(step) = self.number(element, "step") {
            options = options.step(step);
        }
        if let Some(decimals) = self.number(element, "decimals") {
            options = options.decimals(decimals as usize);
        }
        if let Some(suffix) = self.value(element, "suffix") {
            options = options.suffix(suffix.to_string());
        }
        if let Some(style) = style {
            options = options.style(style);
        }
        let value = self.current(element, "value").number().unwrap_or(0.0);
        ui.number_input(text, value, options, move |value| send(value.into()));
    }

    /// Declares a combo box.
    fn declare_combo(
        &mut self,
        ui: &mut Ui<'_, M>,
        element: &Element,
        style: Option<Style>,
        text: String,
    ) {
        let send = self.handler(element, "on-choose", true);
        let items: Vec<String> = self
            .value(element, "items")
            .unwrap_or_default()
            .list()
            .iter()
            .map(Value::to_string)
            .collect();
        let items: Vec<&str> = items.iter().map(String::as_str).collect();
        let selected = self.current(element, "selected").number().unwrap_or(0.0) as usize;
        let mut combo = ComboBox::new(text);
        if let Some(style) = style {
            combo = combo.style(style);
        }
        ui.combo_box(combo, selected, &items, move |index| send(index.into()));
    }

    /// Declares an image.
    fn declare_image(
        &mut self,
        ui: &mut Ui<'_, M>,
        element: &Element,
        style: Option<Style>,
        text: String,
    ) {
        let source = self.value(element, "src").unwrap_or_default().to_string();
        let path = match &self.options.base_dir {
            Some(base) => base.join(&source),
            None => source.into(),
        };
        let mut fit = self.value(element, "fit").unwrap_or_default().to_string();
        // A bare word, as in a stylesheet, unless it names a value.
        if fit.is_empty()
            && let Some(written) = element.properties.iter().rev().find(|p| p.name == "fit")
        {
            fit.clone_from(&written.value);
        }
        let fit = match fit.as_str() {
            "cover" => ImageFit::Cover,
            "fill" => ImageFit::Fill,
            "none" => ImageFit::None,
            "" | "contain" => ImageFit::Contain,
            other => {
                ui.style_warning(format!(
                    "markup line {}: `fit`: `{other}` is not contain, cover, fill or none",
                    element.line
                ));
                ImageFit::Contain
            }
        };
        let options = ImageOptions::new(text)
            .fit(fit)
            .style(style.unwrap_or_default());
        ui.image_file(path, options);
    }

    /// Declares tabs and their pages.
    fn declare_tabs(&mut self, ui: &mut Ui<'_, M>, element: &Element) {
        let style = self.style(ui, element);
        let send = self.handler(element, "on-select", true);
        let pages: Vec<&Element> = element
            .children
            .iter()
            .filter_map(|child| match child {
                Node::Element(page) => Some(page),
                _ => None,
            })
            .collect();
        let tabs: Vec<Tab> = pages.iter().map(|page| Tab::new(self.text(page))).collect();
        let selected = self.current(element, "selected").number().unwrap_or(0.0) as usize;
        boxed(ui, style, |ui| {
            ui.tabs(
                selected.min(tabs.len().saturating_sub(1)),
                &tabs,
                move |index| send(index.into()),
                |ui, index| {
                    let Some(page) = pages.get(index) else {
                        return;
                    };
                    let children = Path::top(String::new());
                    match self.style(ui, page) {
                        None => self.nodes(ui, &page.children, &children),
                        // The page is declared in a container that
                        // carries the tab's style, and is the element
                        // that a click leads back to.
                        Some(style) => {
                            ui.keyed(key("", page.id, None), |ui| {
                                ui.container(style, |ui| {
                                    self.nodes(ui, &page.children, &children);
                                });
                            });
                        }
                    }
                },
            );
        });
    }

    /// Declares a collapsible section.
    fn declare_collapsible(&mut self, ui: &mut Ui<'_, M>, element: &Element) {
        let section = self.section(ui, element);
        let send = self.handler(element, "on-toggle", true);
        let open = self.current(element, "open").truthy();
        ui.collapsible(
            section,
            open,
            move |open| send(open.into()),
            |ui| {
                self.nodes(ui, &element.children, &Path::top(String::new()));
            },
        );
    }

    /// The header of a collapsible section. It is built apart from
    /// `declare_collapsible`, which is on the stack once for each level of
    /// nesting, so that what it takes to build one is not.
    #[inline(never)]
    fn section(&self, ui: &mut Ui<'_, M>, element: &Element) -> Collapsible {
        let section = Collapsible::new(self.text(element));
        match self.style(ui, element) {
            Some(style) => section.style(style),
            None => section,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::parse::KINDS;
    use crate::{Markup, MarkupEvent, Values};
    use glassmere_core::{App, Effects, Ui};
    use glassmere_scene::Size;
    use glassmere_testing::Harness;

    struct View(Markup);

    impl App for View {
        type Message = MarkupEvent;
        fn update(&mut self, _: MarkupEvent, _: &mut Effects<'_, MarkupEvent>) {}
        fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
            self.0.show(ui, &Values::new(), |event| event);
        }
    }

    /// The parser and `widget` both go by element name, so a kind added to
    /// `KINDS` without an arm in `widget` shows nothing: this shows each kind.
    #[test]
    fn every_kind_the_parser_reads_is_shown() {
        for kind in KINDS.iter().map(|kind| kind.name) {
            let source = if kind == "tab" {
                "tabs { tab }".to_owned()
            } else {
                kind.to_owned()
            };
            let markup = Markup::parse(&source).unwrap();
            let harness = Harness::app(Size::new(400.0, 300.0), View(markup));
            let context = harness.context();
            assert!(context.style_warnings().is_empty(), "{kind}");
            assert!(context.snapshots().len() > 1, "{kind}");
        }
    }
}
