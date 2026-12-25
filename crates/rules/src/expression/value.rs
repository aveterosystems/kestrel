//! What an expression can be, and how values are compared.

use std::sync::Arc;

use ecad_model::{LayerId, NetId};

use crate::facts::Facts;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Value {
    /// Something the item does not have. It is neither equal nor unequal to anything.
    Undefined,
    Null,
    Number(f64),
    Text(Arc<str>),
    /// Text with `*` or `?` in it, as written in a rule.
    Wildcard(Arc<str>),
    Layer(LayerId),
    Net(NetId),
    /// A place in the list of net classes.
    NetClass(u32),
    /// All component classes of a footprint.
    ComponentClasses(Vec<Arc<str>>),
    PinType(Arc<str>),
}

impl From<bool> for Value {
    fn from(yes: bool) -> Self {
        Self::Number(if yes { 1.0 } else { 0.0 })
    }
}

impl Value {
    pub fn text(text: &str) -> Self {
        Self::Text(text.into())
    }

    /// Text that reads as a number is one, as in KiCad.
    pub fn text_or_number(text: &str) -> Self {
        match super::number(text) {
            Ok(number) if text.starts_with(|c: char| c.is_ascii_digit() || c == '-') => Self::Number(number),
            _ => Self::text(text),
        }
    }

    pub fn number(&self) -> f64 {
        if let Self::Number(n) = self { *n } else { 0.0 }
    }

    pub fn is_true(&self) -> bool {
        self.number() != 0.0
    }

    /// `None` when one of the two is undefined.
    pub fn equals(&self, other: &Self, facts: &Facts) -> Option<bool> {
        if matches!(self, Self::Undefined) || matches!(other, Self::Undefined) {
            return None;
        }
        // Text is on the right, so that the special kinds are always the first of the two.
        if matches!(self, Self::Text(_) | Self::Wildcard(_)) && !matches!(other, Self::Text(_) | Self::Wildcard(_)) {
            return other.equals(self, facts);
        }
        Some(match (self, other) {
            (Self::Null, Self::Null) => true,
            (Self::Number(a), Self::Number(b)) => a == b,
            (Self::Text(a) | Self::Wildcard(a), _) => other.fits(a),
            (Self::Layer(a), Self::Layer(b)) => a == b,
            (Self::Layer(layer), _) => facts.layers_named(other.pattern()?).contains(*layer),
            (Self::Net(a), Self::Net(b)) => a == b,
            (Self::Net(net), _) => other.fits(facts.net_name(*net)),
            (Self::NetClass(a), Self::NetClass(b)) => a == b,
            (Self::NetClass(class), _) => {
                other.fits(facts.class_name(*class)) || facts.class_parts(*class).iter().any(|name| other.fits(name))
            }
            (Self::ComponentClasses(a), Self::ComponentClasses(b)) => a == b,
            (Self::ComponentClasses(classes), _) => {
                other.fits(&classes.join(",")) || classes.iter().any(|name| other.fits(name))
            }
            (Self::PinType(a), Self::PinType(b)) => a == b,
            (Self::PinType(kind), _) => other.fits(kind) || pin_type_in_words(kind).is_some_and(|k| other.fits(k)),
            _ => false,
        })
    }

    /// Text as it was written.
    pub fn pattern(&self) -> Option<&str> {
        match self {
            Self::Text(text) | Self::Wildcard(text) => Some(text),
            _ => None,
        }
    }

    /// Whether `text` is what this text or wildcard says. Small and capital letters are the same.
    fn fits(&self, text: &str) -> bool {
        match self {
            Self::Text(own) => own.to_lowercase() == text.to_lowercase(),
            Self::Wildcard(own) => matches_wildcard(&own.to_lowercase(), &text.to_lowercase()),
            _ => false,
        }
    }
}

/// How the schematic editor calls some kinds of pin.
fn pin_type_in_words(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "tri_state" => "Tri-state",
        "power_in" => "Power input",
        "power_out" => "Power output",
        "no_connect" => "Unconnected",
        _ => return None,
    })
}

/// Whether `text` fits a pattern where `*` stands for anything and `?` for one character.
pub(crate) fn matches_wildcard(pattern: &str, text: &str) -> bool {
    if !pattern.contains(['*', '?']) {
        return pattern == text;
    }
    let (pattern, text): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    let (mut p, mut t) = (0, 0);
    // Where to go on from if the last star has to take in one more character.
    let mut retry = None;
    while t < text.len() {
        match pattern.get(p) {
            Some('*') => {
                retry = Some((p, t));
                p += 1;
            }
            Some(&c) if c == '?' || c == text[t] => {
                p += 1;
                t += 1;
            }
            _ => match retry {
                Some((star, from)) => {
                    retry = Some((star, from + 1));
                    (p, t) = (star + 1, from + 1);
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}
