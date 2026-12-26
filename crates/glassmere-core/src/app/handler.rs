//! What a widget sends when the user does something to it.

use super::*;

/// One message per operation a widget reports in one update, into `out`.
type Batch<M> = Box<dyn Fn(ControlUpdate, &mut Vec<M>)>;

/// What a widget sends when the user does something to it. Kept in a slot of
/// the node that declared it, never in the element, which is compared every
/// frame.
#[expect(
    missing_docs,
    reason = "named only by the widgets crate, through `kernel`"
)]
pub enum Handler<M> {
    /// Sent as it is: a click.
    Message(M),
    /// Built from the value the widget reports: an edit, a drag.
    Map(Box<dyn Fn(ControlUpdate) -> Option<M>>),
    /// Built from an event that reached the node.
    Event(Box<dyn Fn(UiEvent) -> Option<M>>),
    /// An event area that also sends when the pointer enters and leaves it.
    Area {
        event: Box<dyn Fn(UiEvent) -> Option<M>>,
        hover: Box<dyn Fn(bool) -> M>,
    },
    /// One message per operation the widget reports in one update: a batch
    /// of text edits, each sent in order.
    Each(Batch<M>),
    /// A text field, which reports both edits and Enter.
    Field {
        change: Option<Box<dyn Fn(ControlUpdate) -> Option<M>>>,
        submit: Option<M>,
    },
    /// An autocomplete field: edits and picks send messages, Enter without a
    /// highlighted suggestion sends `submit`.
    Autocomplete { change: Batch<M>, submit: Option<M> },
    /// A number field: a commit parses its draft in the context's locale and
    /// sends `on` of the number when that differs from the declared one. A
    /// `mixed` field declares no one number, so a typed or stepped number
    /// always sends.
    Number {
        on: Box<dyn Fn(f64) -> M>,
        options: Box<NumberOptions>,
        mixed: bool,
    },
    /// A stepper button: steps the number field of its row by this many steps.
    Step(f64),
    /// A widget of the application's own that sends one message when it is
    /// pressed and released on, or activated from the keyboard, and builds
    /// others from the events that reach it.
    Widget {
        click: M,
        event: Option<Box<dyn Fn(UiEvent) -> Option<M>>>,
    },
    /// Sent as it is, and the focus goes back to the text of the editor the
    /// button belongs to: a toolbar button.
    Refocus(M),
    /// A click asks the window itself, with no message: the buttons of a
    /// title bar the framework draws.
    Window(crate::WindowCommand),
}

impl<M: 'static> Handler<M> {
    /// The same handler sending `f` of what it sent. A message is converted
    /// now; a function is wrapped, which allocates.
    pub(crate) fn map<N: 'static>(self, f: &Rc<dyn Fn(M) -> N>) -> Handler<N> {
        let wrap = |inner: Box<dyn Fn(ControlUpdate) -> Option<M>>| {
            let f = f.clone();
            Box::new(move |update| inner(update).map(|message| f(message)))
                as Box<dyn Fn(ControlUpdate) -> Option<N>>
        };
        match self {
            Self::Message(message) => Handler::Message(f(message)),
            Self::Map(inner) => Handler::Map(wrap(inner)),
            Self::Event(inner) => {
                let f = f.clone();
                Handler::Event(Box::new(move |event| {
                    inner(event).map(|message| f(message))
                }))
            }
            Self::Area { event, hover } => {
                let (f, g) = (f.clone(), f.clone());
                Handler::Area {
                    event: Box::new(move |input| event(input).map(|message| f(message))),
                    hover: Box::new(move |inside| g(hover(inside))),
                }
            }
            Self::Field { change, submit } => Handler::Field {
                change: change.map(wrap),
                submit: submit.map(|message| f(message)),
            },
            Self::Each(inner) => {
                let f = f.clone();
                Handler::Each(Box::new(move |update, out| {
                    let mut sent = Vec::new();
                    inner(update, &mut sent);
                    out.extend(sent.into_iter().map(|message| f(message)));
                }))
            }
            Self::Autocomplete { change, submit } => {
                let g = f.clone();
                Handler::Autocomplete {
                    change: Box::new(move |update, out| {
                        let mut sent = Vec::new();
                        change(update, &mut sent);
                        out.extend(sent.into_iter().map(|message| g(message)));
                    }),
                    submit: submit.map(|message| f(message)),
                }
            }
            Self::Number { on, options, mixed } => {
                let f = f.clone();
                Handler::Number {
                    on: Box::new(move |number| f(on(number))),
                    options,
                    mixed,
                }
            }
            Self::Step(steps) => Handler::Step(steps),
            Self::Widget { click, event } => {
                let f = f.clone();
                Handler::Widget {
                    click: f(click),
                    event: event.map(|inner| {
                        Box::new(move |event| inner(event).map(|message| f(message)))
                            as Box<dyn Fn(UiEvent) -> Option<N>>
                    }),
                }
            }
            Self::Refocus(message) => Handler::Refocus(f(message)),
            Self::Window(command) => Handler::Window(command),
        }
    }
}
