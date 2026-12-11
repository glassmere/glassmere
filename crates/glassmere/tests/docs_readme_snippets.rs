//! The code the README files of the facade, `glassmere-derive`,
//! `glassmere-fluent`, `glassmere-syntax`, `glassmere-render-wgpu`,
//! `glassmere-image`, `glassmere-markup` and `glassmere-icu` show, compiled
//! as written (with the context they leave out), so that a change to the API
//! breaks this test instead of the README.
#![allow(dead_code, reason = "the snippets are compiled, and none is called")]
#![expect(
    clippy::let_underscore_must_use,
    reason = "the snippets are compiled as the README shows them"
)]
use glassmere::{
    App, AppOptions, Button, CodeEditorOptions, Effects, GpuSetup, TextDocument, TextOp, Ui, run,
};
use std::cell::RefCell;

#[derive(Clone)]
enum Msg {
    Increase,
    Edit(TextOp),
}

/// `crates/glassmere/README.md`, with the `fluent` and `syntax` snippets in
/// the same app.
struct Counter {
    count: u32,
    document: TextDocument,
    highlighter: RefCell<glassmere::syntax::SyntectHighlighter>,
}

impl App for Counter {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Increase => self.count += 1,
            Msg::Edit(_) => {}
        }
        // `crates/glassmere-fluent/README.md`: the catalog is `locales/*.ftl`.
        let _ = || -> Result<(), Box<dyn std::error::Error>> {
            let mut messages = glassmere::fluent::FluentMessages::new("cs-CZ", "en")?;
            messages.load_dir("locales")?;
            effects.set_messages(Some(Box::new(messages)));
            Ok(())
        };
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.label(format!("Count: {}", self.count));
        ui.button(Button::new("Increase").on_click(Msg::Increase));
        // The key `files` is in `examples/locales/en.ftl`, which this crate's
        // manifest names for `tr!`.
        ui.label(glassmere::tr!(ui, "files", count = 3));
        // `crates/glassmere-syntax/README.md`.
        ui.code_editor(
            &self.document,
            CodeEditorOptions {
                label: "Rust source".into(),
                highlighter: Some(&self.highlighter),
                ..CodeEditorOptions::default()
            },
            Msg::Edit,
        );
    }
}

fn start() -> Result<(), Box<dyn std::error::Error>> {
    let counter = Counter {
        count: 0,
        document: TextDocument::from_text(""),
        highlighter: RefCell::new(glassmere::syntax::SyntectHighlighter::new("rs", true)),
    };
    run(AppOptions::default(), counter)?;
    Ok(())
}

/// `crates/glassmere-render-wgpu/README.md`.
fn custom_drawing() -> AppOptions {
    AppOptions {
        gpu: Some(GpuSetup::new(|renderer| {
            renderer.set_custom_draw(
                7,
                Some(Box::new(|draw| {
                    let _ = (draw.rect, draw.scale, draw.target_size);
                })),
            );
        })),
        ..AppOptions::default()
    }
}

/// `crates/glassmere-derive/README.md`.
mod properties {
    use glassmere::{Color, Properties};

    #[derive(Properties)]
    struct Card {
        #[property(group = "Content")]
        title: String,
        #[property(group = "Layout", min = 80.0, max = 420.0, step = 10.0, suffix = " px")]
        width: f64,
        #[property(group = "Appearance")]
        fill: Color,
        #[property(readonly)]
        revision: u32,
    }
}

/// `crates/glassmere-image/README.md`.
fn images() -> Result<(), Box<dyn std::error::Error>> {
    use glassmere::image::{Loader, decode};

    let _image = decode(&std::fs::read("logo.png")?)?;
    let loader = Loader::new(|| { /* request a redraw */ });
    loader.request("photo.jpg".into());
    for (_path, result) in loader.finished() {
        let _: Result<glassmere::Image, glassmere::image::ImageError> = result;
    }
    Ok(())
}

/// `crates/glassmere-markup/README.md`.
#[cfg(feature = "markup")]
mod markup {
    use glassmere::markup::{LiveMarkup, Markup, MarkupEvent, Values};
    use glassmere::{App, Effects, Ui};

    struct Counter {
        view: LiveMarkup,
        values: Values,
    }

    impl App for Counter {
        type Message = MarkupEvent;

        fn update(&mut self, _: MarkupEvent, _: &mut Effects<'_, MarkupEvent>) {}

        fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
            self.view.show(ui, &self.values, |event| event);
        }
    }

    /// The `counter.glass` file of the README parses, and its `data` block
    /// gives `count` the value 3.
    #[test]
    fn the_counter_file_parses() {
        let source = "// counter.glass
data { count: 3 }

column { padding: 24; gap: 12
    label \"Clicked {count} times\"
    row { gap: 8
        button \"Decrease\" { on-click: decrease; enabled: count > 0 }
        button \"Increase\" { on-click: increase }
    }
}
";
        let markup = Markup::parse(source).unwrap();
        let count = markup
            .defaults()
            .get("count")
            .and_then(glassmere::markup::Value::number);
        assert_eq!(count, Some(3.0));
    }
}

/// `crates/glassmere-icu/README.md`: what the two labels print.
#[cfg(feature = "icu")]
mod icu {
    use glassmere::icu::IcuFormat;
    use glassmere::{Context, Date, DateStyle, Effects, LocaleFormat, MonospaceMeasurer, Size, Ui};

    fn update(effects: &mut Effects<'_, ()>) {
        effects.set_format(
            IcuFormat::new("cs-CZ")
                .ok()
                .map(|format| Box::new(format) as Box<dyn LocaleFormat>),
        );
    }

    fn view(ui: &mut Ui<'_, ()>) {
        ui.label(ui.format_number(1234567.5, 2));
        ui.label(ui.format_date(
            Date {
                year: 2026,
                month: 9,
                day: 21,
            },
            DateStyle::Long,
        ));
    }

    /// With `cs-CZ` installed, 1234567.5 is `1 234 567,50` (with no-break
    /// spaces) and 21 September 2026 is `21. září 2026`.
    #[test]
    fn the_printed_values_are_the_ones_in_the_readme() {
        let mut context = Context::new();
        context.set_format(Some(Box::new(IcuFormat::new("cs-CZ").unwrap())));
        context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
            assert_eq!(ui.format_number(1234567.5, 2), "1\u{a0}234\u{a0}567,50");
            let date = Date {
                year: 2026,
                month: 9,
                day: 21,
            };
            assert_eq!(ui.format_date(date, DateStyle::Long), "21. září 2026");
        });
    }
}
