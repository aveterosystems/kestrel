//! Follows nets, and keeps the cross-sections it has solved.

use std::collections::{HashMap, HashSet};

use ecad_model::{Board, NetId, Track};
use rayon::prelude::*;

use super::AlongNet;
use super::apart::fill_in;
use super::copper::{BoardCopper, is_line};
use super::cut::{Care, USUAL};
use super::pieces::{Ohms, Sample, join, samples};
use crate::impedance::answer::on_grid;
use crate::impedance::section::Section;
use crate::impedance::shape::shape;
use crate::impedance::stackup::Stackup;
use crate::impedance::trust::about_stackup;
use crate::{Control, Failure, Problem};

/// Works out impedance along nets. Hold on to it for as long as the stackup stays the same: what was
/// solved once is not solved again for the next net, or after an edit.
pub struct Follower {
    pub(super) stack: Stackup,
    pub(super) care: Care,
    solved: HashMap<Section, Ohms>,
}

impl Follower {
    pub fn new(stack: Stackup) -> Self {
        Self::with(stack, USUAL)
    }

    pub(in crate::impedance) fn with(stack: Stackup, care: Care) -> Self {
        Self {
            stack,
            care,
            solved: HashMap::new(),
        }
    }

    /// How many different cross-sections were solved so far.
    pub fn solved(&self) -> usize {
        self.solved.len()
    }

    /// Works out every track of a net. `partner` is the other net of a differential pair. Fails for a
    /// net that [is no line](is_line). When stopped, it keeps what it has solved.
    pub fn along_net(
        &mut self,
        board: &Board,
        net: NetId,
        partner: Option<NetId>,
        control: &Control,
    ) -> Result<AlongNet, Failure> {
        if !is_line(board, net) {
            return Err(Failure::Problems(vec![no_line(board, net)]));
        }
        control.now("Reading the copper")?;
        let copper = BoardCopper::new(board);
        control.now("Cutting across the tracks")?;
        let tracks: Vec<(usize, &Track)> = board.tracks.iter().enumerate().filter(|(_, t)| t.net == net).collect();
        let cut = |&(i, track): &(usize, &Track)| {
            control.check()?;
            Ok(samples(i, track, partner, &self.stack, &copper, &self.care))
        };
        let samples = tracks
            .par_iter()
            .map(cut)
            .collect::<Result<Vec<_>, Failure>>()?
            .concat();
        control.now("Solving the cross-sections")?;
        self.solve(&samples, control)?;
        let mut pieces = join(board, net, &samples, &self.solved);
        if partner.is_some() {
            fill_in(&mut pieces);
        }
        Ok(AlongNet {
            pieces,
            doubts: crate::stack::unfilled(board, None),
            assumptions: assumptions(&self.stack),
        })
    }

    fn solve(&mut self, samples: &[Sample], control: &Control) -> Result<(), Failure> {
        let sections = samples.iter().filter_map(|s| s.meeting.section.as_ref());
        let new: HashSet<&Section> = sections.filter(|s| !self.solved.contains_key(*s)).collect();
        let one = |section: &Section| {
            control.check().ok()?;
            Some((section.clone(), ohms(&self.stack, section, self.care.fineness)))
        };
        let found: Vec<(Section, Ohms)> = new.into_par_iter().filter_map(one).collect();
        self.solved.extend(found);
        control.check()
    }
}

/// Of the first track by itself, and against the second.
pub(super) fn ohms(stack: &Stackup, section: &Section, fineness: f64) -> Ohms {
    let Ok((_, matrices)) = shape(stack, section).and_then(|s| on_grid(&s, fineness)) else {
        return [None; 2];
    };
    let count = section.tracks.len();
    let against: Vec<f64> = (0..count).map(|i| [1.0, -1.0].get(i).copied().unwrap_or(0.0)).collect();
    let pair = (count > 1).then(|| matrices.impedance.between(&against, &against));
    [Some(matrices.impedance.at(0, 0)), pair]
}

fn no_line(board: &Board, net: NetId) -> Problem {
    let name = board.nets.get(net.0 as usize).map_or("", |n| &n.name);
    Problem::new(format!(
        "{name} is mostly filled copper, so its tracks are not lines and have no useful impedance. Choose a signal net."
    ))
}

fn assumptions(stack: &Stackup) -> Vec<String> {
    let mut out: Vec<String> = [
        "Each cut is solved as if the line went on like that for ever. Bends, vias, pads and the ends of openings are \
         not lines, and the figures close to them are only a hint.",
        "Filled areas of every other net, and the tracks of those nets, carry the return current. Whether they are \
         joined to each other is not looked at.",
        "The nearest track on each side counts, if it runs within 30 degrees of the same way. Tracks on other layers \
         are not looked at.",
        "Solder mask covers all tracks on the outer layers.",
    ]
    .map(String::from)
    .to_vec();
    out.extend(about_stackup(stack));
    out
}
