//! Solving power and heat in turn until they agree.

use std::collections::HashSet;

use ecad_model::Board;

use super::solver::{KeptPower, Solver};
use super::{Aim, Study};
use crate::control::Control;
use crate::heat::{self, GOAL, Heat, ROUGH, Shape};
use crate::mesh::{Key, Xy};
use crate::power::{self, Power, Ready, Splits, Warmth};
use crate::setup::Setup;
use crate::{Failure, Problem};

/// Current or heat may be this far out of balance, as a share, before an answer is thrown away.
const BALANCE: f64 = 1e-4;
/// Power and heat agree once the loss moves by less than this share, or by less than this share of
/// what the mesh gets wrong anyway.
const AGREED: f64 = 1e-4;
const FAR_BELOW: f64 = 0.01;

/// The answers, each with the squares to split for a better one.
type Agreed = (Option<(Power, Splits)>, Option<(Heat, Vec<HashSet<Key>>)>);

impl Solver {
    /// Solves on the meshes there are, making them first if need be.
    pub(super) fn agree(
        &mut self,
        setup: &Setup,
        study: Study,
        aim: &Aim,
        control: &Control,
    ) -> Result<Agreed, Failure> {
        self.prepare(setup, study, aim, control)?;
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
                kept.warm(&warm);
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
            let agreed = solved.as_ref().is_none_or(|s| {
                let p = &s.power;
                (p.loss - std::mem::replace(&mut loss, p.loss)).abs() <= AGREED.max(FAR_BELOW * p.error) * p.loss
            });
            let last = if agreed { GOAL } else { ROUGH };
            let pins: &[_] = solved.as_ref().map_or(&[], |s| &s.pins);
            kept.model.load_cables(setup, pins)?;
            let cooling = kept.model.solve(setup, copper, &mut kept.state, last, control)?;
            if !agreed {
                continue;
            }
            let doubt = kept
                .model
                .doubt(setup, &shape.stack, copper, &cooling, &kept.state, control)?;
            let (heat, split) = kept.model.results(setup, shape, copper, &cooling, &kept.state, &doubt);
            if heat.imbalance.is_nan() || heat.imbalance > BALANCE {
                return Err(Failure::NotSolved);
            }
            return Ok((solved.map(|s| (s.power, s.split)), Some((heat, split))));
        }
        Err(heat::too_hot())
    }

    /// Makes the mesh for the currents and reads the board for the heat, where they are missing.
    /// Faults in both are told at once, so the user can put them right together.
    fn prepare(&mut self, setup: &Setup, study: Study, aim: &Aim, control: &Control) -> Result<(), Failure> {
        let mut problems: Vec<Problem> = Vec::new();
        if study != Study::Heat && self.power.is_none() {
            match self.mesh_power(setup, aim, None, control) {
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
        if problems.is_empty() {
            Ok(())
        } else {
            Err(Failure::Problems(problems))
        }
    }
}

impl KeptPower {
    /// Takes the resistance of the copper at this temperature, unless it has it already.
    fn warm(&mut self, warm: &Warmth) {
        let level = warm.map.is_none().then_some(warm.level);
        if level.is_none() || self.level != level {
            self.ready.warm(warm);
            self.level = level;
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
    let solved = ready.network.results(board, setup, &ready.x, &amps, warm);
    if solved.power.imbalance.is_nan() || solved.power.imbalance > BALANCE {
        return Err(Failure::NotSolved);
    }
    ready.known = solved.power.loss.abs();
    Ok(solved)
}
