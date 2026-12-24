//! The language rule files use for their conditions, such as `A.NetClass == 'HV' && !A.isPlated()`.
//!
//! - `parse`: from text to a tree, with KiCad's own order of precedence
//! - `value`: what an expression can be, and how values are compared
//! - `names`: KiCad's words for kinds of items, shapes and styles
//! - `property`: what `A.Width` and the like are for each kind of item
//! - `function`: what `A.insideArea('x')` and the like answer
//! - `places`: whether items are in areas
//!
//! Ported from KiCad's `common/libeval_compiler`, `pcbnew/pcbexpr_evaluator.cpp` and
//! `pcbnew/pcbexpr_functions.cpp`. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

mod function;
mod names;
mod parse;
mod places;
mod property;
#[cfg(test)]
mod tests;
mod value;

use std::sync::Arc;

use ecad_model::LayerId;

use crate::{Constraint, Item, facts::Facts};
use function::Function;
use property::Property;
use value::Value;

pub(crate) use places::meets_keepout;
pub(crate) use value::matches_wildcard;

/// What the expression is about: one of the two items, or the layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Subject {
    A,
    B,
    Layer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operator {
    And,
    Or,
    Equal,
    Unequal,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Add,
    Subtract,
    Multiply,
    Divide,
}

#[derive(Debug)]
enum Node {
    Value(Value),
    Property(Subject, Property),
    Call(Subject, Function, Vec<Node>),
    Not(Box<Node>),
    Two(Operator, Box<[Node; 2]>),
}

/// A condition, ready to be asked.
#[derive(Debug)]
pub(crate) struct Expression {
    pub source: Arc<str>,
    root: Node,
}

/// What a condition is asked about.
#[derive(Clone, Copy)]
pub(crate) struct Question<'a> {
    pub facts: &'a Facts,
    pub constraint: Constraint,
    pub a: Item<'a>,
    pub b: Option<Item<'a>>,
    pub layer: Option<LayerId>,
}

impl<'a> Question<'a> {
    fn item(&self, subject: Subject) -> Option<Item<'a>> {
        match subject {
            Subject::A => Some(self.a),
            Subject::B => self.b,
            Subject::Layer => None,
        }
    }
}

impl Expression {
    /// The error is a sentence for the user.
    pub fn parse(source: &str) -> Result<Self, String> {
        Ok(Self {
            source: source.into(),
            root: parse::parse(source)?,
        })
    }

    /// Whether it holds for the two items either way round.
    pub fn holds(&self, question: &Question) -> bool {
        if self.root.value(question).is_true() {
            return true;
        }
        let Some(b) = question.b else { return false };
        let turned = Question {
            a: b,
            b: Some(question.a),
            ..*question
        };
        self.root.value(&turned).is_true()
    }

    /// Whether it matters what is in the courtyard of this footprint or in this zone.
    pub fn looks_into(&self, place: Item, facts: &Facts) -> bool {
        self.root
            .calls(&|function, arguments| function.looks_into(place, arguments, facts))
    }

    /// Whether it matters which way a net takes.
    pub fn is_about_ways(&self) -> bool {
        self.root.calls(&|function, _| function.is_about_ways())
    }
}

/// A length, angle, time or plain number, such as `0.2mm + 5mil`. Lengths are in nanometres.
pub(crate) fn number(source: &str) -> Result<f64, String> {
    match parse::parse(source)?.constant() {
        Some(Value::Number(n)) if n.is_finite() => Ok(n),
        _ => Err(format!("\"{source}\" is not a number")),
    }
}

impl Node {
    fn value(&self, question: &Question) -> Value {
        match self {
            Self::Value(value) => value.clone(),
            Self::Property(Subject::Layer, _) => question.layer.map_or(Value::Undefined, Value::Layer),
            Self::Property(subject, property) => match question.item(*subject) {
                Some(item) => property.of(item, question.facts),
                None => Value::Undefined,
            },
            Self::Call(subject, function, arguments) => match question.item(*subject) {
                Some(item) => function.call(item, arguments, question),
                None => Value::from(false),
            },
            Self::Not(of) => Value::from(!of.value(question).is_true()),
            Self::Two(Operator::And, two) => {
                Value::from(two[0].value(question).is_true() && two[1].value(question).is_true())
            }
            Self::Two(Operator::Or, two) => {
                Value::from(two[0].value(question).is_true() || two[1].value(question).is_true())
            }
            Self::Two(operator, two) => {
                operator.apply(&two[0].value(question), &two[1].value(question), question.facts)
            }
        }
    }

    /// The value of an expression that asks nothing about any item.
    fn constant(&self) -> Option<Value> {
        match self {
            Self::Value(value) => Some(value.clone()),
            Self::Two(operator, two) => {
                let (Value::Number(a), Value::Number(b)) = (two[0].constant()?, two[1].constant()?) else {
                    return None;
                };
                operator.calculate(a, b).map(Value::Number)
            }
            Self::Property(..) | Self::Call(..) | Self::Not(_) => None,
        }
    }

    fn calls(&self, wanted: &dyn Fn(&Function, &[Self]) -> bool) -> bool {
        match self {
            Self::Value(_) | Self::Property(..) => false,
            Self::Call(_, function, arguments) => wanted(function, arguments),
            Self::Not(of) => of.calls(wanted),
            Self::Two(_, two) => two.iter().any(|of| of.calls(wanted)),
        }
    }
}

impl Operator {
    fn calculate(self, a: f64, b: f64) -> Option<f64> {
        Some(match self {
            Self::Add => a + b,
            Self::Subtract => a - b,
            Self::Multiply => a * b,
            Self::Divide if b != 0.0 => a / b,
            _ => return None,
        })
    }

    fn apply(self, a: &Value, b: &Value, facts: &Facts) -> Value {
        match self {
            Self::Equal => return Value::from(a.equals(b, facts) == Some(true)),
            Self::Unequal => return Value::from(a.equals(b, facts) == Some(false)),
            _ => {}
        }
        // Something an item does not have is neither more nor less than anything.
        if matches!(a, Value::Undefined) || matches!(b, Value::Undefined) {
            return Value::from(false);
        }
        let (a, b) = (a.number(), b.number());
        match self {
            Self::Less => Value::from(a < b),
            Self::LessOrEqual => Value::from(a <= b),
            Self::Greater => Value::from(a > b),
            Self::GreaterOrEqual => Value::from(a >= b),
            _ => Value::Number(self.calculate(a, b).unwrap_or(0.0)),
        }
    }
}
