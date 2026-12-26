//! Refining an answer until it is good enough.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use ecad_model::Board;

use super::{Aim, Results, Study, notes};
use crate::control::Control;
use crate::heat::{self, Shape, State};
use crate::mesh::Key;
use crate::power::{self, CopperCache, Job, Network, Ready, Splits, Warmth};
use crate::setup::Setup;
use crate::stack::{outer_copper, with_holes};
use crate::{Failure, Problem};

/// The solved currents, kept for the next question.
pub(super) struct KeptPower {
    pub ready: Ready,
    /// The even temperature its matrix is for. `None` when it followed a map.
    pub level: Option<f64>,
}

/// The solved temperatures, kept for the next question.
pub(super) struct KeptHeat {
    pub model: heat::Model,
    pub state: State,
}

/// A mesh this much better than what is unknown about the board itself is good enough, as a share.
const FAR_BELOW_DOUBT: f64 = 0.03;

/// Answers questions about one snapshot of a board.
pub struct Solver {
    /// As it was given, and with the holes the setup asks for.
    given: Board,
    pub(super) board: Board,
    pub(super) copper: CopperCache,
    /// What the kept meshes are for.
    setup: Setup,
    halvings: u32,
    pub(super) power: Option<KeptPower>,
    splits: Splits,
    pub(super) shape: Option<Shape>,
    pub(super) heat: Option<KeptHeat>,
    heat_splits: Vec<HashSet<Key>>,
}

impl Solver {
    /// Takes a snapshot. Cloning a board is cheap.
    pub fn new(board: &Board) -> Self {
        Self {
            given: board.clone(),
            board: board.clone(),
            copper: HashMap::new(),
            setup: Setup::default(),
            halvings: 0,
            power: None,
            splits: HashMap::new(),
            shape: None,
            heat: None,
            heat_splits: vec![],
        }
    }

    /// Solves a setup, giving a quick answer to `each` first and then better ones. The last is
    /// also returned. When only voltages, currents, powers or the air changed since the last call,
    /// the mesh is kept and the answer is much faster.
    pub fn solve(
        &mut self,
        setup: &Setup,
        study: Study,
        aim: &Aim,
        control: &Control,
        mut each: impl FnMut(&Results),
    ) -> Result<Results, Failure> {
        let start = Instant::now();
        check(setup, study)?;
        self.drop_what_does_not_fit(setup, aim);
        let mut before = [[f64::MAX; 2]; 2];
        loop {
            let (power, heat) = self.agree(setup, study, aim, control)?;
            let (power, power_split) = power.unzip();
            let (heat, heat_split) = heat.unzip();
            let (power_split, heat_split) = (power_split.unwrap_or_default(), heat_split.unwrap_or_default());
            control.now("Reading the results")?;
            let squares = [
                power.as_ref().map_or(0, |_| self.power_squares()),
                heat.as_ref().map_or(0, |_| self.heat_squares()),
            ];
            let errors = [
                power.as_ref().map_or(0.0, |p| p.error),
                heat.as_ref().map_or(0.0, |h| h.error),
            ];
            let split = [!power_split.is_empty(), heat_split.iter().any(|s| !s.is_empty())];
            // Halving squares cannot tell what nobody knows of the board.
            let doubt = heat.as_ref().and_then(|h| h.hottest.first());
            let doubt = doubt.map_or(0.0, |h| h.within / (h.celsius - setup.air.ambient_c));
            let enough = [aim.error, aim.error.max(FAR_BELOW_DOUBT * doubt)];
            // Stops once two rounds of splitting take less than three tenths off the error.
            let more = [0, 1].map(|i| {
                errors[i] > enough[i] && split[i] && errors[i] <= 0.7 * before[0][i] && squares[i] * 2 <= aim.squares
            });
            before = [before[1], errors];
            let model = self.heat.as_ref().map(|k| &k.model);
            let unmeasured = heat.as_ref().zip(model).and_then(|(h, m)| {
                let hottest = h.hottest.first()?.celsius;
                notes::unmeasured(setup, m.face_m2, self.board.copper().count(), hottest)
            });
            let results = Results {
                last: more == [false, false],
                power: power.map(Arc::new),
                heat: heat.map(Arc::new),
                assumptions: notes::assumptions(setup, &outer_copper(&self.board, setup), study),
                left_out: self.left_out(setup, study),
                unmeasured,
                squares: squares.iter().sum(),
                seconds: start.elapsed().as_secs_f64(),
            };
            each(&results);
            if results.last {
                return Ok(results);
            }
            if more[0] {
                self.refine_power(setup, aim, power_split, control)?;
            }
            if more[1] {
                self.refine_heat(setup, aim, heat_split, control)?;
            }
        }
    }

