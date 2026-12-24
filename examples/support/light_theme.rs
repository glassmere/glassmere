//! What the examples' light theme tests share: an example's colours must not
//! be written for the dark theme only.
use glassmere::{App, Color, Effects, Primitive, Size, Theme, Ui};
use glassmere_testing::Harness;

/// An application shown with the light theme.
pub struct Light<A>(pub A);

impl<A: App> App for Light<A> {
    type Message = A::Message;

    fn init(&mut self, effects: &mut Effects<'_, A::Message>) {
        effects.set_theme(Theme::light());
        self.0.init(effects);
    }

    fn update(&mut self, message: A::Message, effects: &mut Effects<'_, A::Message>) {
        self.0.update(message, effects);
    }

    fn view(&self, ui: &mut Ui<'_, A::Message>) {
        self.0.view(ui);
    }
}

#[allow(dead_code, reason = "not every example that wraps its app has texts")]
/// The texts of `app` that all but vanish into what is painted behind them
/// under the light theme.
pub fn unreadable<A: App>(app: A, size: Size) -> Vec<String> {
    let mut harness = Harness::app(size, Light(app));
    harness.run();
    let window = Theme::light().window;
    let mut fills = Vec::new();
    let mut found = Vec::new();
    for primitive in &harness.context().scene().primitives {
        let (rect, color, text): (_, Color, &str) = match primitive {
            Primitive::Quad { rect, color, .. } => {
                // Only what covers what is under it counts as a ground.
                if color.3 == 255 {
                    fills.push((*rect, *color));
                }
                continue;
            }
            Primitive::Text {
                rect, text, color, ..
            }
            | Primitive::StyledText {
                rect, text, color, ..
            } => (rect, *color, text),
            _ => continue,
        };
        let (x, y) = (rect.x + 1.0, rect.y + rect.height / 2.0);
        let ground = fills
            .iter()
            .rev()
            .find(|(r, _)| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height)
            .map_or(window, |(_, color)| *color);
        // Disabled controls are faint on purpose.
        let faint = color == Theme::light().text_disabled;
        if !text.is_empty() && !faint && color.contrast_ratio(ground) < 3.0 {
            found.push(format!("{text:?}: {color:?} on {ground:?}"));
        }
    }
    found
}
