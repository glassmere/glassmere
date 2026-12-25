//! A miniature IDE over a small project that lives in memory.
//!
//! The explorer on the left is a tree view of the project's files. Opening a
//! file adds a tab to the editor group, which is a dock: drag a tab onto an
//! edge of another group to split the editors, or drag Problems and Outline
//! wherever suits. Each file is a `TextDocument` with its own undo history,
//! find bar and diagnostics, so closing a tab with unsaved changes keeps them
//! until the file is opened again. Rust and Markdown are coloured by
//! `SyntectHighlighter`; TOML, which syntect's bundled grammars lack, is
//! coloured by a `Highlighter` written here, to show how small one is. A
//! stand-in lint marks TODO, FIXME and `unwrap()`, and the status bar reports
//! the caret, the file type and the problem counts.
//!
//! Ctrl+F and Ctrl+H search and replace inside an editor, Ctrl+S saves, and F12
//! opens the inspector of the host.
//!
//! Run it with `cargo run -p glassmere-examples --example ide`; add `--smoke`
//! to draw three frames and exit.
#![expect(clippy::print_stdout, reason = "an example reports on standard output")]
use glassmere::syntax::SyntectHighlighter;
use glassmere::{
    Align, App, AppOptions, Button, CodeEditorOptions, Color, Command, Diagnostic, DockAction,
    DockLayout, DockNode, DockOptions, DockPanel, DockTabs, DockTarget, DockZone, EditorCommand,
    Effects, FindState, GridMsg, HighlightSpan, Highlighter, ItemId, Justify, Label, Length,
    ListModel, ListState, Severity, Shortcut, Size, Style, TextDocument, TextOp, TextWrap, Theme,
    Toast, TreeItem, TreeModel, Ui, UiWidgets, VirtualListOptions, run,
};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Range;

const CARGO_TOML: &str = r#"[package]
name = "wordcount"
version = "0.3.1"
edition = "2024"
description = "Counts words, lines and bytes."

[dependencies]
# TODO: replace with clap once the flags settle.
lexopt = "0.3"

[features]
default = ["unicode"]
unicode = []
"#;

const README: &str = r#"# wordcount

A small command line tool that counts words, lines and bytes in text files.

## Usage

    wordcount [--lines] [--bytes] FILE...

## Status

The tokenizer handles ASCII and Unicode word boundaries. Hyphenated words
count as one word; see the design notes for why.

TODO: document the exit codes.
"#;

const DESIGN: &str = r#"# Design notes

## Tokenizer

Words are runs of alphanumeric characters. An apostrophe or a hyphen between
two such characters stays inside the word, so `don't` and `well-known` are one
word each.

## Configuration

Flags are read once at start and passed down as a `Config`. Nothing reads the
environment after that.

## Open questions

- Should `--bytes` count the bytes read, or the bytes of the decoded text?
- FIXME: decide how to treat a file that is not valid UTF-8.
"#;

const MAIN_RS: &str = r#"use std::process::ExitCode;
use wordcount::{Config, count_file};

fn main() -> ExitCode {
    let config = match Config::from_args(std::env::args().skip(1)) {
        Ok(config) => config,
        Err(message) => {
            eprintln!("wordcount: {message}");
            return ExitCode::from(2);
        }
    };
    let mut failed = false;
    for path in &config.files {
        match count_file(path, &config) {
            Ok(counts) => println!("{counts} {path}"),
            Err(error) => {
                eprintln!("wordcount: {path}: {error}");
                failed = true;
            }
        }
    }
    if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}
"#;

const LIB_RS: &str = r#"//! Counts words, lines and bytes.
mod config;
mod tokenizer;

pub use config::Config;
pub use tokenizer::words;

use std::fmt;
use std::fs;
use std::io;

/// What was counted in one file.
#[derive(Debug, Default, PartialEq)]
pub struct Counts {
    pub words: usize,
    pub lines: usize,
    pub bytes: usize,
}

impl fmt::Display for Counts {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{:>8} {:>8} {:>8}", self.lines, self.words, self.bytes)
    }
}

pub fn count_text(text: &str) -> Counts {
    Counts {
        words: words(text).count(),
        lines: text.lines().count(),
        bytes: text.len(),
    }
}

pub fn count_file(path: &str, config: &Config) -> io::Result<Counts> {
    let text = fs::read_to_string(path)?;
    let mut counts = count_text(&text);
    if !config.lines {
        counts.lines = 0;
    }
    // FIXME: the byte count ignores the byte order mark.
    if !config.bytes {
        counts.bytes = 0;
    }
    Ok(counts)
}
"#;

const TOKENIZER_RS: &str = r#"/// The words of `text`: runs of letters and digits, where an apostrophe or a
/// hyphen between two of them stays inside the word.
pub fn words(text: &str) -> impl Iterator<Item = &str> {
    let mut start = None;
    let mut chars = text.char_indices().peekable();
    let mut found = Vec::new();
    while let Some((at, ch)) = chars.next() {
        let inside = ch.is_alphanumeric()
            || (matches!(ch, '\'' | '-')
                && start.is_some()
                && chars.peek().is_some_and(|(_, next)| next.is_alphanumeric()));
        match (inside, start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                found.push(&text[from..at]);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        found.push(&text[from..]);
    }
    // TODO: yield lazily instead of collecting.
    found.into_iter()
}
"#;

const CONFIG_RS: &str = r#"/// What the command line asked for.
#[derive(Debug, Default)]
pub struct Config {
    pub files: Vec<String>,
    pub lines: bool,
    pub bytes: bool,
}

impl Config {
    pub fn from_args(args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut config = Self::default();
        for arg in args {
            match arg.as_str() {
                "--lines" => config.lines = true,
                "--bytes" => config.bytes = true,
                flag if flag.starts_with("--") => return Err(format!("unknown flag {flag}")),
                _ => config.files.push(arg),
            }
        }
        if config.files.is_empty() {
            return Err("no files given".into());
        }
        Ok(config)
    }
}
"#;

const COUNT_TEST_RS: &str = r#"use wordcount::{Counts, count_text, words};

#[test]
fn hyphens_and_apostrophes_stay_inside_words() {
    let found: Vec<_> = words("a well-known don't").collect();
    assert_eq!(found, ["a", "well-known", "don't"]);
}

#[test]
fn counts_a_short_text() {
    let counts = count_text("one two\nthree\n");
    assert_eq!(counts, Counts { words: 3, lines: 2, bytes: 14 });
    let first = words("").next().unwrap();
    assert_eq!(first, "");
}
"#;

/// A file of the project: its path and the text last saved.
struct ProjectFile {
    path: &'static str,
    saved: String,
}

/// Directories first, then files, as an explorer lists them.
fn project() -> Vec<ProjectFile> {
    [
        ("docs/design.md", DESIGN),
        ("src/config.rs", CONFIG_RS),
        ("src/lib.rs", LIB_RS),
        ("src/main.rs", MAIN_RS),
        ("src/tokenizer.rs", TOKENIZER_RS),
        ("tests/count.rs", COUNT_TEST_RS),
        ("Cargo.toml", CARGO_TOML),
        ("README.md", README),
    ]
    .into_iter()
    .map(|(path, text)| ProjectFile {
        path,
        saved: text.into(),
    })
    .collect()
}

/// A directory's item id is this plus its number; a file's is its index in
/// the project.
const DIRECTORY: u64 = 1000;

/// The explorer's model: one item per file and per directory they sit in.
fn explorer(files: &[ProjectFile]) -> TreeModel {
    let mut items: Vec<TreeItem> = Vec::new();
    let mut directories: Vec<String> = Vec::new();
    for (index, file) in files.iter().enumerate() {
        let parts: Vec<&str> = file.path.split('/').collect();
        let mut parent = None;
        let mut prefix = String::new();
        for (depth, part) in parts.iter().enumerate() {
            if depth + 1 == parts.len() {
                items.push(TreeItem {
                    id: ItemId(index as u64),
                    parent,
                    label: (*part).into(),
                    ..TreeItem::default()
                });
                break;
            }
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(part);
            let number = directories
                .iter()
                .position(|directory| *directory == prefix)
                .unwrap_or_else(|| {
                    directories.push(prefix.clone());
                    items.push(TreeItem {
                        id: ItemId(DIRECTORY + directories.len() as u64 - 1),
                        parent,
                        label: (*part).into(),
                        ..TreeItem::default()
                    });
                    directories.len() - 1
                });
            parent = Some(ItemId(DIRECTORY + number as u64));
        }
    }
    let mut tree = TreeModel::new(items).expect("every path is its own item");
    tree.expand_many((0..directories.len() as u64).map(|number| ItemId(DIRECTORY + number)));
    tree
}

/// What a file is, from its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileType {
    Rust,
    Toml,
    Markdown,
}

