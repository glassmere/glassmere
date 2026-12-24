//! Works out what an expression stands for.
use crate::ast::{Expr, Operator, Piece};
use crate::{Value, Values};
use std::cmp::Ordering;

/// The names an expression can see: the loop and component variables around
/// it, innermost last, then the application's values.
pub(crate) struct Scope<'a> {
    values: Option<&'a Values>,
    pub locals: Vec<Local>,
}

/// A loop or component variable.
pub(crate) struct Local {
    pub name: String,
    pub value: Value,
    /// Where among the application's values it was read from, which is where
    /// a `bind` to it writes. `None` for a value that was worked out.
    pub source: Option<Vec<String>>,
}

impl<'a> Scope<'a> {
    pub fn new(values: &'a Values) -> Self {
        Self {
            values: Some(values),
            locals: Vec::new(),
        }
    }

    /// For values that may not name anything, as in a `data` block.
    pub fn constant() -> Self {
        Self {
            values: None,
            locals: Vec::new(),
        }
    }

    fn local(&self, name: &str) -> Option<&Local> {
        self.locals.iter().rev().find(|local| local.name == name)
    }

    /// The path among the application's values that `path` names.
    pub fn source(&self, path: &[String]) -> Option<Vec<String>> {
        let (first, rest) = path.split_first()?;
        match self.local(first) {
            Some(local) => local.source.as_ref().map(|from| [from, rest].concat()),
            None => Some(path.to_vec()),
        }
    }

    /// `source` of an expression that is a name.
    pub fn source_of(&self, expr: &Expr) -> Option<Vec<String>> {
        match expr {
            Expr::Path(path) => self.source(path),
            _ => None,
        }
    }

    /// The value a path names, where it lies.
    fn find(&self, path: &[String]) -> Option<&Value> {
        let (first, rest) = path.split_first().expect("a path has a name");
        let root = match self.local(first) {
            Some(local) => Some(&local.value),
            None => self.values.and_then(|values| values.get(first)),
        };
        root.and_then(|root| rest.iter().try_fold(root, |value, name| value.field(name)))
    }

    pub fn lookup(&self, path: &[String]) -> Value {
        self.find(path).cloned().unwrap_or_default()
    }

    pub fn text(&self, pieces: &[Piece]) -> String {
        let mut text = String::new();
        for piece in pieces {
            match piece {
                Piece::Text(part) => text.push_str(part),
                Piece::Expr(expr) => text.push_str(&self.eval(expr).to_string()),
            }
        }
        text
    }

    pub fn eval(&self, expr: &Expr) -> Value {
        match expr {
            Expr::Literal(value) => value.clone(),
            Expr::Path(path) => self.lookup(path),
            Expr::Template(pieces) => Value::Text(self.text(pieces)),
            Expr::List(items) => Value::List(items.iter().map(|item| self.eval(item)).collect()),
            Expr::Record(fields) => Value::Record(
                fields
                    .iter()
                    .map(|(name, value)| (name.clone(), self.eval(value)))
                    .collect(),
            ),
            Expr::Not(inner) => Value::Bool(!self.eval(inner).truthy()),
            Expr::Negate(inner) => self
                .eval(inner)
                .number()
                .map_or(Value::None, |number| Value::Number(-number)),
            Expr::Length(inner) => {
                // A path is measured where it lies, not copied first.
                let owned;
                let value = match &**inner {
                    Expr::Path(path) => self.find(path),
                    inner => {
                        owned = self.eval(inner);
                        Some(&owned)
                    }
                };
                Value::Number(match value {
                    Some(Value::List(items)) => items.len() as f64,
                    Some(Value::Text(text)) => text.chars().count() as f64,
                    Some(Value::Record(fields)) => fields.len() as f64,
                    _ => 0.0,
                })
            }
            Expr::Choice(test, then, otherwise) => {
                if self.eval(test).truthy() {
                    self.eval(then)
                } else {
                    self.eval(otherwise)
                }
            }
            Expr::Binary(Operator::And, left, right) => {
                Value::Bool(self.eval(left).truthy() && self.eval(right).truthy())
            }
            Expr::Binary(Operator::Or, left, right) => {
                Value::Bool(self.eval(left).truthy() || self.eval(right).truthy())
            }
            Expr::Binary(operator, left, right) => {
                binary(*operator, self.eval(left), self.eval(right))
            }
        }
    }
}

fn binary(operator: Operator, left: Value, right: Value) -> Value {
    let order = || match (&left, &right) {
        (Value::Text(left), Value::Text(right)) => Some(left.cmp(right)),
        _ => left.number()?.partial_cmp(&right.number()?),
    };
    let arithmetic = |apply: fn(f64, f64) -> f64| match (left.number(), right.number()) {
        (Some(left), Some(right)) => Value::Number(apply(left, right)),
        _ => Value::None,
    };
    match operator {
        Operator::Equal => Value::Bool(left == right),
        Operator::NotEqual => Value::Bool(left != right),
        Operator::Less => Value::Bool(order() == Some(Ordering::Less)),
        Operator::LessEqual => {
            Value::Bool(matches!(order(), Some(Ordering::Less | Ordering::Equal)))
        }
        Operator::Greater => Value::Bool(order() == Some(Ordering::Greater)),
        Operator::GreaterEqual => {
            Value::Bool(matches!(order(), Some(Ordering::Greater | Ordering::Equal)))
        }
        // Text on either side joins; two numbers add.
        Operator::Add => match (&left, &right) {
            (Value::Number(left), Value::Number(right)) => Value::Number(left + right),
            _ => Value::Text(format!("{left}{right}")),
        },
        Operator::Subtract => arithmetic(|left, right| left - right),
        Operator::Multiply => arithmetic(|left, right| left * right),
        Operator::Divide => arithmetic(|left, right| left / right),
        Operator::Remainder => arithmetic(|left, right| left % right),
        Operator::And | Operator::Or => unreachable!("decided before both sides are known"),
    }
}
