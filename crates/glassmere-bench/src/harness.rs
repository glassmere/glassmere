//! What every scenario runs on: the window, the workspace's text system, a
//! `Run` of an application, the `Step` a benchmark times, and the fingerprint
//! of what a step left. Kept apart from the applications and the list of
//! scenarios, which only use it.

use glassmere_core::{App, AppDriver, Context, Event, FrameStats, Key, Modifiers, NodeId};
use glassmere_scene::{Point, Rect, Size, TextMeasurer};
use glassmere_text::TextSystem;
use std::collections::HashMap;
use std::fmt::Write as _;

/// The window every scenario runs in.
pub const WINDOW: Size = Size::new(1200.0, 800.0);

/// A text system over the workspace's own font and no system fonts.
#[must_use]
pub fn text_system() -> TextSystem {
    TextSystem::with_fonts([include_bytes!(
        "../../glassmere-render-wgpu/fonts/FiraMono-Regular.ttf"
    )
    .to_vec()])
}

/// A hash of text that is the same on every run and every machine.
#[derive(Clone, Copy)]
pub struct Fingerprint(u64);

impl Default for Fingerprint {
    fn default() -> Self {
        // FNV-1a, 64 bit.
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Fingerprint {
    pub fn add(&mut self, text: &str) {
        for byte in text.as_bytes() {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
        // A boundary, so that two texts do not hash as their concatenation.
        self.0 = (self.0 ^ 0xff).wrapping_mul(0x0100_0000_01b3);
    }

    #[must_use]
    pub fn value(self) -> u64 {
        self.0
    }
}

/// Everything a frame left that an application, a renderer or assistive
/// technology could see: every node in tree order, where the focus and the
/// pointer are, the damage, and the scene.
///
/// Identities are written as places in that order. A node's number says
/// only how many were made before it, which is not something a frame
/// promises, so two trees that differ in nothing else read the same.
pub fn describe(context: &Context) -> String {
    let mut order = Vec::new();
    let mut stack = vec![context.root()];
    while let Some(id) = stack.pop() {
        let Some(node) = context.node(id) else {
            continue;
        };
        stack.extend(node.children.iter().rev().copied());
        order.push((id, node));
    }
    let places: HashMap<NodeId, usize> = order
        .iter()
        .enumerate()
        .map(|(place, (id, _))| (*id, place))
        .collect();
    let mut out = String::new();
    for (_, node) in &order {
        renumber(&format!("{node:?}"), &places, &mut out);
        out.push('\n');
    }
    renumber(
        &format!(
            "focused {:?} hovered {:?}",
            context.focused(),
            context.hovered()
        ),
        &places,
        &mut out,
    );
    #[expect(
        clippy::let_underscore_must_use,
        reason = "writing to a String cannot fail"
    )]
    let _ = write!(
        out,
        "\ndamage {:?}\n{:?}\n",
        context.damage_regions(),
        context.scene()
    );
    out
}

/// Copies `text` into `out` with each `NodeId(n)` written as the node's place.
fn renumber(text: &str, places: &HashMap<NodeId, usize>, out: &mut String) {
    const OPEN: &str = "NodeId(";
    let mut rest = text;
    while let Some(at) = rest.find(OPEN) {
        let digits = at + OPEN.len();
        out.push_str(&rest[..digits]);
        let tail = &rest[digits..];
        let end = tail.find(')').unwrap_or(tail.len());
        let place = tail[..end]
            .parse::<u64>()
            .ok()
            .and_then(|id| places.get(&NodeId(id)));
        match place {
            Some(place) => {
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "writing to a String cannot fail"
                )]
                let _ = write!(out, "#{place}");
            }
            // An identity that is not in the tree.
            None => out.push('?'),
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
}

/// One scenario under way.
pub trait Step {
    /// What a benchmark times and a profiler samples.
    fn step(&mut self);

    /// What the last step left, as text that is the same whenever the
    /// output is. It is not part of what `step` costs.
    fn describe(&mut self) -> String;

    /// What the last frame of the last step reported, for a scenario that
    /// runs frames.
    fn stats(&self) -> Option<FrameStats> {
        None
    }
}

/// An application, the tree it declares into and what measures its text.
pub struct Run<A: App, T: TextMeasurer> {
    pub app: A,
    pub context: Context,
    driver: AppDriver<A::Message>,
    measurer: T,
    pub size: Size,
    /// What the last frame reported.
    pub last: FrameStats,
}

impl<A: App, T: TextMeasurer> Run<A, T> {
    pub fn new(app: A, measurer: T) -> Self {
        let mut run = Self {
            app,
            context: Context::new(),
            driver: AppDriver::new(|| true),
            measurer,
            size: WINDOW,
            last: FrameStats::default(),
        };
        // The first frame builds everything; no scenario is about that one.
        run.frame([]);
        run
    }

    /// One frame: an `update` for each message, then at most one declaration.
    pub fn frame(&mut self, messages: impl IntoIterator<Item = A::Message>) -> FrameStats {
        for message in messages {
            self.driver.send(message);
        }
        self.last = self.driver.frame(
            &mut self.app,
            &mut self.context,
            self.size,
            &mut self.measurer,
        );
        self.last
    }

    /// A press and a release in the middle of `rect`; whether the release
    /// was handled.
    pub fn click(&mut self, rect: Rect) -> bool {
        self.context.event(Event::pointer_moved(Point {
            x: rect.x + rect.width / 2.0,
            y: rect.y + rect.height / 2.0,
        }));
        self.context.event(Event::pointer_down());
        self.context.event(Event::pointer_up())
    }

    /// Whether the key was handled.
    pub fn key(&mut self, key: Key) -> bool {
        self.context.event(Event::KeyDown {
            key,
            modifiers: Modifiers::default(),
            repeat: false,
        })
    }
}

/// A scenario that is frames of an application.
struct Frames<A: App, T: TextMeasurer, F: FnMut(&mut Run<A, T>)> {
    run: Run<A, T>,
    each: F,
}

impl<A: App, T: TextMeasurer, F: FnMut(&mut Run<A, T>)> Step for Frames<A, T, F> {
    fn step(&mut self) {
        (self.each)(&mut self.run);
    }

    fn describe(&mut self) -> String {
        describe(&self.run.context)
    }

    fn stats(&self) -> Option<FrameStats> {
        Some(self.run.last)
    }
}

pub(crate) fn frames<A: App + 'static, T: TextMeasurer + 'static>(
    app: A,
    measurer: T,
    each: impl FnMut(&mut Run<A, T>) + 'static,
) -> Box<dyn Step> {
    Box::new(Frames {
        run: Run::new(app, measurer),
        each,
    })
}