impl FileType {
    fn of(path: &str) -> Self {
        match path.rsplit('.').next() {
            Some("rs") => Self::Rust,
            Some("toml") => Self::Toml,
            _ => Self::Markdown,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::Toml => "TOML",
            Self::Markdown => "Markdown",
        }
    }
}

/// A stand-in for a language server: every TODO warns, every FIXME is an
/// error, and an `unwrap()` is worth a mention.
fn lint(document: &TextDocument) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for (marker, severity, message, whole_word) in [
        ("TODO", Severity::Warning, "TODO: unfinished work", true),
        ("FIXME", Severity::Error, "FIXME: known defect", true),
        (
            "unwrap()",
            Severity::Info,
            "unwrap() panics instead of reporting an error",
            false,
        ),
    ] {
        for range in document.find_all(marker, true, whole_word) {
            diagnostics.push(Diagnostic {
                range,
                severity,
                message: message.into(),
            });
        }
    }
    diagnostics.sort_by_key(|diagnostic| diagnostic.range.start);
    diagnostics
}

/// A highlighter of TOML: comments, `[tables]`, keys, strings and numbers.
/// It has no state between lines, so it never needs to be told what changed.
struct TomlHighlighter {
    dark: bool,
}

impl TomlHighlighter {
    fn colors(&self) -> [Color; 5] {
        // Comment, table, key, string, number.
        if self.dark {
            [
                Color::rgb(101, 115, 126),
                Color::rgb(235, 203, 139),
                Color::rgb(143, 161, 179),
                Color::rgb(163, 190, 140),
                Color::rgb(208, 135, 112),
            ]
        } else {
            [
                Color::rgb(110, 118, 129),
                Color::rgb(130, 80, 223),
                Color::rgb(5, 80, 174),
                Color::rgb(10, 48, 105),
                Color::rgb(207, 34, 46),
            ]
        }
    }

    fn spans(&self, line: &str) -> Vec<HighlightSpan> {
        let [comment, table, key, string, number] = self.colors();
        let span = |range: Range<usize>, color, italic| HighlightSpan {
            range,
            color,
            weight: None,
            italic,
        };
        let trimmed = line.trim_start();
        let start = line.len() - trimmed.len();
        let mut spans = Vec::new();
        if trimmed.starts_with('#') {
            spans.push(span(start..line.len(), comment, true));
            return spans;
        }
        if trimmed.starts_with('[') {
            let end = trimmed.find(']').map_or(line.len(), |at| start + at + 1);
            spans.push(span(start..end, table, false));
            return spans;
        }
        let Some(equals) = line.find('=') else {
            return spans;
        };
        spans.push(span(start..equals, key, false));
        let mut at = equals + 1;
        while let Some(ch) = line[at..].chars().next() {
            let length = ch.len_utf8();
            match ch {
                '#' => {
                    spans.push(span(at..line.len(), comment, true));
                    break;
                }
                quote @ ('"' | '\'') => {
                    // Only a basic string, in double quotes, has escapes.
                    let mut escaped = false;
                    let close = line[at + 1..].char_indices().find(|&(_, ch)| {
                        let closes = ch == quote && !escaped;
                        escaped = quote == '"' && ch == '\\' && !escaped;
                        closes
                    });
                    let end = close.map_or(line.len(), |(close, _)| at + close + 2);
                    spans.push(span(at..end, string, false));
                    at = end;
                }
                digit if digit.is_ascii_digit() => {
                    let end = line[at..]
                        .find(|ch: char| !(ch.is_ascii_digit() || ch == '.'))
                        .map_or(line.len(), |stop| at + stop);
                    spans.push(span(at..end, number, false));
                    at = end;
                }
                _ => at += length,
            }
        }
        spans
    }
}

impl Highlighter for TomlHighlighter {
    fn highlight(&mut self, document: &TextDocument, line: usize) -> Vec<HighlightSpan> {
        self.spans(&document.line(line))
    }
}

/// The colouring of one file in one theme, whichever way it is made.
enum Colouring {
    Syntect(Box<SyntectHighlighter>),
    Toml(TomlHighlighter),
}

impl Colouring {
    fn new(file_type: FileType, dark: bool) -> Self {
        match file_type {
            FileType::Rust => Self::Syntect(Box::new(SyntectHighlighter::new("rs", dark))),
            FileType::Markdown => Self::Syntect(Box::new(SyntectHighlighter::new("md", dark))),
            FileType::Toml => Self::Toml(TomlHighlighter { dark }),
        }
    }
}

impl Highlighter for Colouring {
    fn begin(&mut self, document: &TextDocument) {
        match self {
            Self::Syntect(highlighter) => highlighter.begin(document),
            Self::Toml(highlighter) => highlighter.begin(document),
        }
    }

    fn highlight(&mut self, document: &TextDocument, line: usize) -> Vec<HighlightSpan> {
        match self {
            Self::Syntect(highlighter) => highlighter.highlight(document, line),
            Self::Toml(highlighter) => highlighter.highlight(document, line),
        }
    }

