//! Which copper is fed, and what the user has to put right when some is not.

use std::collections::HashMap;

use ecad_model::Board;

use super::network::{Ends, HOLD, Network};
use crate::sets::Sets;
use crate::setup::{Load, Setup};
use crate::{Failure, Problem};

/// The circuits that have a source, each with whether its return path is part of the picture.
type Fed = HashMap<u32, bool>;

impl Network {
    /// Finds what each source reaches, holds one point of every circuit at zero volts, and turns
    /// down loads that nothing feeds.
    pub(super) fn find_circuits(&mut self, board: &Board, setup: &Setup) -> Result<(), Failure> {
        let mut circuits = self.circuits();
        let mut problems = Vec::new();
        let fed = if setup.sources.is_empty() || self.sources.is_empty() {
            self.hold_measurement(&mut circuits, &mut problems)
        } else {
            let fed = self.hold_sources(setup, &mut circuits, &mut problems);
            for (load, ends) in setup.loads.iter().zip(&self.loads) {
                problems.extend(self.load_problem(board, load, ends, &fed, &mut circuits));
            }
            fed
        };
        if !problems.is_empty() {
            return Err(Failure::Problems(problems));
        }
        self.dead = (0..self.size as u32)
            .map(|i| !fed.contains_key(&circuits.find(i)))
            .collect();
        Ok(())
    }

    /// The values that something joins.
    fn circuits(&self) -> Sets {
        let mut sets = Sets::new(self.size);
        for s in &self.sheets {
            for c in &s.sheet.cells {
                let mut last = None;
                for &(i, _) in c.nodes.iter().flat_map(|&n| s.sheet.ties(n)) {
                    let i = i + s.first as u32;
                    if let Some(l) = last.replace(i).filter(|&l| l != i) {
                        sets.join(l, i);
                    }
                }
            }
        }
        let ties = self.ties.iter().flat_map(|t| &t.entries);
        ties.chain(&self.inside).for_each(|e| sets.join(e.0, e.1));
        for h in &self.holes {
            h.nodes.windows(2).for_each(|w| sets.join(w[0].1 as u32, w[1].1 as u32));
        }
        sets
    }

    fn hold_sources(&mut self, setup: &Setup, circuits: &mut Sets, problems: &mut Vec<Problem>) -> Fed {
        let mut fed = Fed::new();
        for (s, ends) in setup.sources.iter().zip(&self.sources) {
            let Some((a, b)) = ends.joined else { continue };
            if s.volts == 0.0 && b.is_some() {
                continue;
            }
            let circuit = circuits.find(a as u32);
            if *fed.entry(circuit).or_insert(b.is_some()) != b.is_some() {
                problems.push(Problem::new(format!(
                    "Source {} shares copper with another source, but only one of them says where its current \
                     returns. Give both a return, or neither.",
                    s.name
                )));
            } else if let Some(b) = b
                && !self.inside.iter().any(|e| e.2 == HOLD && circuits.find(e.0) == circuit)
            {
                self.inside.push((b as u32, b as u32, HOLD));
            }
        }
        fed
    }

    /// In a measurement the second spot is the reference.
    fn hold_measurement(&mut self, circuits: &mut Sets, problems: &mut Vec<Problem>) -> Fed {
        let node = |pins: &[usize]| self.contacts[pins[0]].node as u32;
        let (a, b) = (node(&self.loads[0].from), node(&self.loads[0].to));
        if circuits.find(a) != circuits.find(b) {
            problems.push(Problem::new("No copper joins these two points."));
        }
        self.inside.push((b, b, HOLD));
        Fed::from([(circuits.find(b), true)])
    }

    /// Why a load cannot be fed, if it cannot.
    fn load_problem(&self, board: &Board, load: &Load, ends: &Ends, fed: &Fed, circuits: &mut Sets) -> Option<Problem> {
        let mut circuit = |contact: usize| circuits.find(self.contacts[contact].node as u32);
        let pins = || ends.from.iter().chain(&ends.to);
        let lost: Vec<usize> = pins().copied().filter(|&c| !fed.contains_key(&circuit(c))).collect();
        if let Some(&first) = lost.first() {
            let contact = &self.contacts[first];
            let what = if lost.len() == pins().count() { "" } else { "Part of " };
            let net = board.nets.get(contact.net.0 as usize).map_or("", |n| &n.name);
            return Some(Problem {
                text: format!(
                    "{what}{} on {net} is not joined to any source by copper. Finish its tracks and areas, or \
                     take it out of the setup.",
                    load.name
                ),
                at: Some(contact.at),
            });
        }
        let from = circuit(*ends.from.first()?);
        let returned = ends.to.first().map(|&c| circuit(c));
        let name = &load.name;
        match (fed.get(&from), returned) {
            (Some(true), None) => Some(Problem::new(format!(
                "{name} does not say where its current returns, but its source does. Pick its ground pins in the \
                 setup."
            ))),
            (Some(false), Some(_)) => Some(Problem::new(format!(
                "{name} says where its current returns, but its source does not. Pick the source's ground pins \
                 in the setup."
            ))),
            (_, Some(to)) if to != from => Some(Problem::new(format!(
                "The two sides of {name} belong to different circuits. Check its ground pins in the setup."
            ))),
            _ => None,
        }
    }
}
