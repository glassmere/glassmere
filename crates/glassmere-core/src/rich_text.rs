//! Styled runs for read-only rich text blocks.
use alloc::string::String;
use alloc::vec::Vec;
use glassmere_scene::Color;

/// One run of a rich text block. Font size and wrapping belong to the block.
#[derive(Clone, Debug, Default, PartialEq)]
#[must_use]
pub struct RichRun {
    /// The text of the run.
    pub text: String,
    /// Bold weight.
    pub bold: bool,
    /// Italic style.
    pub italic: bool,
    /// Monospace on a subtle background.
    pub code: bool,
    /// Underlined. A link is underlined whether or not this is set.
    pub underline: bool,
    /// Struck through.
    pub strikethrough: bool,
    /// Text colour. `None` takes the block's own colour, or the link colour
    /// for a link.
    pub color: Option<Color>,
    /// Fill behind the run. `None` leaves none, except that a `code` run gets
    /// a subtle one.
    pub background: Option<Color>,
    /// Makes the run a link; the target is reported when it is activated.
    /// Runs that touch and have one target are one link.
    pub link: Option<String>,
}

impl RichRun {
    /// A run of `text` with no styling.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
    /// Sets the run bold.
    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }
    /// Sets the run italic.
    pub fn italic(mut self) -> Self {
        self.italic = true;
        self
    }
    /// Sets the run as inline code: monospace on a subtle background.
    pub fn code(mut self) -> Self {
        self.code = true;
        self
    }
    /// Underlines the run.
    pub fn underline(mut self) -> Self {
        self.underline = true;
        self
    }
    /// Strikes the run through.
    pub fn strikethrough(mut self) -> Self {
        self.strikethrough = true;
        self
    }
    /// Sets the text colour of the run.
    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }
    /// Sets the fill behind the run.
    pub fn background(mut self, color: Color) -> Self {
        self.background = Some(color);
        self
    }
    /// Makes the run a link to `target`, which is reported when the link is
    /// activated.
    pub fn link(mut self, target: impl Into<String>) -> Self {
        self.link = Some(target.into());
        self
    }
}

/// The link each run is part of, counted from zero. Runs that touch and have
/// one target are one link, such as a link with a bold word in it.
pub(crate) fn link_numbers(runs: &[RichRun]) -> impl Iterator<Item = Option<usize>> + '_ {
    let mut count = 0;
    let mut previous = None;
    runs.iter().map(move |run| {
        let target = run.link.as_deref();
        count += usize::from(target.is_some() && target != previous);
        previous = target;
        target.map(|_| count - 1)
    })
}

/// A block of runs, built fluently:
/// `RichText::new().text("See ").link("the docs", "https://…").text(".")`.
#[derive(Clone, Debug, Default, PartialEq)]
#[must_use]
pub struct RichText {
    /// The runs in order. They share one paragraph: the text is the runs' text
    /// joined.
    pub runs: Vec<RichRun>,
}

impl RichText {
    /// A block with no runs.
    pub fn new() -> Self {
        Self::default()
    }
    /// Appends `run`. A run with empty text is dropped.
    pub fn run(mut self, run: RichRun) -> Self {
        if !run.text.is_empty() {
            self.runs.push(run);
        }
        self
    }
    /// Appends `text` with no styling.
    pub fn text(self, text: impl Into<String>) -> Self {
        self.run(RichRun::new(text))
    }
    /// Appends `text` in bold.
    pub fn bold(self, text: impl Into<String>) -> Self {
        self.run(RichRun::new(text).bold())
    }
    /// Appends `text` in italic.
    pub fn italic(self, text: impl Into<String>) -> Self {
        self.run(RichRun::new(text).italic())
    }
    /// Appends `text` as inline code.
    pub fn code(self, text: impl Into<String>) -> Self {
        self.run(RichRun::new(text).code())
    }
    /// Appends `text` as a link to `target`, which is reported when the link
    /// is activated.
    pub fn link(self, text: impl Into<String>, target: impl Into<String>) -> Self {
        self.run(RichRun::new(text).link(target))
    }
    /// The text without any styling.
    #[must_use]
    pub fn plain(&self) -> String {
        self.runs.iter().map(|run| run.text.as_str()).collect()
    }
}