    fn strings_and_comments(&mut self, document: &TextDocument, line: usize) -> Vec<Range<usize>> {
        match self {
            Self::Syntect(highlighter) => highlighter.strings_and_comments(document, line),
            Self::Toml(highlighter) => highlighter.strings_and_comments(document, line),
        }
    }

    fn pending(&self) -> bool {
        match self {
            Self::Syntect(highlighter) => highlighter.pending(),
            Self::Toml(highlighter) => highlighter.pending(),
        }
    }
}

/// An open file: its text, its find bar and what the lint found.
struct Buffer {
    document: TextDocument,
    find: FindState,
    diagnostics: Vec<Diagnostic>,
    /// One highlighter per window theme; the view reads the one that fits,
    /// and the editor fills it as it declares.
    dark: RefCell<Colouring>,
    light: RefCell<Colouring>,
}

impl Buffer {
    fn new(file: &ProjectFile) -> Self {
        let document = TextDocument::from_text(&file.saved);
        let file_type = FileType::of(file.path);
        Self {
            diagnostics: lint(&document),
            document,
            find: FindState::default(),
            dark: RefCell::new(Colouring::new(file_type, true)),
            light: RefCell::new(Colouring::new(file_type, false)),
        }
    }

    /// Applies an edit, a caret move or a change of the find bar, and lints
    /// again when the text changed.
    fn apply(&mut self, op: TextOp, effects: &mut Effects<'_, Msg>) {
        let revision = self.document.revision();
        self.find.apply(&mut self.document, op, effects);
        if self.document.revision() != revision {
            self.diagnostics = lint(&self.document);
        }
    }

    /// `(errors, warnings)`.
    fn problems(&self) -> (usize, usize) {
        let count = |severity| {
            self.diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.severity == severity)
                .count()
        };
        (count(Severity::Error), count(Severity::Warning))
    }
}

/// `1 error`, `2 errors`: the noun agrees with the number.
fn plural(number: usize, noun: &str) -> String {
    format!("{number} {noun}{}", if number == 1 { "" } else { "s" })
}

/// The lines that start something worth jumping to: items of Rust, headings
/// of Markdown, tables of TOML. A line number and the text to show.
fn symbols(file_type: FileType, document: &TextDocument) -> Vec<(usize, String)> {
    const ITEMS: [&str; 11] = [
        "pub fn ",
        "fn ",
        "pub struct ",
        "struct ",
        "pub enum ",
        "enum ",
        "pub trait ",
        "trait ",
        "impl ",
        "pub mod ",
        "mod ",
    ];
    (0..document.len_lines())
        .filter_map(|line| {
            let text = document.line(line);
            let trimmed = text.trim();
            let symbol = match file_type {
                FileType::Rust => ITEMS
                    .iter()
                    .any(|item| trimmed.starts_with(item))
                    .then(|| trimmed.trim_end_matches(['{', ';', ' ']).to_owned()),
                FileType::Markdown => trimmed
                    .starts_with('#')
                    .then(|| trimmed.trim_start_matches('#').trim().to_owned()),
                FileType::Toml => trimmed.starts_with('[').then(|| trimmed.to_owned()),
            };
            symbol.map(|symbol| (line, symbol))
        })
        .collect()
}

#[derive(Clone, Debug)]
enum Msg {
    /// A row of the explorer was chosen or opened.
    Explorer(GridMsg),
    /// A tab was dragged, selected or closed, or a divider moved.
    Dock(DockAction),
    /// An edit, a caret move or a find bar change in a file's editor.
    Edit(usize, TextOp),
    /// Open a file and put the caret at a char offset of it.
    Goto {
        file: usize,
        offset: usize,
    },
    Save,
    SaveAll,
    /// Opens the find bar, with the replace row when asked.
    Find {
        replace: bool,
    },
    ResetLayout,
    Dark(bool),
}

struct Ide {
    project: Vec<ProjectFile>,
    explorer: TreeModel,
    explorer_state: ListState,
    /// Every file opened so far, whether its tab is still there or not.
    buffers: BTreeMap<usize, Buffer>,
    layout: DockLayout,
    /// The file the status bar, the problems and the outline are about: the
    /// last one whose tab was chosen or whose editor was used.
    current: Option<usize>,
    notice: String,
}

fn default_layout() -> DockLayout {
    DockLayout::new(DockNode::row(
        0.2,
        DockNode::tabs(["explorer"]),
        DockNode::column(
            0.72,
            DockNode::tabs(["welcome"]),
            DockNode::tabs(["problems", "outline"]),
        ),
    ))
}

impl Ide {
    fn new() -> Self {
        let project = project();
        let explorer = explorer(&project);
        let mut ide = Self {
            project,
            explorer,
            explorer_state: ListState::default(),
            buffers: BTreeMap::new(),
            layout: default_layout(),
            current: None,
            notice: String::from("Ready"),
        };
        ide.open(ide.file_named("src/main.rs"));
        ide
    }

    fn file_named(&self, path: &str) -> usize {
        self.project
            .iter()
            .position(|file| file.path == path)
            .expect("a file of the project")
    }

    /// The file a dock panel shows, for the panels that are files.
    fn file_of(&self, panel: &str) -> Option<usize> {
        self.project.iter().position(|file| file.path == panel)
    }

    fn panels(&self) -> Vec<DockPanel> {
        let mut panels = vec![
            DockPanel::pinned("welcome", "Welcome"),
            DockPanel::pinned("explorer", "Explorer"),
            DockPanel::pinned("problems", "Problems"),
            DockPanel::pinned("outline", "Outline"),
        ];
        for (file, buffer) in &self.buffers {
            let name = self.project[*file].path.rsplit('/').next().unwrap_or("");
            let modified = if buffer.document.is_modified() {
                " ●"
            } else {
                ""
            };
            panels.push(DockPanel::new(
                self.project[*file].path,
                format!("{name}{modified}"),
            ));
        }
        panels
    }

    /// Makes the file the one in use, and selects it in the explorer.
    fn make_current(&mut self, file: usize) {
        if self.current != Some(file) {
            self.current = Some(file);
            self.explorer_state.select(Some(ItemId(file as u64)));
        }
    }

    /// Opens a file: a tab next to the one in use, or the welcome tab, or
    /// just chooses it if it is open already.
    fn open(&mut self, file: usize) {
        self.buffers
            .entry(file)
            .or_insert_with(|| Buffer::new(&self.project[file]));
        let path = self.project[file].path;
        if !self.layout.activate(path) {
            let anchor = self
                .current
                .map(|current| self.project[current].path)
                .filter(|path| self.layout.contains(path))
                .unwrap_or("welcome");
            self.layout.show(path);
            self.layout.move_panel(
                path,
                DockTarget::Group {
                    anchor: anchor.into(),
                    zone: DockZone::Center,
                },
            );
        }
        self.make_current(file);
    }

