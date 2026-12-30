//! Every rule about the gap between two things, and the one that holds.

use ecad_model::{LayerId, LayerKind, LayerSet, NetId, Nm};

use crate::expression::Question;
use crate::{Answer, ClassPart, Constraint, Item, Reason, Rules};

/// The rules about a gap, the strongest first.
#[derive(Clone, Debug, PartialEq)]
pub struct Trail {
    pub constraint: Constraint,
    /// The layer it is asked on. `None` when the two are on none together, as copper and the edge of the board.
    pub layer: Option<LayerId>,
    pub steps: Vec<Step>,
    /// Which of them holds.
    pub holds: usize,
    /// What it asks for.
    pub least: Nm,
}

/// One rule on the way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub from: Reason,
    pub least: Nm,
    /// Whether it is about these two.
    pub fits: bool,
}

/// Why no rule asks for a gap between two things.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unruled {
    SameNet,
    /// They are on no layer together.
    Apart,
    /// Nothing is asked of such things.
    Nothing,
}

impl Rules {
    /// Which rules there are about the gap between two things, and which one holds. `layer` counts when both are on it.
    pub fn trail(&self, a: Item, b: Item, layer: Option<LayerId>) -> Result<Trail, Unruled> {
        let constraint = self.gap_between(a, b)?;
        let shared = a.layers(self.board()).0 & b.layers(self.board()).0;
        let shared = LayerSet(shared);
        let layer = layer.filter(|layer| shared.contains(*layer)).or(shared.iter().next());
        let answer = self.ask(constraint, a, Some(b), layer);
        let question = Question {
            facts: &self.facts,
            constraint,
            a,
            b: Some(b),
            layer,
            any_way: false,
        };
        let mut steps = self.custom_steps(&question);
        steps.extend(self.built_in_steps(constraint, a, b));
        let holds = place_of(&mut steps, &answer);
        Ok(Trail {
            constraint,
            layer,
            steps,
            holds,
            least: answer.least(),
        })
    }

    /// What kind of gap there is to keep between two things.
    fn gap_between(&self, a: Item, b: Item) -> Result<Constraint, Unruled> {
        let board = self.board();
        let is_edge = |item: Item| {
            let mut layers = item.layers(board).iter().filter_map(|l| board.layers.get(l.0 as usize));
            layers.any(|layer| layer.kind == LayerKind::Edge)
        };
        if let (Item::Footprint(_), Item::Footprint(_)) = (a, b) {
            return Ok(Constraint::CourtyardClearance);
        }
        if is_edge(a) != is_edge(b) {
            return Ok(Constraint::EdgeClearance);
        }
        let nets = [a, b].map(|item| item.net(board));
        if a.is_same(b) || (nets[0] == nets[1] && nets[0].is_some_and(|net| net != NetId::NONE)) {
            return Err(Unruled::SameNet);
        }
        if a.layers(board).0 & b.layers(board).0 == 0 {
            return Err(Unruled::Apart);
        }
        match nets {
            [Some(_), Some(_)] => Ok(Constraint::Clearance),
            _ => Err(Unruled::Nothing),
        }
    }

    fn custom_steps(&self, question: &Question) -> Vec<Step> {
        let fitting: Vec<u32> = self.fitting(question).map(|(rule, _)| rule).collect();
        let rules = self.custom.iter().enumerate().rev();
        let steps = rules.filter_map(|(n, rule)| {
            let demand = rule
                .demands
                .iter()
                .find(|demand| demand.constraint == question.constraint)?;
            let n = n as u32;
            Some(Step {
                from: Reason::Rule(n),
                least: demand.min?,
                fits: fitting.contains(&n),
            })
        });
        steps.collect()
    }

    /// What the classes, the areas and the board ask for, the larger first, as that is the one which counts.
    fn built_in_steps(&self, constraint: Constraint, a: Item, b: Item) -> Vec<Step> {
        let limits = &self.facts.limits;
        let step = |from, least| Step {
            from,
            least,
            fits: true,
        };
        let board = |least| vec![step(Reason::Board, least)];
        match constraint {
            Constraint::Clearance => {}
            Constraint::EdgeClearance => return board(limits.edge_clearance),
            _ => return board(0),
        }
        let class = |item: Item| {
            self.facts
                .class(self.facts.class_of(item.net(self.board()).unwrap_or(NetId::NONE)))
        };
        let classes = [a, b].map(|item| class(item).clearance);
        let classes = classes.map(|given| step(Reason::Class(given.by, ClassPart::Usual), given.value));
        let areas = [a, b].into_iter().filter_map(|item| match item {
            Item::Zone(zone, _) => Some(step(Reason::Zone, zone.clearance)),
            _ => None,
        });
        let mut steps: Vec<Step> = classes.into_iter().chain(areas).collect();
        steps.sort_by_key(|step| std::cmp::Reverse(step.least));
        steps.dedup();
        steps.push(step(Reason::Board, limits.clearance));
        steps
    }
}

/// Where the rule that decided is among the steps. One that isn't there yet, such as the setting of a pad, goes first.
fn place_of(steps: &mut Vec<Step>, answer: &Answer) -> usize {
    let is_it = |step: &Step| step.fits && step.from == answer.reason;
    steps.iter().position(is_it).unwrap_or_else(|| {
        let step = Step {
            from: answer.reason,
            least: answer.least(),
            fits: true,
        };
        steps.insert(0, step);
        0
    })
}
