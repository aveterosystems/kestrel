//! Answers what the rules ask for between two things.
//!
//! - `answer`: what comes back, and the reason in words
//! - `built_in`: what the board setup and the net classes ask for
//! - `local`: what single pads, footprints and zones ask for themselves
//! - `forbidden`: what may not be somewhere at all
//! - `parts`: who decides the least, the usual and the most of a figure
//! - `unmet`: which rules cannot do what they are there for
//!
//! The strongest comes first: settings of a pad or footprint, then custom rules, of which the last
//! one in the file that fits wins, then net classes and the board setup.
//!
//! Ported from `DRC_ENGINE::EvalRules` in KiCad's `pcbnew/drc/drc_engine.cpp`.
//! Copyright (C) 2017 Jean-Pierre Charras. Copyright (C) 2014 Dick Hollenbeck.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

mod answer;
mod built_in;
mod forbidden;
mod local;
mod parts;
#[cfg(test)]
mod tests;
mod unmet;

use std::borrow::Cow;
use std::sync::{Arc, OnceLock};

use ecad_model::{
    Board, CheckSettings, DesignSettings, Footprint, LayerId, NetId, Nm, Pad, PadJoin, PadKind, SignalChecks, Text,
    Zone,
};

use crate::custom::{self, CustomRule, Demand, Problem};
use crate::expression::Question;
use crate::facts::{Courtyards, Facts, Pair};
use crate::shape::{DrawText, Outline, Strokes};
use crate::{Constraint, Item, net};
pub use answer::{Answer, ClassPart, Reason};
pub(crate) use forbidden::kinds_in;

/// Clearances above this are cut down to it, as in KiCad.
const LARGEST_CLEARANCE: Nm = 500_000_000;

/// The rules of a board. It never changes, so threads can share it. After an edit, make the next one
/// with [`Rules::after`].
pub struct Rules {
    pub(crate) facts: Facts,
    pub(crate) custom: Vec<CustomRule>,
    /// Which custom rules and which of their demands are about each constraint, in file order.
    by_constraint: Vec<Vec<(u32, u32)>>,
    problems: Vec<Problem>,
    /// By constraint, as every search for neighbours asks for it.
    largest: Vec<OnceLock<Nm>>,
    /// The custom rules as pieces of their file, to tell which of them are settings of a net.
    pub(crate) blocks: OnceLock<Vec<net::Block>>,
}

impl Rules {
    pub fn new(board: &Board, settings: &DesignSettings, draw_text: DrawText) -> Self {
        Self::from_facts(Facts::new(board, Arc::new(settings.clone()), draw_text, None))
    }

    /// The same settings for a board that has changed since.
    pub fn after(&self, board: &Board) -> Self {
        let before = &self.facts;
        Self::from_facts(Facts::new(
            board,
            before.settings.clone(),
            before.draw_text,
            Some(before),
        ))
    }

    fn from_facts(facts: Facts) -> Self {
        let (custom, problems) = match custom::read(facts.rule_text(), &facts) {
            Ok(rules) => (net::without_necks(rules, &facts), Vec::new()),
            Err(problems) => (Vec::new(), problems),
        };
        let mut by_constraint = vec![Vec::new(); Constraint::COUNT];
        for (n, rule) in custom.iter().enumerate() {
            for (d, demand) in rule.demands.iter().enumerate() {
                by_constraint[demand.constraint as usize].push((n as u32, d as u32));
            }
        }
        Self {
            facts,
            custom,
            by_constraint,
            problems,
            largest: vec![OnceLock::new(); Constraint::COUNT],
            blocks: OnceLock::new(),
        }
    }

    /// What is wrong with the project's own rules. If anything is, none of them count.
    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    pub fn board(&self) -> &Board {
        &self.facts.board
    }

    pub fn settings(&self) -> &DesignSettings {
        &self.facts.settings
    }

    /// How bad each kind of finding is, and which are accepted.
    pub fn check_settings(&self) -> &CheckSettings {
        self.facts.check_settings()
    }

    /// What is asked of `a`, or between `a` and `b`. Without a layer, a rule for any layer counts.
    pub fn ask(&self, constraint: Constraint, a: Item, b: Option<Item>, layer: Option<LayerId>) -> Answer {
        let question = Question {
            facts: &self.facts,
            constraint,
            a,
            b,
            layer,
            any_way: false,
        };
        if let Some(answer) = local::override_for(&question) {
            return answer;
        }
        if !built_in::is_about(&question) {
            return local::raise(Answer::default(), &question);
        }
        let mut answer = Answer::default();
        self.apply_custom(&question, &mut answer);
        if answer.reason.is_custom() {
            built_in::fill(&question, &mut answer);
            return answer;
        }
        if let Some(of_footprint) = local::of_footprint(&question) {
            self.apply_custom(&of_footprint, &mut answer);
            if answer.reason.is_custom() {
                return answer;
            }
        }
        built_in::fill(&question, &mut answer);
        local::raise(answer, &question)
    }