    /// After a tab went away: the file in use is one that still has a tab,
    /// the one a tab strip shows where there is one. `strip` is what shared
    /// the old file's strip, which is looked at first.
    fn keep_current_open(&mut self, strip: &[String]) {
        let open = |file: &usize| self.layout.contains(self.project[*file].path);
        if self.current.as_ref().is_some_and(open) {
            return;
        }
        let mut groups = tab_groups(&self.layout);
        groups.sort_by_key(|tabs| !tabs.panels.iter().any(|panel| strip.contains(panel)));
        self.current = groups
            .iter()
            .filter_map(|tabs| tabs.panels.get(tabs.active))
            .find_map(|panel| self.file_of(panel))
            .or_else(|| self.buffers.keys().copied().find(open));
        if let Some(file) = self.current {
            self.explorer_state.select(Some(ItemId(file as u64)));
        }
    }

    fn save(&mut self, file: usize) {
        if let Some(buffer) = self.buffers.get_mut(&file) {
            self.project[file].saved = buffer.document.text();
            buffer.document.mark_saved();
            self.notice = format!("Saved {}", self.project[file].path);
        }
    }

    /// The tabs that are in the layout.
    fn open_files(&self) -> Vec<usize> {
        self.buffers
            .keys()
            .copied()
            .filter(|file| self.layout.contains(self.project[*file].path))
            .collect()
    }

    fn welcome(&self, ui: &mut Ui<'_, Msg>) {
        let muted = ui.theme().text_muted;
        let body = Style::default()
            .wrap(TextWrap::Word)
            .width(Length::Percent(1.0))
            .foreground(muted);
        ui.label(Label::new("wordcount").style(Style::default().font_size(24.0)));
        ui.label(
            Label::new(
                "A project of eight files, kept in memory. Open one from the explorer; \
                 Save writes it back to memory, and nothing touches the disk.",
            )
            .style(body.clone()),
        );
        for line in [
            "Ctrl+F and Ctrl+H search and replace in the editor, F3 steps to the next match.",
            "Ctrl+S saves the file in use, Ctrl+Shift+S saves them all.",
            "Click a problem or an outline entry to jump to it.",
            "Drag a tab onto an edge of an editor to split the editors, or onto another tab \
             strip to join it. Right-click a tab for the same moves as a menu.",
            "F12 opens the inspector.",
        ] {
            ui.keyed(line, |ui| ui.label(Label::new(line).style(body.clone())));
        }
    }

    fn tree(&self, ui: &mut Ui<'_, Msg>) {
        let options = VirtualListOptions {
            label: "Project files".into(),
            row_height: 28.0,
            style: Style::default().width(Length::Percent(1.0)),
            ..VirtualListOptions::default()
        }
        .filling();
        let muted = ui.theme().text_muted;
        ui.tree_view_with(
            &self.explorer,
            &self.explorer_state,
            options,
            Msg::Explorer,
            |ui, model, index, _| {
                let item = model.item_id(index);
                let file = (item.0 < DIRECTORY).then_some(item.0 as usize);
                let modified = file
                    .and_then(|file| self.buffers.get(&file))
                    .is_some_and(|buffer| buffer.document.is_modified());
                // A file has no mark, so one at the top level starts where a
                // folder's mark does rather than under a folder's name.
                let prefix = match model.expanded(index) {
                    Some(true) => "▾  ",
                    Some(false) => "▸  ",
                    None => "",
                };
                ui.keyed("label", |ui| {
                    ui.label(
                        Label::new(format!(
                            "{prefix}{}{}",
                            model.label(index),
                            if modified { "  ●" } else { "" }
                        ))
                        .style(Style {
                            width: Length::Percent(1.0),
                            padding: 6.0,
                            foreground: file.is_none().then_some(muted),
                            ..Style::default()
                        }),
                    );
                });
            },
        );
    }

    /// The problems of every open file, errors first within a file.
    fn problems(&self, ui: &mut Ui<'_, Msg>) {
        let theme = ui.theme().clone();
        let mut any = false;
        let row = Style::button()
            .width(Length::Percent(1.0))
            .padding(6.0)
            .background(Color::TRANSPARENT);
        ui.scroll(
            Style::default()
                .width(Length::Percent(1.0))
                .grow(1.0)
                .shrink(1.0)
                .gap(2.0),
            |ui| {
                for file in self.open_files() {
                    let buffer = &self.buffers[&file];
                    for diagnostic in &buffer.diagnostics {
                        any = true;
                        let (line, _) = buffer.document.position(diagnostic.range.start);
                        let (mark, color) = match diagnostic.severity {
                            Severity::Error => ("✕", theme.danger),
                            Severity::Warning => ("▲", theme.text),
                            _ => ("●", theme.accent),
                        };
                        let key = format!("{file}:{}", diagnostic.range.start);
                        ui.keyed(key, |ui| {
                            ui.row(Style::default().width(Length::Percent(1.0)), |ui| {
                                ui.button(
                                    Button::new(format!(
                                        "{mark}  {}   {}:{}",
                                        diagnostic.message,
                                        self.project[file].path,
                                        line + 1
                                    ))
                                    .style(row.clone().foreground(color))
                                    .on_click(Msg::Goto {
                                        file,
                                        offset: diagnostic.range.start,
                                    }),
                                );
                            });
                        });
                    }
                }
                if !any {
                    ui.label(
                        Label::new("No problems in the open files.")
                            .style(Style::default().foreground(theme.text_muted)),
                    );
                }
            },
        );
    }

    fn outline(&self, ui: &mut Ui<'_, Msg>) {
        let muted = ui.theme().text_muted;
        let Some(file) = self.current else {
            ui.label(Label::new("Nothing is open.").style(Style::default().foreground(muted)));
            return;
        };
        let document = &self.buffers[&file].document;
        let row = Style::button()
            .width(Length::Percent(1.0))
            .padding(6.0)
            .background(Color::TRANSPARENT);
        ui.scroll(
            Style::default()
                .width(Length::Percent(1.0))
                .grow(1.0)
                .shrink(1.0)
                .gap(2.0),
            |ui| {
                for (line, symbol) in symbols(FileType::of(self.project[file].path), document) {
                    ui.keyed(line.to_string(), |ui| {
                        ui.button(
                            Button::new(format!("{:>4}  {symbol}", line + 1))
                                .style(row.clone())
                                .on_click(Msg::Goto {
                                    file,
                                    offset: document.offset(line, 0),
                                }),
                        )
                    });
                }
            },
        );
    }

    fn editor(&self, ui: &mut Ui<'_, Msg>, file: usize) {
        let Some(buffer) = self.buffers.get(&file) else {
            return;
        };
        let dark = ui.theme().is_dark();
        let highlighter: &RefCell<dyn Highlighter> =
            if dark { &buffer.dark } else { &buffer.light };
        // The key lets `Msg::Goto` ask for the focus with `request_focus`.
        ui.keyed(editor_key(file), |ui| {
            ui.code_editor(
                &buffer.document,
                CodeEditorOptions {
                    label: format!("{} editor", self.project[file].path),
                    style: Style::default()
                        .width(Length::Percent(1.0))
                        .grow(1.0)
                        .shrink(1.0)
                        .padding(4.0),
                    highlighter: Some(highlighter),
                    find: Some(&buffer.find),
                    diagnostics: &buffer.diagnostics,
                    ..CodeEditorOptions::default()
                },
                move |op| Msg::Edit(file, op),
            );
        });
    }

