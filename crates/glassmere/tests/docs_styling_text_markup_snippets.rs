#![cfg(all(
    feature = "markup",
    feature = "fluent",
    feature = "syntax",
    feature = "derive"
))]
//! The Rust snippets and the API names of docs/styling.md, docs/text.md and docs/markup.md
//! compile against the crate. Nothing runs: the functions only have to type-check.
#![allow(
    dead_code,
    unused_variables,
    unused_mut,
    clippy::redundant_closure,
    clippy::single_match,
    reason = "the snippets are compiled as the docs show them, with what they leave unused"
)]
use glassmere::fluent::FluentMessages;
use glassmere::markup::{LiveMarkup, Markup, MarkupEvent, Value, Values};
use glassmere::*;

fn styling(ui: &mut Ui<'_, ()>) {
    let card = Style::default()
        .width(Length::Percent(1.0))
        .padding(12.0)
        .gap(8.0)
        .radius(8.0)
        .background(ui.theme().surface)
        .shadow(Shadow::lift(Color(0, 0, 0, 80), 12.0, 4.0));
    let fill = Track::auto_fill(vec![Track::MinMax(
        TrackSize::Px(120.0),
        TrackSize::Fr(1.0),
    )]);
    let repeat = Track::repeat(3, vec![Track::Fr(1.0)]);
    let areas = Style::default().areas(["head head", "side body", "foot ."]);
    let named = Style::default().area_name("body".to_owned());
    let span = Style::default().area(GridArea::auto_span(2, 1));
    let flow = Style::default().auto_flow(AutoFlow::RowDense);
    let margin = Style::default()
        .margin(8.0)
        .margin_edges(Edges::new(1.0, 2.0, 3.0, 4.0));
    let xy = Edges::xy(1.0, 2.0);
    let all = Edges::all(1.0);
    let border = Style::default()
        .border(2.0)
        .border_color(Color::rgb(1, 2, 3));
    let inset = Style::default().inset();
    let wrap = Style::default()
        .wrap_items(true)
        .align_content(Justify::SpaceBetween);
    let ring = Style::default().focus_ring(FocusRing::new(3.0).color(Color::WHITE).inset(2.0));
    let none = Style::default().no_focus_ring();
    let quiet = Style::default().focusable(false);
    let cursor = Style::default().cursor(Cursor::Grab);
    let hover = Style::default()
        .on_hover(Paint::background(Color::WHITE))
        .on_pressed(Paint::opacity(0.5))
        .on_focused(Paint::foreground(Color::WHITE))
        .on_disabled(Paint::transform(Transform::scale(0.9)));
    let theme = Theme::dark();
    let _ = theme.token("accent");
    let mut themed = Theme::light();
    themed.set_token("accent", Color::WHITE);
    let motion = Style::default()
        .transition(Transition::new(150))
        .layout_transition(Transition::new(150))
        .enter(Effect::fade(150))
        .exit(Effect::slide(0.0, 8.0, 150))
        .exit(Effect::zoom(0.9, 150))
        .animation(Animation::pulse(0.5, 800))
        .animation(Animation::spin(800))
        .animation(Animation::new(vec![Keyframe::at(0.0).opacity(1.0)], 100));
    let image = ImageOptions::new("x")
        .fit(ImageFit::Cover)
        .tint(ImageTint::Foreground);
    let direction = Style::default()
        .direction(Direction::Rtl)
        .base_direction(Direction::Rtl);
    let auto = Style::default()
        .margin_left_auto()
        .margin_x_auto()
        .margin_y_auto();
    let padding = Style::default().padding_sides(Edges::new(1.0, 2.0, 3.0, 4.0));
    let sides = Style::default().border_sides(Edges::new(0.0, 0.0, 2.0, 0.0));
    let decoration = Style::default()
        .text_decoration(TextDecoration::Underline)
        .text_decoration(TextDecoration::LineThrough);
    let reverse = Style::default().reverse(true);
    let overflow = Style::default().text_overflow(TextOverflow::Ellipsis);
    let blocks = Style::default().blocks_pointer(true);
    let flexed = Style::default().flex(1.0).basis(Length::Px(120.0));
    let web = Style::web().width(Length::Px(200.0));
    let align = Style::default().text_align(TextAlign::Center);
    let line = Style::default().line_height(1.6).letter_spacing(0.5);
    let hidden = Style::default().hidden(true);
    let unclipped = Style::default().unclipped(true);
    let pinned = Style::default().offset(1.0, 2.0).offset_end(1.0, 2.0);
    let z = Style::default().z_index(3);
    ui.row(Style::web().width(Length::Px(200.0)), |ui| {});
    let class = ui.class("name");
    let sheet = style_sheet!("../../examples/theming.style");
    let parsed = StyleSheet::parse("class a { padding: 1 }");
}

