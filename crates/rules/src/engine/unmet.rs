//! Rules of the project that cannot do what they are there for, so that nobody takes silence for an answer.

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_model::{NetId, Severity};

use super::Rules;
use crate::custom::CustomRule;
use crate::expression::{Expression, Question};
use crate::facts::is_pad_meant;
use crate::{Constraint, Item};

impl Rules {
    /// The rules that name an area, part, layer, class or net that this board does not have, each with the
    /// name. As in KiCad this is no mistake in the file, but it may be one in the spelling.
    pub fn unknown_names(&self) -> Vec<(&str, Arc<str>)> {
        let found = self.conditions().flat_map(|(rule, condition)| {
            let names = condition.unknown_names(&self.facts);
            names.into_iter().map(|name| (&*rule.name, name))
        });
        found.collect::<BTreeSet<_>>().into_iter().collect()
    }

    /// The rules about a way between two parts, with the nets they mean that have no such way or more ends than
    /// one. Nothing on these is checked by the rule.
    pub fn nets_without_a_way(&self) -> Vec<(&str, NetId)> {
        let mut found = BTreeSet::new();
        for (rule, condition) in self.conditions() {
            let Some([from, to]) = condition.ends() else { continue };
            let pads = |written: Arc<str>| {
                let all = self
                    .facts
                    .board
                    .footprints
                    .iter()
                    .flat_map(|f| f.pads.iter().map(move |p| (f, p)));
                all.filter(move |(f, p)| p.net != NetId::NONE && is_pad_meant(f, p, &written))
            };
            let ends: BTreeSet<NetId> = pads(to.clone()).map(|(_, pad)| pad.net).collect();
            for (footprint, pad) in pads(from.clone()).filter(|(_, pad)| ends.contains(&pad.net)) {
                let item = Item::Pad(footprint, pad);
                let question = Question {
                    facts: &self.facts,
                    constraint: Constraint::Length,
                    a: item,
                    b: None,
                    layer: None,
                    any_way: true,
                };
                if condition.holds(&question) && !self.facts.is_between(item, &from, &to) {
                    found.insert((&*rule.name, pad.net));
                }
            }
        }
        found.into_iter().collect()
    }

    fn conditions(&self) -> impl Iterator<Item = (&CustomRule, &Expression)> {
        let is_wanted = |rule: &&CustomRule| rule.severity != Some(Severity::Ignore);
        let rules = self.custom.iter().filter(is_wanted);
        rules.filter_map(|rule| Some((rule, rule.condition.as_ref()?)))
    }
}