    fn panel(&self, ui: &mut Ui<'_, Msg>, id: &str) {
        match id {
            "welcome" => self.welcome(ui),
            "explorer" => self.tree(ui),
            "problems" => self.problems(ui),
            "outline" => self.outline(ui),
            path => {
                if let Some(file) = self.file_of(path) {
                    self.editor(ui, file);
                }
            }
        }
    }

    fn status_bar(&self, ui: &mut Ui<'_, Msg>) {
        let theme = ui.theme().clone();
        let bar = Style::default()
            .width(Length::Percent(1.0))
            .padding(6.0)
            .gap(18.0)
            .align_items(Align::Center)
            .wrap_items(true)
            .background(theme.surface);
        let small = Style::default().font_size(13.0);
        ui.row(bar, |ui| {
            let Some(file) = self.current else {
                ui.label(Label::new("No file open").style(small.clone()));
                return;
            };
            let buffer = &self.buffers[&file];
            let document = &buffer.document;
            let (line, byte) = document.position(document.primary().cursor);
            let column = document.line(line)[..byte].chars().count() + 1;
            let (errors, warnings) = buffer.problems();
            let path = self.project[file].path;
            ui.label(Label::new(path).style(small.clone().font_weight(700)));
            ui.label(Label::new(format!("Ln {}, Col {column}", line + 1)).style(small.clone()));
            if document.selections().len() > 1 {
                ui.label(
                    Label::new(format!("{} cursors", document.selections().len()))
                        .style(small.clone()),
                );
            }
            ui.label(Label::new(FileType::of(path).name()).style(small.clone()));
            ui.label(Label::new("UTF-8  ·  LF").style(small.clone()));
            // Only the error colour is read as text: the light theme's warning is
            // 3.2 : 1 on the bar, short of the 4.5 : 1 words need. The same goes
            // for the rows of the problems panel.
            let problems = Style {
                foreground: Some(if errors > 0 {
                    theme.danger
                } else {
                    theme.text_muted
                }),
                ..small.clone()
            };
            ui.label(
                Label::new(format!(
                    "{}, {}",
                    plural(errors, "error"),
                    plural(warnings, "warning")
                ))
                .style(problems),
            );
            ui.label(
                Label::new(if document.is_modified() {
                    "modified"
                } else {
                    "saved"
                })
                .style(small.clone().foreground(theme.text_muted)),
            );
            ui.label(Label::new(&self.notice).style(small.clone().foreground(theme.text_muted)));
        });
    }
}

impl App for Ide {
    type Message = Msg;

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Explorer(GridMsg::Select(id)) => {
                if id.0 < DIRECTORY {
                    self.open(id.0 as usize);
                } else {
                    // The arrow keys select too: passing a folder leaves it be.
                    self.explorer_state.select(Some(id));
                }
            }
            Msg::Explorer(GridMsg::Activate(id)) => {
                if id.0 < DIRECTORY {
                    self.open(id.0 as usize);
                } else if let Some(index) = self.explorer.index_of(id) {
                    let open = self.explorer.expanded(index) == Some(false);
                    self.explorer.set_expanded(id, open);
                }
            }
            Msg::Explorer(GridMsg::Expand { row, open }) => {
                self.explorer.set_expanded(row, open);
            }
            Msg::Explorer(_) => {}
            Msg::Dock(action) => {
                let selected = match &action {
                    DockAction::Select(panel) => self.file_of(panel),
                    _ => None,
                };
                let strip = self
                    .current
                    .and_then(|file| self.layout.group_of(self.project[file].path))
                    .map(<[String]>::to_vec)
                    .unwrap_or_default();
                let changed = self.layout.apply(action);
                // Choosing the tab a strip already shows changes no layout.
                if let Some(file) = selected {
                    self.make_current(file);
                }
                if changed {
                    self.keep_current_open(&strip);
                }
            }
            Msg::Edit(file, op) => {
                if let Some(buffer) = self.buffers.get_mut(&file) {
                    buffer.apply(op, effects);
                    self.make_current(file);
                }
            }
            Msg::Goto { file, offset } => {
                self.open(file);
                if let Some(buffer) = self.buffers.get_mut(&file) {
                    buffer.document.set_selection(offset, offset);
                }
                effects.request_focus(editor_key(file));
            }
            Msg::Save => {
                if let Some(file) = self.current {
                    self.save(file);
                    effects.toast(Toast::success(self.notice.clone()));
                }
            }
            Msg::SaveAll => {
                let modified: Vec<usize> = self
                    .buffers
                    .iter()
                    .filter(|(_, buffer)| buffer.document.is_modified())
                    .map(|(file, _)| *file)
                    .collect();
                for file in &modified {
                    self.save(*file);
                }
                self.notice = format!("Saved {}", plural(modified.len(), "file"));
                effects.toast(Toast::success(self.notice.clone()));
            }
            Msg::Find { replace } => {
                if let Some(file) = self.current
                    && let Some(buffer) = self.buffers.get_mut(&file)
                {
                    // Its tab may be behind another one.
                    self.layout.activate(self.project[file].path);
                    let command = if replace {
                        EditorCommand::Replace
                    } else {
                        EditorCommand::Find
                    };
                    buffer.apply(TextOp::Command(command), effects);
                }
            }
            Msg::ResetLayout => {
                let (open, current) = (self.open_files(), self.current);
                self.layout = default_layout();
                self.current = None;
                // The one in use last, so that it stays the one in use.
                for file in open.into_iter().chain(current) {
                    self.open(file);
                }
            }
            Msg::Dark(dark) => effects.set_theme(if dark { Theme::dark() } else { Theme::light() }),
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let dark = ui.theme().is_dark();
        let modified = self
            .current
            .and_then(|file| self.buffers.get(&file))
            .is_some_and(|buffer| buffer.document.is_modified());
        let any_modified = self
            .buffers
            .values()
            .any(|buffer| buffer.document.is_modified());
        let page = Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Percent(1.0))
            .gap(0.0);
        ui.column(page, |ui| {
            ui.row(
                Style::default()
                    .width(Length::Percent(1.0))
                    .padding(8.0)
                    .gap(8.0)
                    .align_items(Align::Center)
                    .wrap_items(true),
                |ui| {
                    // `while_editing` lets the shortcut reach past the editor
                    // that has the keyboard.
                    let save = Command::new("Save", None)
                        .shortcut(Shortcut::primary('s'))
                        .enabled(modified)
                        .while_editing();
                    let save_all = Command::new("Save all", None)
                        .shortcut(Shortcut {
                            shift: true,
                            ..Shortcut::primary('s')
                        })
                        .enabled(any_modified)
                        .while_editing();
                    // The editor takes Ctrl+F and Ctrl+H itself while it has
                    // the keyboard; these work from everywhere else.
                    let editing = self.current.is_some();
                    let find = Command::with_id("find", "Find", Some(Shortcut::primary('f')))
                        .enabled(editing);
                    let replace =
                        Command::with_id("replace", "Replace", Some(Shortcut::primary('h')))
                            .enabled(editing);
                    let theme = Command::with_id(
                        "theme",
                        if dark { "Light theme" } else { "Dark theme" },
                        Some(Shortcut::primary('t')),
                    );
                    key_button(ui, &save, Msg::Save, Style::button(), false);
                    key_button(ui, &save_all, Msg::SaveAll, Style::button(), false);
                    key_button(
                        ui,
                        &find,
                        Msg::Find { replace: false },
                        Style::button(),
                        true,
                    );
                    key_button(
                        ui,
                        &replace,
                        Msg::Find { replace: true },
                        Style::button(),
                        true,
                    );
                    ui.button(Button::new("Reset layout").on_click(Msg::ResetLayout));
                    // A wide button keeps its shortcut at the far end.
                    let wide = Style {
                        width: Length::Px(190.0),
                        justify_content: Justify::SpaceBetween,
                        ..Style::button()
                    };
                    key_button(ui, &theme, Msg::Dark(!dark), wide, false);
                },
            );
            ui.dock(
                &self.layout,
                &self.panels(),
                DockOptions {
                    style: Style::default()
                        .width(Length::Percent(1.0))
                        .grow(1.0)
                        .shrink(1.0),
                    ..DockOptions::default()
                },
                Msg::Dock,
                |ui, id| self.panel(ui, id),
            );
            self.status_bar(ui);
        });
    }
}