fn options() {
    let a = AppOptions {
        stylesheet: Some("x.style".into()),
        theme: ThemeChoice::Fixed(Theme::dark()),
        reduced_motion: true,
        caret_movement: CaretMovement::Logical,
        pressable_cursor: Cursor::Default,
        direction: DirectionChoice::Auto,
        ..AppOptions::default()
    };
    follow_system_reduced_motion(false);
    let mut context = Context::new();
    context.set_caret_movement(CaretMovement::Visual);
    context.set_pressable_cursor(Cursor::Default);
}

#[derive(Clone)]
enum Msg {
    Edit(TextOp),
    Name(String),
    Num(f64),
    Pasted(Clip),
}

struct Doc {
    document: TextDocument,
    rich: RichDocument,
    find: FindState,
}

impl App for Doc {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Edit(op) => self.document.apply_with(op, effects),
            _ => {}
        }
        self.find.apply(&mut self.document, TextOp::Undo, effects);
        effects.copy(Clip::text("x"));
        effects.paste(|clip| Msg::Pasted(clip));
        let clip = Clip::custom("format", vec![1]);
        effects.set_theme(Theme::light());
        effects.set_messages(Some(Box::new(FluentMessages::new("cs", "en").unwrap())));
        effects.set_messages(None);
        effects.set_format(None);
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.code_editor(&self.document, CodeEditorOptions::default(), Msg::Edit);
        ui.text_area(&self.document, CodeEditorOptions::default(), Msg::Edit);
        ui.text_input("Name", "value", |text| Msg::Name(text));
        ui.text_input(TextInput::new("Name").password(), "value", Msg::Name);
        ui.text_input(
            TextInput::new("Name").password_with_reveal(),
            "value",
            Msg::Name,
        );
        ui.number_input(
            "Amount",
            1.0,
            NumberOptions::default()
                .range(0.0, 10.0)
                .step(1.0)
                .decimals(2)
                .suffix(" px"),
            |n| Msg::Num(n),
        );
        let found = suggest("a", &["abc"], 5);
        ui.autocomplete("Name", "a", &found, Msg::Name);
        ui.combo_box("Theme", 0, &["a"], |_| Msg::Name(String::new()));
        ui.menu("Menu", &[MenuItem::new("x")], |_| Msg::Name(String::new()));
        ui.rich_editor(&self.rich, RichEditorOptions::default(), |op: RichOp| {
            Msg::Name(String::new())
        });
        let text = ui.tr("key");
        let text = ui.tr_args("key", &[("count", 3.into())]);
        let text = tr!(ui, "files", count = 3);
        let n = ui.format_number(1.0, 2);
        let d = ui.format_date(Date::new(2026, 9, 21).unwrap(), DateStyle::Long);
        let t = ui.format_time(
            Time {
                hour: 14,
                minute: 5,
                second: 0,
            },
            false,
        );
        let _ = ui.watched_text("x");
        let highlighter = glassmere::syntax::SyntectHighlighter::new("rs", true);
        let m = self.document.matching_bracket_in(0, &mut |_| Vec::new());
        let missing = ui.context().missing_messages();
    }
}

fn fluent() -> Result<(), Box<dyn std::error::Error>> {
    let mut messages = FluentMessages::new("cs", "en")?; // locale, fallback
    messages.load_dir("locales")?; // en.ftl, cs.ftl, ...
    messages.add("cs", "a = b")?;
    let messages = messages.isolating(false);
    Ok(())
}

// The markup snippet of docs/markup.md.
struct Counter {
    view: LiveMarkup,
    values: Values,
}

impl App for Counter {
    type Message = MarkupEvent;

    fn update(&mut self, event: MarkupEvent, _: &mut Effects<'_, MarkupEvent>) {
        // Widgets with `bind` store their own value.
        if self.values.apply(&event) {
            return;
        }
        let count = self
            .values
            .get("count")
            .and_then(Value::number)
            .unwrap_or(0.0);
        match event.name.as_str() {
            "increase" => {
                self.values.set("count", count + 1.0);
            }
            "decrease" => {
                self.values.set("count", count - 1.0);
            }
            _ => {}
        }
    }

    fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
        self.view.show(ui, &self.values, |event| event);
    }
}

fn markup() {
    let m = Markup::parse(include_str!("../../../examples/markup.glass")).unwrap();
    let counter = LiveMarkup::new("counter.glass");
    let defaults = m.defaults();
}
