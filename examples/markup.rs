//! A view written in `markup.glass` instead of Rust. Edit that file while
//! this runs and the window follows; `glassmere-designer` edits it visually.
use glassmere::markup::{LiveMarkup, Markup, MarkupEvent, Value, Values};
use glassmere::{App, AppOptions, Effects, Ui, run};

const VIEW: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/markup.glass");

struct Example {
    view: LiveMarkup,
    values: Values,
}

impl App for Example {
    type Message = MarkupEvent;

    fn update(&mut self, event: MarkupEvent, _effects: &mut Effects<'_, MarkupEvent>) {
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
            "increase" => self.values.set("count", count + 1.0),
            "decrease" => self.values.set("count", count - 1.0),
            "reset" => self.values.set("count", 0),
            _ => return,
        };
    }

    fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
        self.view.show(ui, &self.values, |event| event);
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    // The file's `data` block is what the application starts from as well.
    let values = Markup::parse(include_str!("markup.glass"))?
        .defaults()
        .clone();
    run(
        AppOptions {
            title: "Glassmere / Markup".into(),
            frame_limit: smoke.then_some(2),
            ..AppOptions::default()
        },
        Example {
            view: LiveMarkup::new(VIEW),
            values,
        },
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "support/small_window.rs"]
mod small_window;

#[cfg(test)]
#[path = "support/light_theme.rs"]
mod light_theme;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::small_window::{SMALL, assert_page_reachable, page_scroll};
    use glassmere::Size;
    use glassmere_testing::Harness;

    /// The view the example shows, read from the file directly: the harness
    /// has no host to deliver a watched file.
    struct Static(Markup, Values);

    impl App for Static {
        type Message = MarkupEvent;

        fn update(&mut self, _: MarkupEvent, _: &mut Effects<'_, MarkupEvent>) {}

        fn view(&self, ui: &mut Ui<'_, MarkupEvent>) {
            self.0.show(ui, &self.1, |event| event);
        }
    }

    fn example(size: Size) -> Harness<Static> {
        let markup = Markup::parse(include_str!("markup.glass")).expect("the view parses");
        let values = markup.defaults().clone();
        Harness::app(size, Static(markup, values))
    }

    #[test]
    fn the_default_window_shows_the_whole_page() {
        assert_eq!(
            page_scroll(&example(AppOptions::default().size)).maximum,
            0.0
        );
    }

    #[test]
    fn a_small_window_scrolls_to_the_tasks() {
        assert_page_reachable(&mut example(SMALL), SMALL);
    }

    #[test]
    fn the_view_is_readable_under_the_light_theme() {
        let markup = Markup::parse(include_str!("markup.glass")).expect("the view parses");
        let values = markup.defaults().clone();
        let size = AppOptions::default().size;
        assert_eq!(
            crate::light_theme::unreadable(Static(markup, values), size),
            Vec::<String>::new()
        );
    }
}
