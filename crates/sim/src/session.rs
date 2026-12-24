//! Keeps the mesh and the last answer of a board, so that a small change is answered quickly.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use ecad_model::{Board, NetId};

use crate::control::Control;
use crate::heat::{self, Heat, Shape, State};
use crate::notes;
use crate::power::{self, CopperCache, Job, Model, Power, Ready, Spot, Warmth};
use crate::setup::Setup;
use crate::stack::with_holes;
use crate::tree::{Key, Sizes, Xy};
use crate::{Failure, Problem};

/// Current or heat may be this far out of balance, as a share, before an answer is thrown away.
const BALANCE: f64 = 1e-4;
/// Power and heat agree once the loss moves by less than this share, or by less than this share of
/// what the mesh gets wrong anyway.
const AGREED: f64 = 1e-4;
const FAR_BELOW: f64 = 0.01;

/// When an answer is good enough.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    /// Estimated error of the voltage drops and temperature rises, as a share of them.
    pub error: f64,
    /// Stops refining once a mesh would pass this, whatever the error. Power and heat each have
    /// their own.
    pub squares: usize,
    /// Divides every square of the first mesh by two this many times. For checking the mesh itself.
    pub halvings: u32,
}

impl Default for Aim {
    fn default() -> Self {
        Self {
            error: 0.01,
            squares: 3_000_000,
            halvings: 0,
        }
    }
}

