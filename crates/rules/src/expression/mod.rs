//! The language rule files use for their conditions, such as `A.NetClass == 'HV' && !A.isPlated()`.
//!
//! - `parse`: from text to a tree, with KiCad's own order of precedence
//! - `value`: what an expression can be, and how values are compared
//! - `names`: KiCad's words for kinds of items, shapes and styles
//! - `property`: what `A.Width` and the like are for each kind of item
//! - `function`: what `A.insideArea('x')` and the like answer
//! - `may_hold`: whether a condition about two things can hold for one
//! - `places`: whether items are in areas
//!
//! Ported from KiCad's `common/libeval_compiler`, `pcbnew/pcbexpr_evaluator.cpp` and
//! `pcbnew/pcbexpr_functions.cpp`. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

mod function;
mod may_hold;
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

pub(crate) use places::meets_area;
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
    /// Takes everything to lie between the pads of `fromTo`, to tell what a rule about a way is meant for.
    pub any_way: bool,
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

    /// The names in it that nothing on the board has.
    pub fn unknown_names(&self, facts: &Facts) -> Vec<Arc<str>> {
        let mut names = Vec::new();
        self.root.visit(&mut |node| names.extend(node.unknown_name(facts)));
        names
    }

    /// The two ends of the way it is about.
    pub fn ends(&self) -> Option<[Arc<str>; 2]> {
        let mut ends = None;
        self.root.visit(&mut |node| {
            if let Node::Call(_, function, arguments) = node
                && function.is_about_ways()
                && let [Node::Value(from), Node::Value(to)] = &arguments[..]
            {
                ends = ends
                    .take()
                    .or_else(|| Some([from.pattern()?.into(), to.pattern()?.into()]));
            }
        });
        ends
    }

    /// Whether it is about what is in some place, such as an area or a courtyard.
    pub fn is_about_places(&self) -> bool {
        self.root.calls(&|function, _| function.is_about_places())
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
        _ => Err(format!("\"{source}\" isn't a number")),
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

    fn visit(&self, look: &mut dyn FnMut(&Self)) {
        look(self);
        match self {
            Self::Value(_) | Self::Property(..) => {}
            Self::Call(_, _, arguments) => arguments.iter().for_each(|of| of.visit(look)),
            Self::Not(of) => of.visit(look),
            Self::Two(_, two) => two.iter().for_each(|of| of.visit(look)),
        }
    }

    /// The name of an area, part, layer, class or net that this asks for, if there is none.
    fn unknown_name(&self, facts: &Facts) -> Option<Arc<str>> {
        match self {
            Self::Call(_, function, arguments) => match arguments.first()? {
                Self::Value(name) => {
                    let name = name.pattern()?;
                    (!function.knows(name, facts)).then(|| name.into())
                }
                _ => None,
            },
            Self::Two(Operator::Equal, two) => match &**two {
                [Self::Property(_, property), Self::Value(name)] | [Self::Value(name), Self::Property(_, property)] => {
                    (!property.has_any(name, facts)).then(|| name.pattern().unwrap_or("").into())
                }
                _ => None,
            },
            _ => None,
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