/// Every tab group of a layout, wherever it is.
fn tab_groups(layout: &DockLayout) -> Vec<&DockTabs> {
    let mut nodes: Vec<&DockNode> = layout
        .root
        .iter()
        .chain(layout.windows.iter().map(|window| &window.root))
        .collect();
    let mut groups: Vec<&DockTabs> = layout.floating.iter().map(|float| &float.tabs).collect();
    while let Some(node) = nodes.pop() {
        match node {
            DockNode::Tabs(tabs) => groups.push(tabs),
            DockNode::Split { first, second, .. } => nodes.extend([&**second, &**first]),
            _ => {}
        }
    }
    groups
}

/// A button for `command` that shows its shortcut, as the user has bound it,
/// in a key cap after the label, or before it when `cap_first`.
fn key_button(
    ui: &mut Ui<'_, Msg>,
    command: &Command,
    message: Msg,
    style: Style,
    cap_first: bool,
) {
    let shortcut = ui.command(command).shortcut;
    let button = Button::new("")
        .command(command)
        .style(style.gap(8.0))
        .on_click(message);
    ui.button_with(button, |ui| {
        let cap = |ui: &mut Ui<'_, Msg>| {
            if let Some(shortcut) = &shortcut {
                ui.key_cap(shortcut);
            }
        };
        if cap_first {
            cap(ui);
        }
        ui.label(command.label.clone());
        if !cap_first {
            cap(ui);
        }
    });
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    run(
        AppOptions {
            title: "Glassmere / IDE".into(),
            size: Size::new(1180.0, 760.0),
            frame_limit: smoke.then_some(3),
            // The welcome page says that F12 opens the inspector, so it does
            // in a release build too. By default only a debug build has it.
            devtools: true,
            ..AppOptions::default()
        },
        Ide::new(),
    )?;
    if smoke {
        println!("IDE_SMOKE_OK");
    }
    Ok(())
}

