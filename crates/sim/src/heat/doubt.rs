//! How far each temperature may be off, because nobody knows a finished board exactly.
//!
//! One more solve tells what weaker cooling does to every place. In a steady board, all conduction and all cooling
//! halved doubles every rise, so that solve also tells what worse conduction does. How much of that is copper,
//! laminate or plating follows from where the heat meets resistance.

use super::model::{CABLE, Model};
use super::solving::{Cooling, State};
use super::warm_air::Over;
use crate::Failure;
use crate::control::Control;
use crate::equations;
use crate::power::Lost;
use crate::setup::Setup;
use crate::stack::{CopperLayer, Stack};

/// Copper against the figure in the stackup. IPC-4562 lets foil be this much thinner than its name.
const COPPER: f64 = 0.1;
/// FR-4 along the board. The four that were measured, in docs/SIMULATION.md, reach from 0.49 to 1.06 W/mK.
const LAMINATE: f64 = 0.3;
/// Copper in holes. IPC-6012 asks for 20 µm on average in class 2 and 25 in class 3.
const PLATING: f64 = 0.2;
/// Rooms are seldom still. The air itself is within 3 % at the warm part of the boards it was fitted to (`warm_air`).
const AIR: f64 = 0.2;
/// Solder mask is taken to shine like lacquer and oil paint, 0.80 to 0.96 (Lienhard, A Heat Transfer Textbook,
/// table 10.1).
const RADIATION: f64 = 0.05;
/// The heat a cable takes and what its current gives back, when its size is a guess: one size up or down moves both by
/// about a third (`wire.rs`). A cable whose size is known has the doubt of the air, which is twice what is due: the air
/// counts by its root, and the formula for a wire is 20 % off as a root of mean squares on 63 cylinders (Jaffer, Natural
/// convection heat transfer from an isothermal plate and cylinder, table 4).
const GUESSED: f64 = 0.35;
/// How heat gets from a part into the board and the air. The usual error on the parts in docs/SIMULATION.md from before
/// their bodies were worked out, so this one is measured and not derived. It is kept, as some are still further off.
const PART: f64 = 0.2;
/// The doubts add up as squares, and twice their root is the usual range to state (JCGM 100, the guide to the
/// uncertainty of measurements). Once their root held only half of the measured cases in docs/SIMULATION.md.
pub(super) const COVER: f64 = 2.0;

/// For cooling, cables of a guessed size, laminate, plating, copper and the part itself, in that order.
pub(super) type Shares = [f64; 6];

pub(crate) struct Doubt {
    /// Kelvin that every value would rise by without a share of the cooling, for each unit of that share.
    warmer: Vec<f64>,
    /// Kelvin by which every value may be off for cables of a guessed size. Empty without any.
    guessed: Vec<f64>,
    /// How much faster than the rise the cooling grows.
    steeper: f64,
    /// Shares by which the cooling, the copper, the laminate and the plating may be off.
    cooling: f64,
    copper: f64,
    /// The same for the heat that the copper makes.
    making: f64,
    laminate: f64,
    plating: f64,
    /// The share of the heat that the copper itself makes.
    lost: f64,
}

impl Doubt {
    /// Kelvin that a place at `rise` may be off for each thing that is not known. The solve for weaker cooling moved it
    /// by `warmer`, and that for other cables by `guessed`. Those of the whole board come first and that of the part last.
    fn kelvin(&self, rise: f64, warmer: f64, guessed: f64) -> Shares {
        let conduct = rise - (1.0 + self.steeper) * warmer;
        // Thin copper spreads less and makes more heat.
        let copper = conduct * self.copper + rise * self.making / (1.0 + self.steeper);
        [
            warmer * self.cooling,
            guessed,
            conduct * self.laminate,
            conduct * self.plating,
            copper,
            rise * (1.0 - self.lost) * PART,
        ]
    }

    /// The shares of its rise by which the mean of some values may be off, each with its weight. Zero for a place no
    /// warmer than the room.
    pub(super) fn shares(&self, rise: &[f64], values: &[(u32, f64)]) -> Shares {
        let mean = |of: &[f64]| values.iter().map(|&(i, w)| w * of[i as usize]).sum::<f64>();
        let own = mean(rise);
        if own > 0.0 {
            let guessed = if self.guessed.is_empty() {
                0.0
            } else {
                mean(&self.guessed)
            };
            self.kelvin(own, mean(&self.warmer), guessed).map(|v| v / own)
        } else {
            [0.0; 6]
        }
    }

    /// The same for a single value.
    pub(super) fn shares_at(&self, value: usize, rise: f64) -> Shares {
        if rise > 0.0 {
            let guessed = self.guessed.get(value).copied().unwrap_or(0.0);
            self.kelvin(rise, self.warmer[value], guessed).map(|v| v / rise)
        } else {
            [0.0; 6]
        }
    }
}

