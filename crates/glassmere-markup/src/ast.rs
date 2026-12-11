//! The tree a markup file is read into: elements, their properties, `if` and
//! `for` around them, and the expressions written in them. The public types
//! keep the source spans and lines of what they were read from, so that a
//! tool can show and rewrite the file; expressions are private to the crate.
use crate::Value;
use glassmere_core::Style;
use std::ops::Range;

/// One thing in a view: a widget, or a condition or loop around some.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Node {
    /// A widget, or the use of a component.
    Element(Element),
    /// An `if` with its `else` branch.
    If(If),
    /// A `for` loop.
    For(For),
}

/// A widget, or the use of a component.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Element {
    /// Its number in the file, in the order the parser meets `if` and `for`
    /// blocks and elements. They share one counter, so the ids of elements
    /// are not consecutive where there is a block between them. A change to
    /// the file renumbers them.
    pub id: usize,
    /// `button`, `column`, or the name of a component.
    pub kind: String,
    /// The stylesheet class after the dot in `label.title`.
    pub class: Option<String>,
    /// The text written after the element's name, as in `button "Save"`.
    pub text: Option<Text>,
    /// The `name: value` lines inside its braces, in the order written. Event
    /// handlers, `bind` and style properties are all here.
    pub properties: Vec<Property>,
    /// The elements, conditions and loops inside its braces, in the order written.
    pub children: Vec<Node>,
    /// The whole element in the source, in bytes.
    pub span: Range<usize>,
    /// The inside of its braces, when it has them.
    pub body: Option<Range<usize>>,
    /// The line it starts on, from 1.
    pub line: usize,
    /// The style properties whose values are fixed, already applied.
    pub(crate) fixed: Box<Style>,
    pub(crate) styled: bool,
}

/// The text written after an element's name.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Text {
    /// As written between the quotes, escapes and `{name}` included.
    pub raw: String,
    /// The quoted text in the source, quotes included.
    pub span: Range<usize>,
    pub(crate) pieces: Vec<Piece>,
}

/// One `name: value` line of an element.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Property {
    /// The name before the colon, such as `bind`, `on-click` or `padding`.
    pub name: String,
    /// The value as written.
    pub value: String,
    /// Name and value in the source.
    pub span: Range<usize>,
    /// The value alone, in bytes of the source.
    pub value_span: Range<usize>,
    /// The line the property is on, from 1.
    pub line: usize,
    pub(crate) kind: PropertyKind,
}

#[derive(Clone, Debug)]
pub(crate) enum PropertyKind {
    Value(Expr),
    Event {
        name: String,
        args: Vec<Expr>,
    },
    Bind(Vec<String>),
    /// Applied when the file was read.
    Style,
    /// A style value with `{name}` in it, applied each time the view is shown.
    DynamicStyle(Vec<Piece>),
}

/// `if condition { } else { }`.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct If {
    /// The condition as written.
    pub condition: String,
    /// What is shown when the condition is true.
    pub then: Vec<Node>,
    /// What is shown when it is false: the `else` branch, which is a single
    /// [`If`] for `else if`. Empty when there is no `else`.
    pub otherwise: Vec<Node>,
    /// The whole `if`, with its `else` branches, in bytes of the source.
    pub span: Range<usize>,
    /// The line the `if` starts on, from 1.
    pub line: usize,
    pub(crate) id: usize,
    pub(crate) test: Expr,
}

/// `for item in items { }` or `for item, index in items { }`.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct For {
    /// The name the current item goes by inside the loop.
    pub item: String,
    /// The name the item's position in the list goes by, when written. It counts
    /// from zero.
    pub index: Option<String>,
    /// The list as written.
    pub list: String,
    /// What is shown for each item of the list.
    pub body: Vec<Node>,
    /// The whole `for` loop, in bytes of the source.
    pub span: Range<usize>,
    /// The line the loop starts on, from 1.
    pub line: usize,
    pub(crate) id: usize,
    pub(crate) items: Expr,
}

#[derive(Clone, Debug)]
pub(crate) struct Component {
    pub parameters: Vec<String>,
    pub body: Vec<Node>,
}

/// One part of text with `{name}` in it: the text as written, or an
/// expression between braces.
#[derive(Clone, Debug)]
pub(crate) enum Piece {
    Text(String),
    Expr(Expr),
}

#[derive(Clone, Debug)]
pub(crate) enum Expr {
    Literal(Value),
    Path(Vec<String>),
    Template(Vec<Piece>),
    List(Vec<Expr>),
    Record(Vec<(String, Expr)>),
    Not(Box<Expr>),
    Negate(Box<Expr>),
    Length(Box<Expr>),
    Binary(Operator, Box<Expr>, Box<Expr>),
    Choice(Box<Expr>, Box<Expr>, Box<Expr>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Operator {
    Or,
    And,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
}