    /// Keeps the meshes only when they are right for this setup as well.
    fn drop_what_does_not_fit(&mut self, setup: &Setup, aim: &Aim) {
        if self.setup != setup.shape() || self.halvings != aim.halvings {
            *self = Self {
                copper: std::mem::take(&mut self.copper),
                setup: setup.shape(),
                halvings: aim.halvings,
                board: with_holes(&self.given, setup),
                ..Self::new(&self.given)
            };
        }
    }

    fn power_squares(&self) -> usize {
        self.power.as_ref().map_or(0, |k| k.ready.network.squares())
    }

    fn heat_squares(&self) -> usize {
        self.heat.as_ref().map_or(0, |k| k.model.squares())
    }

    fn left_out(&self, setup: &Setup, study: Study) -> Vec<String> {
        let mut out = notes::left_out(setup, study);
        if study != Study::Power {
            out.extend(self.shape.as_ref().and_then(|s| s.empty.clone()));
        }
        out
    }

    fn refine_power(&mut self, setup: &Setup, aim: &Aim, split: Splits, control: &Control) -> Result<(), Failure> {
        mark(&mut self.splits, split);
        let old = self.power.take();
        self.power = Some(self.mesh_power(setup, aim, old, control)?);
        Ok(())
    }

    fn refine_heat(
        &mut self,
        setup: &Setup,
        aim: &Aim,
        split: Vec<HashSet<Key>>,
        control: &Control,
    ) -> Result<(), Failure> {
        self.heat_splits.resize_with(split.len(), HashSet::new);
        for (marks, keys) in self.heat_splits.iter_mut().zip(split) {
            keys.into_iter().for_each(|k| k.mark(marks));
        }
        let old = self.heat.take();
        self.heat = Some(self.mesh_heat(setup, aim, old, control)?);
        Ok(())
    }

    pub(super) fn mesh_power(
        &mut self,
        setup: &Setup,
        aim: &Aim,
        old: Option<KeptPower>,
        control: &Control,
    ) -> Result<KeptPower, Failure> {
        let sizes = power::SIZES.times(aim.half());
        let network = Network::new(
            &self.board,
            setup,
            &Job::Setup,
            &mut self.copper,
            &self.splits,
            sizes,
            control,
        )?;
        let level = setup.air.ambient_c;
        let ready = Ready::new(network, &Warmth { level, map: None }, old.map(|o| o.ready), control)?;
        Ok(KeptPower {
            ready,
            level: Some(level),
        })
    }

    pub(super) fn mesh_heat(
        &mut self,
        setup: &Setup,
        aim: &Aim,
        old: Option<KeptHeat>,
        control: &Control,
    ) -> Result<KeptHeat, Failure> {
        let Some(shape) = &self.shape else {
            return Err(Failure::NotSolved);
        };
        let model = heat::Model::new(&self.board, setup, shape, &self.heat_splits, aim.half(), control)?;
        let state = model.start(old.as_ref().map(|o| (&o.model, &o.state)));
        Ok(KeptHeat { model, state })
    }
}

/// Adds squares to those that are to be split.
pub(super) fn mark(splits: &mut Splits, more: Splits) {
    for (at, keys) in more {
        let marks = splits.entry(at).or_default();
        keys.into_iter().for_each(|k| k.mark(marks));
    }
}

fn check(setup: &Setup, study: Study) -> Result<(), Failure> {
    let mut problems: Vec<Problem> = setup.mistakes().into_iter().map(Problem::new).collect();
    if study == Study::Heat && setup.parts.iter().all(|p| p.watts == 0.0) {
        problems.push(Problem::new(
            "Nothing gives off heat. Give at least one part a power, then run again.",
        ));
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(Failure::Problems(problems))
    }
}
