//! The rules of the file as pieces of its text, and which of them are settings of one net.

use std::ops::Range;

use ecad_model::{LayerId, Nm, PadJoin};

use super::{NetRange, name};
use crate::Constraint;
use crate::custom::brackets::Item;
use crate::custom::{CustomRule, Kinds, brackets, rule};
use crate::facts::Facts;

/// One rule of the file, or its version.
pub(crate) struct Block {
    /// Where it stands in the text, with its brackets.
    pub at: Range<usize>,
    pub what: What,
}

pub(crate) enum What {
    Version,
    /// The user's own. `is_exception` says that it is about places rather than about whole nets.
    Other {
        is_exception: bool,
    },
    Net(NetBlock),
}

/// A rule that is about one net by its name and asks for nothing but what a net can be given here.
pub(crate) struct NetBlock {
    pub net: String,
    pub asks: Asks,
    /// Where the name of the rule and its condition are, with their quotes.
    pub name: Range<usize>,
    pub condition: Range<usize>,
}

pub(crate) enum Asks {
    /// Each with where it is written.
    Values(Vec<(Constraint, Value, Range<usize>)>),
    /// No tracks on this layer.
    LayerOff(LayerId),
    /// Narrower tracks at a part.
    Neck(Nm),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Value {
    Range(NetRange),
    Join(PadJoin),
}

impl Block {
    /// The rule if it is a setting of this net.
    pub fn of(&self, net: &str) -> Option<&NetBlock> {
        match &self.what {
            What::Net(block) if block.net == net => Some(block),
            _ => None,
        }
    }

    pub fn is_version(&self) -> bool {
        matches!(self.what, What::Version)
    }

    /// The clearance it gives its net.
    pub fn clearance(&self) -> Option<Nm> {
        let What::Net(block) = &self.what else { return None };
        block.values().iter().find_map(|(constraint, value, _)| match value {
            Value::Range(range) if *constraint == Constraint::Clearance => range.min,
            _ => None,
        })
    }
}

impl NetBlock {
    pub fn values(&self) -> &[(Constraint, Value, Range<usize>)] {
        match &self.asks {
            Asks::Values(values) => values,
            _ => &[],
        }
    }
}

/// Everything in the file, in order. Nothing when it cannot be read.
pub(super) fn read(source: &str, facts: &Facts) -> Vec<Block> {
    let lists = brackets::read(source).unwrap_or_default();
    let block = |list: &Item| Block {
        at: place(list, source),
        what: net_block(list, source, facts).map_or_else(|| other(list, facts), What::Net),
    };
    lists.iter().map(block).collect()
}

/// Where a piece of the text is in it.
fn place(item: &Item, source: &str) -> Range<usize> {
    let start = item.source.as_ptr() as usize - source.as_ptr() as usize;
    start..start + item.source.len()
}

fn parsed(list: &Item, facts: &Facts) -> Option<CustomRule> {
    if list.head() != Some("rule") {
        return None;
    }
    let mut problems = Vec::new();
    let rule = rule::read(list, facts, &mut problems);
    problems.is_empty().then_some(rule)
}

fn other(list: &Item, facts: &Facts) -> What {
    if list.head() == Some("version") {
        return What::Version;
    }
    let rule = parsed(list, facts);
    let condition = rule.as_ref().and_then(|rule| rule.condition.as_ref());
    What::Other {
        is_exception: condition.is_some_and(|condition| condition.is_about_places()),
    }
}

fn net_block(list: &Item, source: &str, facts: &Facts) -> Option<NetBlock> {
    // What a variable stands for can change, so that is for the user alone.
    let rule = parsed(list, facts).filter(|rule| rule.severity.is_none() && !list.source.contains("${"))?;
    let (net, at_a_part) = name::read(&rule.condition.as_ref()?.source)?;
    let net = match name::taken_for(&net, facts)[..] {
        // The net is gone. A pattern is not the name of one.
        [] if !net.contains(['*', '?']) => net,
        [only] if only.eq_ignore_ascii_case(&net) => only.to_owned(),
        _ => return None,
    };
    let part = |head: &str| list.rest().iter().find(|part| part.head() == Some(head));
    Some(NetBlock {
        net,
        asks: asks(&rule, list, source, at_a_part)?,
        name: place(list.rest().first()?, source),
        condition: place(part("condition")?.rest().first()?, source),
    })
}

/// What the rule asks for, if all of it can be a setting of a net.
fn asks(rule: &CustomRule, list: &Item, source: &str, at_a_part: bool) -> Option<Asks> {
    if let Some(layers) = rule.layers {
        let mut on = layers.iter();
        let (Some(layer), None, [only]) = (on.next(), on.next(), &rule.demands[..]) else {
            return None;
        };
        let is_ban = only.constraint == Constraint::Disallow && only.forbids == Kinds::TRACKS;
        return (is_ban && !at_a_part).then_some(Asks::LayerOff(layer));
    }
    let places = list.rest().iter().filter(|part| part.head() == Some("constraint"));
    let values = rule.demands.iter().zip(places).map(|(demand, part)| {
        let range = NetRange {
            min: demand.min,
            usual: demand.opt,
            max: demand.max,
        };
        let value = match demand.constraint {
            Constraint::ZoneConnection => Value::Join(demand.join),
            constraint if super::RANGES.iter().any(|(_, known)| *known == constraint) => Value::Range(range),
            _ => return None,
        };
        (!demand.in_time).then(|| (demand.constraint, value, place(part, source)))
    });
    let values: Vec<_> = values.collect::<Option<_>>()?;
    match (at_a_part, &values[..]) {
        (false, []) => None,
        (false, _) => Some(Asks::Values(values)),
        (true, [(Constraint::TrackWidth, Value::Range(range), _)]) => {
            let only_min = range.usual.or(range.max).is_none();
            range.min.filter(|_| only_min).map(Asks::Neck)
        }
        (true, _) => None,
    }
}