impl Model {
    pub(crate) fn doubt(
        &self,
        setup: &Setup,
        stack: &Stack,
        copper: &[Lost],
        cooling: &[Cooling],
        state: &State,
        control: &Control,
    ) -> Result<Doubt, Failure> {
        let given = self.push(setup, copper);
        let over = self.warm_air(setup, &state.rise, control)?;
        let (mut matrix, more) = self.with_cooling(setup, cooling, &over, &state.rise, &given);
        let mut push = vec![0.0; self.size];
        let mut other_cables = vec![0.0; self.size];
        for (f, c) in self.faces.iter().zip(cooling) {
            let value = f.value as usize;
            let rise = state.rise[value];
            if f.way == CABLE {
                // What a cable's own current gives back counts as heat that is put in there.
                push[value] += c.each * rise;
                if self.is_guessed(f, setup) {
                    other_cables[value] += GUESSED * (c.each * rise + c.back);
                }
                continue;
            }
            push[value] += c.watts(rise);
            // The air over a place warms and cools with it.
            if rise > 0.0 {
                matrix.add_diagonal(value, -(c.back / rise).min(c.each));
            }
        }
        let out: f64 = push.iter().sum();
        let back: f64 = cooling.iter().map(|c| c.back).sum();
        let answer = |push: &[f64]| -> Result<Vec<f64>, Failure> {
            // Good enough for a range, and quick.
            const GOAL: f64 = 0.02;
            let mut moved = state.rise.clone();
            if let Some(grid) = &state.grid {
                equations::solve(&matrix, grid, push, &mut moved, GOAL, 0.0, control)?;
            }
            Ok(moved)
        };
        let any_guess = other_cables.iter().any(|&v| v > 0.0);
        let radiated = self.radiated_share(setup, cooling, &over, state);
        let air = if setup.air.film.is_some() { 0.0 } else { AIR };
        let thin: Vec<f64> = stack.copper.iter().map(off).collect();
        let (copper_share, laminate, plating) = self.resisting(state, &thin);
        Ok(Doubt {
            warmer: answer(&push)?,
            guessed: if any_guess { answer(&other_cables)? } else { vec![] },
            steeper: (more.iter().sum::<f64>() - given.iter().sum::<f64>() - back) / out,
            cooling: ((1.0 - radiated) * air).hypot(radiated * RADIATION),
            copper: copper_share,
            making: copper.iter().map(|c| c.2 * thin[c.0]).sum::<f64>() / out,
            laminate: laminate * LAMINATE,
            plating: plating * PLATING,
            lost: copper.iter().map(|c| c.2).sum::<f64>() / out,
        })
    }

    fn radiated_share(&self, setup: &Setup, cooling: &[Cooling], over: &Over, state: &State) -> f64 {
        let mut dark = setup.clone();
        dark.air.emissivity = 0.0;
        let sum = |cooling: &[Cooling]| -> f64 {
            let faces = self.faces.iter().zip(cooling);
            faces.map(|(f, c)| c.watts(state.rise[f.value as usize])).sum()
        };
        1.0 - sum(&self.cooling(&dark, &state.rise, over)) / sum(cooling)
    }

    /// The shares of laminate and plating in what the heat has to overcome inside the board, after that of the
    /// copper times what each layer may be off by.
    fn resisting(&self, state: &State, thin: &[f64]) -> (f64, f64, f64) {
        let laminate = self.board.1..self.extras;
        // The insides of parts and the ends of cables come last, and what they resist is not the board's.
        let insides = self.parts.iter().filter_map(|p| p.inside.as_ref());
        let parts = insides.map(|i| i.value).chain(self.leads.iter().map(|l| l.value));
        let parts = parts.min().unwrap_or(self.size);
        let mut sums = [0.0; 3];
        let mut off = 0.0;
        for i in 0..parts {
            for (j, k) in self.base.row(i).filter(|&(j, _)| (j as usize) < i) {
                let j = j as usize;
                let what = if laminate.contains(&i) || laminate.contains(&j) {
                    1
                } else if i >= self.extras && j >= self.extras {
                    2
                } else {
                    0
                };
                let resisted = -k * (state.rise[i] - state.rise[j]).powi(2);
                sums[what] += resisted;
                if what == 0 {
                    let layer = self.copper.iter().rposition(|(_, first)| *first <= j);
                    off += resisted * layer.map_or(COPPER, |l| thin[l]);
                }
            }
        }
        let all: f64 = sums.iter().sum();
        let share = |s: f64| if all > 0.0 { (s / all).clamp(0.0, 1.0) } else { 0.0 };
        (share(off), share(sums[1]), share(sums[2]))
    }
}

/// The share by which the copper of a layer may be off. The plating that may lie on top of it can be anything from none
/// to all of it, each as likely, and so its square is a third of the whole one's on average (JCGM 100, 4.3.7).
fn off(layer: &CopperLayer) -> f64 {
    COPPER.hypot(layer.more / layer.thickness / 3f64.sqrt())
}

#[cfg(test)]
mod tests {
    use ecad_model::{LayerId, PadShape, Point};

    use super::*;
    use crate::heat::{GOAL, Shape};
    use crate::setup::{Cable, PartHeat};
    use crate::small_boards::*;