/// The key of a file's code editor, which `request_focus` takes to it.
fn editor_key(file: usize) -> String {
    format!("editor:{file}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere::{Event, FindEdit, MIN_TEXT_CONTRAST, NodeId, Primitive, Role};
    use glassmere_testing::{Harness, assert_snapshot};

    const SNAPSHOTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/snapshots");

    fn ide() -> Harness<Ide> {
        Harness::app(Size::new(1180.0, 760.0), Ide::new())
    }

    /// The index in the project of a file.
    fn file(harness: &Harness<Ide>, path: &str) -> usize {
        harness.state().file_named(path)
    }

    /// The explorer's row of a file or folder.
    fn tree_row(harness: &Harness<Ide>, name: &str) -> NodeId {
        harness
            .context()
            .snapshots()
            .into_iter()
            .find(|node| node.semantics.role == Role::TreeItem && node.semantics.label == name)
            .unwrap_or_else(|| panic!("no row {name}"))
            .id
    }

    fn type_into_main(harness: &mut Harness<Ide>, text: &str) {
        let editor = harness.by_label("src/main.rs editor");
        harness.focus(editor);
        harness.type_text(text);
    }

    #[test]
    fn it_starts_with_main_open_and_in_use() {
        let harness = ide();
        let main = file(&harness, "src/main.rs");
        assert_eq!(harness.state().current, Some(main));
        assert!(harness.state().layout.contains("src/main.rs"));
        assert!(!harness.state().layout.contains("Cargo.toml"));
        harness.by_label("src/main.rs editor");
        harness.by_label("Ln 1, Col 1");
        harness.by_label("Rust");
    }

    #[test]
    fn clicking_a_file_in_the_explorer_opens_it_beside_the_other_tabs() {
        let mut harness = ide();
        let row = tree_row(&harness, "Cargo.toml");
        harness.click(row);

        let cargo = file(&harness, "Cargo.toml");
        let ide = harness.state();
        assert_eq!(ide.current, Some(cargo));
        assert!(ide.buffers.contains_key(&cargo));
        assert_eq!(
            ide.layout.group_of("Cargo.toml"),
            ide.layout.group_of("src/main.rs"),
            "a new file joins the editor tabs, not the explorer's"
        );
        assert_eq!(ide.explorer_state.selected(), Some(ItemId(cargo as u64)));
        harness.by_label("Cargo.toml editor");
        harness.by_label("TOML");
    }

    #[test]
    fn a_file_at_the_top_level_starts_where_a_folder_does_and_one_inside_a_folder_further_in() {
        let harness = ide();
        // The text each row draws, and where it starts.
        let label = |text: &str| {
            let node = harness
                .context()
                .snapshots()
                .into_iter()
                .find(|node| node.semantics.role == Role::Label && node.semantics.label == text)
                .unwrap_or_else(|| panic!("no label {text:?}"));
            node.bounds.x
        };
        let (folder, top, inside) = (label("▾  src"), label("Cargo.toml"), label("main.rs"));
        assert_eq!(top, folder);
        assert_eq!(inside, folder + 18.0);
    }

    #[test]
    fn a_count_agrees_with_its_noun() {
        assert_eq!(plural(0, "error"), "0 errors");
        assert_eq!(plural(1, "error"), "1 error");
        assert_eq!(plural(2, "warning"), "2 warnings");
    }

    #[test]
    fn typing_edits_the_document_and_the_lint_follows() {
        let mut harness = ide();
        let main = file(&harness, "src/main.rs");
        assert_eq!(harness.state().buffers[&main].problems(), (0, 0));

        type_into_main(&mut harness, "// FIXME: handle empty input\n");

        let buffer = &harness.state().buffers[&main];
        assert!(buffer.document.is_modified());
        assert!(
            buffer
                .document
                .text()
                .starts_with("// FIXME: handle empty input\nuse ")
        );
        assert_eq!(buffer.problems(), (1, 0));
        let titles: Vec<_> = harness
            .state()
            .panels()
            .into_iter()
            .map(|panel| panel.title)
            .collect();
        assert!(titles.contains(&"main.rs ●".to_owned()), "{titles:?}");
        harness.by_label("1 error, 0 warnings");
        harness.by_label("modified");
    }

    /// The colour of the first text in the window that starts with `text`.
    fn text_color(harness: &Harness<Ide>, text: &str) -> Color {
        harness
            .context()
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::Text {
                    text: shown, color, ..
                }
                | Primitive::StyledText {
                    text: shown, color, ..
                } if shown.starts_with(text) => Some(*color),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no text starting {text:?} is painted"))
    }

    /// Nobody looked at the window under the light theme; this stands in for
    /// it: the colours of the problems are the theme's and are readable on what
    /// they sit on, in both themes.
    #[test]
    fn problem_colours_come_from_the_theme_and_stay_readable() {
        let mut harness = ide();
        type_into_main(&mut harness, "// FIXME: a\n// TODO: b\n");
        let main = file(&harness, "src/main.rs");
        assert_eq!(harness.state().buffers[&main].problems(), (1, 1));
        for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
            harness.send(Msg::Dark(name == "dark"));
            for (text, expected) in [
                ("1 error, 1 warning", theme.danger),
                ("✕", theme.danger),
                ("▲", theme.text),
            ] {
                let painted = text_color(&harness, text);
                assert_eq!(painted, expected, "{name}: {text}");
                let ratio = painted.contrast_ratio(theme.surface);
                assert!(
                    ratio >= MIN_TEXT_CONTRAST,
                    "{name}: {text} is {ratio:.2} : 1"
                );
            }
        }
    }

    #[test]
    fn find_and_replace_all_rewrites_every_match() {
        let mut harness = ide();
        let lib = file(&harness, "src/lib.rs");
        harness.send(Msg::Goto {
            file: lib,
            offset: 0,
        });
        harness.send(Msg::Find { replace: true });
        let find = &harness.state().buffers[&lib].find;
        assert!(find.open && find.replace);

        let before = harness.state().buffers[&lib].document.text();
        let count = before.matches("words").count();
        assert!(count > 2);
        for edit in [
            FindEdit::Query("words".into()),
            FindEdit::Replacement("tokens".into()),
            FindEdit::ReplaceAll,
        ] {
            harness.send(Msg::Edit(lib, TextOp::Find(edit)));
        }

        let buffer = &harness.state().buffers[&lib];
        let after = buffer.document.text();
        assert_eq!(after.matches("words").count(), 0);
        assert_eq!(after.matches("tokens").count(), count);
        assert!(buffer.document.is_modified());
        assert!(buffer.document.can_undo());
    }

    #[test]
    fn save_writes_the_text_back_and_clears_the_mark() {
        let mut harness = ide();
        let main = file(&harness, "src/main.rs");
        type_into_main(&mut harness, "// note\n");
        harness.send(Msg::Save);

        let ide = harness.state();
        assert!(!ide.buffers[&main].document.is_modified());
        assert!(ide.project[main].saved.starts_with("// note\nuse "));
        assert_eq!(ide.notice, "Saved src/main.rs");
    }

    #[test]
    fn save_all_counts_the_files_it_saved() {
        let mut harness = ide();
        type_into_main(&mut harness, "// note\n");
        harness.send(Msg::SaveAll);
        assert_eq!(harness.state().notice, "Saved 1 file");
        harness.send(Msg::SaveAll);
        assert_eq!(harness.state().notice, "Saved 0 files");
    }

    #[test]
    fn closing_a_tab_keeps_unsaved_edits_for_the_next_time() {
        let mut harness = ide();
        let main = file(&harness, "src/main.rs");
        type_into_main(&mut harness, "// keep me\n");
        harness.send(Msg::Dock(DockAction::Close("src/main.rs".into())));

        assert!(!harness.state().layout.contains("src/main.rs"));
        assert_eq!(harness.state().current, None, "no other file is open");
        harness.by_label("No file open");

        let row = tree_row(&harness, "main.rs");
        harness.click(row);
        let buffer = &harness.state().buffers[&main];
        assert!(buffer.document.text().starts_with("// keep me\n"));
        assert!(buffer.document.is_modified());
        assert_eq!(harness.state().current, Some(main));
    }

    #[test]
    fn a_problem_takes_the_caret_to_its_place() {
        let mut harness = ide();
        let row = tree_row(&harness, "lib.rs");
        harness.click(row);
        let lib = file(&harness, "src/lib.rs");
        let diagnostic = harness.state().buffers[&lib].diagnostics[0].clone();
        assert_eq!(diagnostic.severity, Severity::Error);

        let problem = harness.by_label("✕  FIXME: known defect   src/lib.rs:40");
        harness.click(problem);

        let document = &harness.state().buffers[&lib].document;
        assert_eq!(document.primary().cursor, diagnostic.range.start);
        assert_eq!(document.position(document.primary().cursor).0, 39);
        harness.by_label("Ln 40, Col 8");

        let editor = harness.by_label("src/lib.rs editor");
        assert_eq!(harness.context().focused(), Some(editor));
        harness.type_text("XYZ");
        let document = &harness.state().buffers[&lib].document;
        assert_eq!(&document.text()[diagnostic.range.start..][..3], "XYZ");
    }

    #[test]
    fn the_lint_marks_todo_fixme_and_unwrap() {
        let document = TextDocument::from_text("a // TODO: x\nb.unwrap()\n// FIXME: y\ntodolist\n");
        let found: Vec<_> = lint(&document)
            .into_iter()
            .map(|diagnostic| (diagnostic.severity, diagnostic.range))
            .collect();
        assert_eq!(
            found,
            [
                (Severity::Warning, 5..9),
                (Severity::Info, 15..23),
                (Severity::Error, 27..32),
            ]
        );
    }

    #[test]
    fn the_toml_highlighter_colours_what_it_should() {
        let mut highlighter = TomlHighlighter { dark: true };
        let [comment, table, key, string, number] = highlighter.colors();
        let document = TextDocument::from_text(
            "[package] # c\nname = \"x\" # why\nlevel = 3\n  # note\nplain\n",
        );
        let mut colors = |line: usize| -> Vec<(Range<usize>, Color)> {
            highlighter
                .highlight(&document, line)
                .into_iter()
                .map(|span| (span.range, span.color))
                .collect()
        };
        assert_eq!(colors(0), [(0..9, table)]);
        assert_eq!(colors(1), [(0..5, key), (7..10, string), (11..16, comment)]);
        assert_eq!(colors(2), [(0..6, key), (8..9, number)]);
        assert_eq!(colors(3), [(2..8, comment)]);
        assert_eq!(colors(4), []);
    }

    #[test]
    fn a_hash_inside_a_toml_string_is_not_a_comment() {
        let mut highlighter = TomlHighlighter { dark: true };
        let [_, _, key, string, _] = highlighter.colors();
        let document = TextDocument::from_text("a = 'x#y'\nb = \"say \\\"#\\\"\"\n");
        let mut colors = |line: usize| -> Vec<(Range<usize>, Color)> {
            highlighter
                .highlight(&document, line)
                .into_iter()
                .map(|span| (span.range, span.color))
                .collect()
        };
        assert_eq!(colors(0), [(0..2, key), (4..9, string)]);
        assert_eq!(colors(1), [(0..2, key), (4..15, string)]);
    }

    #[test]
    fn the_outline_lists_items_headings_and_tables() {
        let lib = TextDocument::from_text(LIB_RS);
        let names: Vec<_> = symbols(FileType::Rust, &lib)
            .into_iter()
            .map(|(_, name)| name)
            .collect();
        assert!(names.contains(&"pub struct Counts".to_owned()), "{names:?}");
        assert!(
            names.contains(
                &"pub fn count_file(path: &str, config: &Config) -> io::Result<Counts>".to_owned()
            ),
            "{names:?}"
        );
        let readme = TextDocument::from_text(README);
        assert_eq!(
            symbols(FileType::Markdown, &readme)[0],
            (0, "wordcount".to_owned())
        );
        let cargo = TextDocument::from_text(CARGO_TOML);
        assert_eq!(
            symbols(FileType::Toml, &cargo)[2],
            (10, "[features]".to_owned())
        );
    }

    /// A toolbar button is named by its command alone, and its shortcut works
    /// though the key cap beside the label is not a node of its own.
    #[test]
    fn the_toolbar_buttons_show_their_shortcuts_and_the_shortcuts_work() {
        let mut harness = ide();
        let theme = harness.by_label("Light theme");
        harness.click(theme);
        harness.by_label("Dark theme");
        assert!(harness.event(Event::Shortcut(Shortcut::primary('t'))));
        harness.run();
        harness.by_label("Light theme");
        let (find, replace) = (harness.by_label("Find"), harness.by_label("Replace"));
        assert!(harness.bounds(replace).x > harness.bounds(find).x);
    }

    fn goto(harness: &mut Harness<Ide>, path: &str) {
        let file = file(harness, path);
        harness.send(Msg::Goto { file, offset: 0 });
    }

    /// The dock tab titled `title`.
    fn tab(harness: &Harness<Ide>, title: &str) -> NodeId {
        harness
            .context()
            .snapshots()
            .into_iter()
            .find(|node| node.semantics.role == Role::Tab && node.semantics.label == title)
            .unwrap_or_else(|| panic!("no tab {title}"))
            .id
    }

    #[test]
    fn arrow_keys_pass_a_folder_without_closing_it_and_enter_opens_or_closes_it() {
        let mut harness = ide();
        let row = tree_row(&harness, "main.rs");
        harness.click(row);
        // lib.rs, config.rs, src.
        for _ in 0..3 {
            harness.press(glassmere::Key::ArrowUp);
        }
        let src = ItemId(DIRECTORY + 1);
        let expanded = |harness: &Harness<Ide>| {
            let explorer = &harness.state().explorer;
            explorer.expanded(explorer.index_of(src).unwrap())
        };
        assert_eq!(harness.state().explorer_state.selected(), Some(src));
        assert_eq!(expanded(&harness), Some(true));
        harness.press(glassmere::Key::Enter);
        assert_eq!(expanded(&harness), Some(false));
        harness.press(glassmere::Key::Enter);
        assert_eq!(expanded(&harness), Some(true));
    }

    #[test]
    fn closing_the_tab_in_use_moves_on_to_the_tab_that_shows_instead() {
        let mut harness = ide();
        goto(&mut harness, "docs/design.md");
        goto(&mut harness, "Cargo.toml");
        goto(&mut harness, "README.md");
        harness.send(Msg::Dock(DockAction::Select("Cargo.toml".into())));
        harness.send(Msg::Dock(DockAction::Close("Cargo.toml".into())));
        // The strip shows the neighbour of the closed tab.
        harness.by_label("README.md editor");
        assert_eq!(harness.state().current, Some(file(&harness, "README.md")));
    }

    #[test]
    fn choosing_the_tab_a_split_already_shows_makes_its_file_the_one_in_use() {
        let mut harness = ide();
        goto(&mut harness, "Cargo.toml");
        harness.send(Msg::Dock(DockAction::Move {
            panel: "Cargo.toml".into(),
            target: DockTarget::Group {
                anchor: "src/main.rs".into(),
                zone: DockZone::Right,
            },
        }));
        let main = tab(&harness, "main.rs");
        harness.click(main);
        assert_eq!(harness.state().current, Some(file(&harness, "src/main.rs")));
    }

    #[test]
    fn resetting_the_layout_keeps_the_file_in_use() {
        let mut harness = ide();
        goto(&mut harness, "Cargo.toml");
        goto(&mut harness, "src/main.rs");
        harness.send(Msg::ResetLayout);
        assert_eq!(harness.state().current, Some(file(&harness, "src/main.rs")));
        harness.by_label("src/main.rs editor");
    }

    #[test]
    fn find_brings_the_file_it_searches_into_view() {
        let mut harness = ide();
        harness.send(Msg::Dock(DockAction::Select("welcome".into())));
        harness.send(Msg::Find { replace: false });
        harness.by_label("src/main.rs editor");
    }

    #[test]
    fn a_small_window_still_reaches_the_toolbar_and_the_status_bar() {
        for size in [Size::new(480.0, 360.0), Size::new(800.0, 600.0)] {
            let harness = Harness::app(size, Ide::new());
            for label in ["Save", "Replace", "Reset layout", "Light theme", "Ready"] {
                let bounds = harness.bounds(harness.by_label(label));
                assert!(
                    bounds.x + bounds.width <= size.width
                        && bounds.y + bounds.height <= size.height,
                    "{label} is at {bounds:?} in {size:?}"
                );
            }
        }
    }

    /// What a screen reader is given at startup: every control's role, label
    /// and state. A change here is a change users of assistive technology
    /// hear; accept it with `UPDATE_SNAPSHOTS=1` once it has been reviewed.
    #[test]
    fn the_window_s_accessibility_tree_is_what_was_recorded() {
        let harness = ide();
        assert_snapshot(
            SNAPSHOTS,
            "ide-accessibility",
            // macOS writes the primary modifier as Cmd, after Shift; the recorded text is Ctrl.
            &harness
                .snapshot_accessibility()
                .replace("Shift+Cmd+", "Ctrl+Shift+")
                .replace("Cmd+", "Ctrl+"),
        );
    }
}