    /// How a zone joins a pad on a layer: with spokes, solid or not at all.
    pub fn join(&self, footprint: &Footprint, pad: &Pad, zone: &Zone, layer: LayerId) -> (PadJoin, Reason) {
        let question = Question {
            facts: &self.facts,
            constraint: Constraint::ZoneConnection,
            a: Item::Pad(footprint, pad),
            b: Some(Item::Zone(zone, None)),
            layer: Some(layer),
            any_way: false,
        };
        let custom = |question: &Question| {
            let mut fitting = self.fitting(question);
            fitting.next().map(|(n, demand)| (demand.join, Reason::Rule(n)))
        };
        let own = pad.joining.join.map(|join| (join, Reason::Pad));
        let (join, reason) = own
            .or_else(|| custom(&question))
            .or_else(|| custom(&local::of_footprint(&question)?))
            .or_else(|| Some((footprint.pad_join?, Reason::Footprint)))
            .unwrap_or((zone.join, Reason::Zone));
        let join = match join {
            PadJoin::SpokesOnHoles if pad.kind == PadKind::Through => PadJoin::Spokes,
            PadJoin::SpokesOnHoles => PadJoin::Solid,
            other => other,
        };
        (join, reason)
    }

    /// The assertions of the project's own rules that do not hold for `item`.
    pub fn failed_assertions(&self, item: Item) -> Vec<Answer> {
        let layers = item.layers(&self.facts.board);
        let question = Question {
            facts: &self.facts,
            constraint: Constraint::Assertion,
            a: item,
            b: None,
            layer: layers.iter().next(),
            any_way: false,
        };
        let failed = self.fitting(&question).filter(|(_, demand)| {
            let test = demand.test.as_ref();
            test.is_some_and(|test| !test.holds(&question))
        });
        let mut answers: Vec<Answer> = failed.map(|(n, _)| self.answer_of(n)).collect();
        answers.reverse();
        answers
    }

    /// The assertion of a rule, as written.
    pub fn assertion(&self, reason: Reason) -> Option<&str> {
        let Reason::Rule(n) = reason else { return None };
        let demands = &self.custom.get(n as usize)?.demands;
        demands.iter().find_map(|d| Some(&*d.test.as_ref()?.source))
    }

    /// Whether the project's own rules have anything to say about a constraint.
    pub fn has_custom(&self, constraint: Constraint) -> bool {
        !self.by_constraint[constraint as usize].is_empty()
    }

    /// Whether a custom rule looks at what is in the courtyard of this footprint or in this zone, so
    /// that moving it can change what is asked of other things.
    pub fn look_into(&self, place: Item) -> bool {
        let mut conditions = self.custom.iter().filter_map(|rule| rule.condition.as_ref());
        conditions.any(|condition| condition.looks_into(place, &self.facts))
    }

    /// Whether a custom rule looks at the way a net takes, so that moving a track can change what is
    /// asked of the rest of its net. Those about lengths do not count, as they are for whole nets.
    pub fn depend_on_ways(&self) -> bool {
        let is_length = |demand: &Demand| matches!(demand.constraint, Constraint::Length | Constraint::Skew);
        self.custom.iter().any(|rule| {
            let is_about_ways = rule.condition.as_ref().is_some_and(|c| c.is_about_ways());
            is_about_ways && !rule.demands.iter().all(is_length)
        })
    }

    /// Whether a custom rule is about a way from one pad to another, and `item` lies on that way. Two
    /// ways share the pads and vias where they meet, whichever rule is the stronger one there.
    pub fn is_on_way_of(&self, rule: u32, item: Item, layer: Option<LayerId>) -> bool {
        let Some(rule) = self.custom.get(rule as usize) else {
            return false;
        };
        let question = Question {
            facts: &self.facts,
            constraint: Constraint::Length,
            a: item,
            b: None,
            layer,
            any_way: false,
        };
        let condition = rule.condition.as_ref().filter(|condition| condition.is_about_ways());
        let is_on_layer = layer.is_none_or(|l| rule.layers.is_none_or(|layers| layers.contains(l)));
        is_on_layer && condition.is_some_and(|condition| condition.holds(&question))
    }