    /// A hot part on one side of a board, joined to a plane on the other, with all that conducts and all that
    /// cools changed by a share. Gives the rise under the part, and the doubt behind it.
    fn warm(copper_by: f64, laminate_by: f64, cooling_by: f64, cables: &[Cable]) -> (f64, f64, f64, Doubt) {
        let mut b = board(2, 35.0, 1.5);
        edge(&mut b, slab(0.0, 0.0, 60.0, 40.0));
        copper(&mut b, A, F, vec![slab(5.0, 5.0, 25.0, 25.0)]);
        copper(&mut b, A, LayerId(1), vec![slab(0.0, 0.0, 60.0, 40.0)]);
        via(&mut b, A, Point::mm(15.0, 15.0), 0.6, 0.3);
        let pad = smd("1", Point::mm(15.0, 15.0), PadShape::Rect, 3.0, 3.0, A, F);
        add(&mut b, part("X", Point::ZERO, vec![pad]));
        let mut s = Setup {
            parts: vec![PartHeat {
                part: "X".into(),
                watts: 1.0,
                ..Default::default()
            }],
            cables: cables.to_vec(),
            ..Default::default()
        };
        s.air.film = Some([10.0 * cooling_by; 2]);
        s.air.emissivity = 0.0;
        for l in ["F.Cu", "B.Cu"] {
            s.copper.thickness_um.insert(l.into(), 35.0 * copper_by);
        }
        s.copper.plating_um *= copper_by;
        s.laminate.along *= laminate_by;
        s.laminate.through *= laminate_by;
        let control = Control::default();
        let shape = Shape::new(&b, &s, &control).unwrap();
        let mut model = Model::new(&b, &s, &shape, &[], 1.0, &control).unwrap();
        model.load_cables(&s, &[]).unwrap();
        let mut state = model.start(None);
        let cooling = model.solve(&s, &[], &mut state, GOAL, &control).unwrap();
        let doubt = model.doubt(&s, &shape.stack, &[], &cooling, &state, &control).unwrap();
        let mean = |of: &[f64]| model.parts[0].under.iter().map(|&(i, w)| w * of[i as usize]).sum();
        let (rise, warmer): (f64, f64) = (mean(&state.rise), mean(&doubt.warmer));
        (rise, warmer, rise - warmer, doubt)
    }

    /// What one solve says of a small change is what a solve with that change gives.
    #[test]
    fn one_solve_tells_what_a_change_does() {
        let (rise, warmer, conduct, doubt) = warm(1.0, 1.0, 1.0, &[]);
        let grown = |by: (f64, f64, f64)| (warm(by.0, by.1, by.2, &[]).0 - rise) / 0.05;
        // The films also stand in for the way from the middle of the laminate to its face.
        let close = |got: f64, want: f64| assert!((got / want - 1.0).abs() < 0.1, "{got}, not {want}");
        close(warmer, grown((1.0, 1.0, 1.0 / 1.05)));
        close(conduct, grown((1.0 / 1.05, 1.0 / 1.05, 1.0)));
        // Which of the two it is that conducts worse is only an estimate.
        let laminate = conduct * doubt.laminate / LAMINATE;
        let real = grown((1.0, 1.0 / 1.05, 1.0));
        assert!((laminate / real - 1.0).abs() < 0.3, "{laminate}, not {real}");
    }

    /// Copper that may have plating on top makes the range wider, by what the board itself resists.
    #[test]
    fn copper_that_may_be_thicker_is_less_sure() {
        let layer = |um: f64, more: f64| CopperLayer {
            id: F,
            name: "F.Cu".into(),
            thickness: um * 1e-6,
            more: more * 1e-6,
            depth: 0.0,
        };
        assert_eq!(off(&layer(35.0, 0.0)), COPPER);
        // The mean square of 0 to 20 µm in even steps, over 35 µm.
        let square = (0..=2000).map(|i| (f64::from(i) * 0.01 / 35.0).powi(2)).sum::<f64>() / 2001.0;
        assert!((off(&layer(35.0, 20.0)) - (COPPER * COPPER + square).sqrt()).abs() < 1e-3);
        assert!(off(&layer(70.0, 20.0)) < off(&layer(35.0, 20.0)));
    }

    /// The same with a cable that takes most of the heat, and that its own current keeps warm.
    #[test]
    fn a_warm_cable_leaves_the_doubt_of_the_board_as_it_is() {
        let cable = Cable {
            part: "X".into(),
            mm2: 10.0,
            amps: Some(30.0),
            ..Default::default()
        };
        let warm = |by: f64| warm(by, by, 1.0, std::slice::from_ref(&cable));
        let (rise, _, conduct, doubt) = warm(1.0);
        assert!(doubt.steeper.abs() < 1e-3, "{}", doubt.steeper);
        let grown = (warm(1.0 / 1.05).0 - rise) / 0.05;
        assert!((conduct / grown - 1.0).abs() < 0.1, "{conduct}, not {grown}");
    }
}