impl Aim {
    fn half(&self) -> f64 {
        0.5f64.powi(self.halvings as i32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Study {
    Power,
    /// From the powers of parts alone.
    Heat,
    /// Power and heat, repeated until they agree.
    Both,
}

/// One answer. Better ones follow until `last`.
#[derive(Clone, Debug)]
pub struct Results {
    pub last: bool,
    pub power: Option<Arc<Power>>,
    pub heat: Option<Arc<Heat>>,
    /// What was taken for granted, in words.
    pub assumptions: Vec<String>,
    /// What was not looked at, in words.
    pub left_out: Vec<String>,
    /// Squares in the mesh, on every layer.
    pub squares: usize,
    pub seconds: f64,
}

type Splits = HashMap<(NetId, usize), HashSet<Key>>;

/// The answers, each with the squares to split for a better one.
type Agreed = (Option<(Power, Splits)>, Option<(Heat, Vec<HashSet<Key>>)>);

struct KeptPower {
    ready: Ready,
    /// The even temperature its matrix is for. `None` when it followed a map.
    level: Option<f64>,
}

struct KeptHeat {
    model: heat::Model,
    state: State,
}

/// Answers questions about one snapshot of a board.
pub struct Solver {
    /// As it was given, and with the holes the setup asks for.
    given: Board,
    board: Board,
    copper: CopperCache,
    /// What the kept meshes are for.
    setup: Setup,
    halvings: u32,
    power: Option<KeptPower>,
    splits: Splits,
    shape: Option<Shape>,
    heat: Option<KeptHeat>,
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
        let mut problems: Vec<Problem> = setup.mistakes().into_iter().map(Problem::new).collect();
        if study == Study::Heat && setup.parts.iter().all(|p| p.watts == 0.0) {
            problems.push(Problem::new(
                "Nothing gives off heat. Give at least one part a power, then run again.",
            ));
        }
        if !problems.is_empty() {
            return Err(Failure::Problems(problems));
        }
        if self.setup != setup.shape() || self.halvings != aim.halvings {
            *self = Self {
                copper: std::mem::take(&mut self.copper),
                setup: setup.shape(),
                halvings: aim.halvings,
                board: with_holes(&self.given, setup),
                ..Self::new(&self.given)
            };
        }
        let mut before = [[f64::MAX; 2]; 2];
        loop {
            let (power, heat) = self.agree(setup, study, aim, control)?;
            let (power, power_split) = power.unzip();
            let (heat, heat_split) = heat.unzip();
            let (power_split, heat_split) = (power_split.unwrap_or_default(), heat_split.unwrap_or_default());
            control.now("Reading the results")?;
            let of_power = self.power.as_ref().filter(|_| power.is_some());
            let of_heat = self.heat.as_ref().filter(|_| heat.is_some());
            let squares = [
                of_power.map_or(0, |k| k.ready.model.squares()),
                of_heat.map_or(0, |k| k.model.squares()),
            ];
            let errors = [
                power.as_ref().map_or(0.0, |p| p.error),
                heat.as_ref().map_or(0.0, |h| h.error),
            ];
            let split = [!power_split.is_empty(), heat_split.iter().any(|s| !s.is_empty())];
            // Stops once two rounds of splitting take less than three tenths off the error.
            let more = [0, 1].map(|i| {
                errors[i] > aim.error && split[i] && errors[i] <= 0.7 * before[0][i] && squares[i] * 2 <= aim.squares
            });
            let last = !(more[0] || more[1]);
            before = [before[1], errors];
            let mut left_out = notes::left_out(setup, study);
            left_out.extend(
                self.shape
                    .as_ref()
                    .filter(|_| study != Study::Power)
                    .and_then(|s| s.empty.clone()),
            );
            let results = Results {
                last,
                power: power.map(Arc::new),
                heat: heat.map(Arc::new),
                assumptions: notes::assumptions(setup, study),
                left_out,
                squares: squares.iter().sum(),
                seconds: start.elapsed().as_secs_f64(),
            };
            each(&results);
            if last {
                return Ok(results);
            }
            if more[0] {
                for (at, keys) in power_split {
                    let marks = self.splits.entry(at).or_default();
                    keys.into_iter().for_each(|k| k.mark(marks));
                }
                let old = self.power.take();
                self.power = Some(self.mesh_power(setup, power::SIZES.times(aim.half()), old, control)?);
            }
            if more[1] {
                self.heat_splits.resize_with(heat_split.len(), HashSet::new);
                for (marks, keys) in self.heat_splits.iter_mut().zip(heat_split) {
                    keys.into_iter().for_each(|k| k.mark(marks));
                }
                let old = self.heat.take();
                self.heat = Some(self.mesh_heat(setup, aim, old, control)?);
            }
        }
    }

    fn mesh_power(
        &mut self,
        setup: &Setup,
        sizes: Sizes,
        old: Option<KeptPower>,
        control: &Control,
    ) -> Result<KeptPower, Failure> {
        let model = Model::new(
            &self.board,
            setup,
            &Job::Setup,
            &mut self.copper,
            &self.splits,
            sizes,
            control,
        )?;
        let level = setup.air.ambient_c;
        let ready = Ready::new(model, &Warmth { level, map: None }, old.map(|o| o.ready), control)?;
        Ok(KeptPower {
            ready,
            level: Some(level),
        })
    }

    fn mesh_heat(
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

    /// Solves on the meshes there are, power and heat in turn until they agree.
    fn agree(&mut self, setup: &Setup, study: Study, aim: &Aim, control: &Control) -> Result<Agreed, Failure> {
        // Faults in both are told at once, so the user can put them right together.
        let mut problems = Vec::new();
        if study != Study::Heat && self.power.is_none() {
            match self.mesh_power(setup, power::SIZES.times(aim.half()), None, control) {
                Ok(k) => self.power = Some(k),
                Err(Failure::Problems(p)) => problems.extend(p),
                Err(e) => return Err(e),
            }
        }
        if study != Study::Power && self.shape.is_none() {
            match Shape::new(&self.board, setup, control) {
                Ok(s) => self.shape = Some(s),
                Err(Failure::Problems(p)) => {
                    let new: Vec<Problem> = p.into_iter().filter(|p| !problems.contains(p)).collect();
                    problems.extend(new);
                }
                Err(e) => return Err(e),
            }
        }
        if !problems.is_empty() {
            return Err(Failure::Problems(problems));
        }
        let ambient = setup.air.ambient_c;
        let mut loss = f64::MAX;
        // Resistance that rises with heat multiplies the loss by a fixed share each turn. Past a
        // share of one there is no answer, and the loss grows until the heat gives up first.
        for _ in 0..100 {
            let mut solved = None;
            if let Some(kept) = self.power.as_mut().filter(|_| study != Study::Heat) {
                let side = self.heat.as_ref().filter(|_| study == Study::Both);
                let map = |layer: usize, at: Xy| ambient + side.map_or(0.0, |h| h.model.rise_at(&h.state, layer, at));
                let warm = Warmth {
                    level: ambient,
                    map: side.is_some().then_some(&map),
                };
                let level = side.is_none().then_some(ambient);
                if level.is_none() || kept.level != level {
                    kept.ready.warm(&warm);
                    kept.level = level;
                }
                solved = Some(answer(&self.board, setup, &mut kept.ready, &warm, control)?);
            }
            if study == Study::Power {
                return Ok((solved.map(|s| (s.power, s.split)), None));
            }
            let copper: &[_] = solved.as_ref().map_or(&[], |s| &s.heat);
            if self.heat.is_none() {
                self.heat = Some(self.mesh_heat(setup, aim, None, control)?);
            }
            let (Some(kept), Some(shape)) = (&mut self.heat, &self.shape) else {
                return Err(Failure::NotSolved);
            };
            let cooling = kept.model.solve(setup, copper, &mut kept.state, control)?;
            if let Some(p) = solved.as_ref().map(|s| &s.power)
                && (p.loss - loss).abs() > AGREED.max(FAR_BELOW * p.error) * p.loss
            {
                loss = p.loss;
                continue;
            }
            let (heat, split) = kept.model.results(setup, shape, copper, &cooling, &kept.state);
            if heat.imbalance.is_nan() || heat.imbalance > BALANCE {
                return Err(Failure::NotSolved);
            }
            return Ok((solved.map(|s| (s.power, s.split)), Some((heat, split))));
        }
        Err(heat::too_hot())
    }

    /// Ohms from one spot of a net to another, with everything else on the board left open.
    pub fn resistance(
        &mut self,
        setup: &Setup,
        a: &Spot,
        b: &Spot,
        aim: &Aim,
        control: &Control,
    ) -> Result<Resistance, Failure> {
        let setup = Setup {
            sources: vec![],
            loads: vec![],
            necks: vec![],
            ..setup.clone()
        };
        let warm = Warmth {
            level: setup.air.ambient_c,
            map: None,
        };
        let job = Job::Between(a, b);
        let mut splits = HashMap::new();
        let mut old = None;
        let mut before = [f64::MAX; 2];
        loop {
            let sizes = power::SIZES.times(aim.half());
            let model = Model::new(&self.board, &setup, &job, &mut self.copper, &splits, sizes, control)?;
            let mut ready = Ready::new(model, &warm, old.take(), control)?;
            ready.solve_one(control)?;
            let solved = ready.model.results(&self.board, &setup, &ready.x, &[1.0], &warm);
            let ohms = -solved.power.loads[0].volts;
            ready.known = ohms;
            let squares = ready.model.squares();
            let error = solved.power.error;
            let stuck = solved.split.is_empty() || error > 0.7 * before[0];
            before = [before[1], error];
            if error <= aim.error || squares * 2 > aim.squares || stuck {
                return Ok(Resistance { ohms, error, squares });
            }
            for (at, keys) in solved.split {
                let marks: &mut HashSet<Key> = splits.entry(at).or_default();
                keys.into_iter().for_each(|k| k.mark(marks));
            }
            old = Some(ready);
        }
    }
}

/// Solves the currents once and checks that they add up.
fn answer(
    board: &Board,
    setup: &Setup,
    ready: &mut Ready,
    warm: &Warmth,
    control: &Control,
) -> Result<power::Solved, Failure> {
    let amps = ready.solve(setup, control)?;
    let solved = ready.model.results(board, setup, &ready.x, &amps, warm);
    if solved.power.imbalance.is_nan() || solved.power.imbalance > BALANCE {
        return Err(Failure::NotSolved);
    }
    ready.known = solved.power.loss.abs();
    Ok(solved)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resistance {
    pub ohms: f64,
    /// Estimated error, as a share.
    pub error: f64,
    pub squares: usize,
}