    /// The most that any two items can have to keep apart.
    pub fn largest(&self, constraint: Constraint) -> Nm {
        *self.largest[constraint as usize].get_or_init(|| {
            let demands = self.by_constraint[constraint as usize].iter();
            let custom = demands.filter_map(|&(rule, demand)| self.custom[rule as usize].demands[demand as usize].min);
            let largest = custom
                .max()
                .unwrap_or(0)
                .max(built_in::largest(&self.facts, constraint));
            largest.min(LARGEST_CLEARANCE)
        })
    }

    /// The outline of an item on a layer, with its text drawn.
    pub fn outline(&self, item: Item, layer: LayerId) -> Outline {
        self.facts.outline(item, layer)
    }

    /// The lines that a text without outlines of its own is drawn with, where they are on the board.
    pub fn strokes(&self, text: &Text, footprint: Option<&Footprint>) -> Strokes {
        self.facts.strokes(text, footprint)
    }

    pub fn courtyards(&self, footprint: &Footprint) -> Cow<'_, Courtyards> {
        self.facts.courtyards(footprint)
    }

    /// The pair that a net is one half of.
    /// What the checks of return paths and crosstalk ask for.
    pub fn signal_checks(&self) -> &SignalChecks {
        &self.board().signal_checks
    }

    /// Whether the return path and crosstalk of a net are checked: when one of its classes is listed for it.
    pub fn checks_signals(&self, net: NetId) -> bool {
        let listed = &self.signal_checks().classes;
        net != NetId::NONE
            && self
                .facts
                .class_parts(self.facts.class_of(net))
                .iter()
                .any(|part| listed.contains(part))
    }

    pub fn pair(&self, net: NetId) -> Option<&Pair> {
        self.facts.pair(net)
    }

    /// Attoseconds for each nanometre of a track of a net on a layer, which the router and the checks both ask.
    pub fn track_delay(&self, net: NetId, layer: LayerId, width: Nm) -> f64 {
        self.facts.track_delay(net, layer, width)
    }

    /// The width of tracks of a net on a layer, and the gap between the two of a pair, that its tuning profile
    /// gives from the impedance it was worked out for. `None` where it gives none.
    pub fn profile_sizes(&self, net: NetId, layer: LayerId) -> Option<(Nm, Option<Nm>)> {
        let layer = self.facts.profile_layer(net, layer).filter(|layer| layer.width > 0)?;
        Some((layer.width, Some(layer.gap).filter(|&gap| gap > 0)))
    }

    /// Attoseconds for each nanometre that a via of a net goes down.
    pub fn via_delay(&self, net: NetId) -> f64 {
        self.facts.via_delay(net)
    }

    /// Whether the item is copper of a net tie that may touch `net`.
    pub fn is_tied(&self, item: Item, net: NetId) -> bool {
        self.facts.is_tied(item, net)
    }

    /// The custom demands that hold, the strongest first.
    pub(crate) fn fitting<'a>(&'a self, question: &'a Question) -> impl Iterator<Item = (u32, &'a Demand)> {
        let demands = self.by_constraint[question.constraint as usize].iter().rev();
        demands.filter_map(move |&(n, demand)| {
            let rule = &self.custom[n as usize];
            let on_layer = question
                .layer
                .is_none_or(|l| rule.layers.is_none_or(|layers| layers.contains(l)));
            let holds = || rule.condition.as_ref().is_none_or(|c| c.holds(question));
            (on_layer && holds()).then(|| (n, &rule.demands[demand as usize]))
        })
    }

    fn answer_of(&self, rule: u32) -> Answer {
        Answer {
            reason: Reason::Rule(rule),
            severity: self.custom[rule as usize].severity,
            ..Answer::default()
        }
    }

    fn apply_custom(&self, question: &Question, answer: &mut Answer) {
        let is_distance = question.constraint.is_distance();
        for (n, demand) in self.fitting(question) {
            if answer.reason == Reason::Nothing {
                *answer = self.answer_of(n);
                (answer.in_time, answer.within_pairs) = (demand.in_time, demand.within_pairs);
            }
            answer.min = answer.min.or(demand.min);
            answer.opt = answer.opt.or(demand.opt);
            answer.max = answer.max.or(demand.max);
            if answer.min.is_some() && (is_distance || (answer.opt.is_some() && answer.max.is_some())) {
                break;
            }
        }
        if is_distance {
            answer.min = answer.min.map(|min| min.min(LARGEST_CLEARANCE));
        }
    }
}
