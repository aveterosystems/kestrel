//! A first idea of where everything goes: all bodies move at once, pulled together by wires and pushed apart by an
//! electric field that gets stronger. This is the method of Cypress (N. Zhang et al., "Cypress: VLSI-inspired PCB
//! placement with GPU acceleration", ISPD 2025), which builds on ePlace, RePlAce and DREAMPlace.
//!
//! Bodies turn as in its algorithm 2, between steps. With so few of them each simply takes the best of its four
//! turns, instead of learning how likely each is.
//!
//! - `forces`: what pulls each body
//! - `pull`: how wires and crossings grow, for any pins
//! - `density`: the field
//! - `still`: where nothing can go
//! - `descent`: how far each step goes

mod density;
mod descent;
mod forces;
mod pull;
mod still;

use ecad_model::{Nm, Point, Rect};

use crate::scene::{Body, Scene, Spot, area, half_round};
use crate::search::dice::Dice;
use density::{COUNT, Charge, Field};
use descent::Descent;
use pull::Place;
use still::still;

/// How it goes about it. Each try has its own.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Settings {
    /// What a crossing counts, in millimetres of wire.
    pub crossing: f64,
    /// How much larger bodies are at least than they are, in millimetres on each side: the halo of A. Agnesina et al.,
    /// "AutoDMP", ISPD 2023.
    pub halo: f64,
}

const STEPS: usize = 400;
/// How much stronger the field gets at each step, the usual figure of ePlace.
const STRONGER: f64 = 1.05;

struct Global<'a> {
    scene: &'a Scene,
    settings: Settings,
    spots: Vec<Spot>,
    /// Millimetres to a square of the field.
    square: Place,
    fields: [Field; 2],
    /// The middles of the movable bodies, then those of the fillers of each side.
    at: Vec<Place>,
    /// Bodies that take up the room that is to stay free, so that the others do not spread over it (ePlace, section
    /// 3.2): their side and size.
    fillers: Vec<(usize, f64)>,
}

pub(crate) fn global(
    scene: &Scene,
    settings: Settings,
    dice: &mut Dice,
    mut goes_on: impl FnMut() -> bool,
) -> Vec<Spot> {
    let mut global = Global::new(scene, settings, dice);
    let mut strength = 0.0;
    let mut descent = Descent::from(&global.at);
    let short = global.square[0].min(global.square[1]);
    for step in 0..STEPS {
        if step % 20 == 0 {
            global.settle_turns();
            if !goes_on() || step > 60 && global.too_much() < 0.07 {
                break;
            }
        }
        global.at.clone_from(&descent.ahead);
        let (pull, field) = (global.pull(), global.field());
        if step == 0 {
            strength = 0.1 * total(&pull[..scene.movable.len()]) / total(&field[..scene.movable.len()]).max(1e-9);
        }
        let push = (0..pull.len())
            .map(|n| global.eased(n, strength, pull[n], field[n]))
            .collect();
        global.at = descent.step(push, short, |at| global.within(at));
        strength *= STRONGER;
    }
    global.spots()
}

fn total(slopes: &[Place]) -> f64 {
    slopes.iter().flatten().map(|v| v.abs()).sum()
}

const NM: f64 = 1e-6;

/// The box round a body on both sides, and its middle.
fn round(body: &Body, turn: u8) -> (Rect, Place) {
    let pose = &body.poses[turn as usize];
    let r = pose.whole[0].union(pose.whole[1]);
    (
        r,
        [
            (r.min.x + r.max.x) as f64 / 2.0 * NM,
            (r.min.y + r.max.y) as f64 / 2.0 * NM,
        ],
    )
}

impl<'a> Global<'a> {
    fn new(scene: &'a Scene, settings: Settings, dice: &mut Dice) -> Self {
        let bounds = scene.ground.bounds;
        let size = bounds.max - bounds.min;
        let square = [size.x as f64 * NM / COUNT as f64, size.y as f64 * NM / COUNT as f64];
        let mut spots = scene.starts();
        for &b in &scene.movable {
            spots[b].turn = dice.below(scene.bodies[b].poses.len()) as u8;
        }
        // All in the middle, or a little beside it: the paper searches for the best place to start from too.
        let start = [dice.between(0.35, 0.65), dice.between(0.35, 0.65)];
        let mut place = |spread: f64| {
            [0, 1].map(|axis| (start[axis] + dice.between(-spread, spread)) * square[axis] * COUNT as f64)
        };
        let mut at: Vec<Place> = scene.movable.iter().map(|_| place(0.03)).collect();
        let still = [0, 1].map(|side| still(scene, &spots, side));
        let mut fillers = Vec::new();
        for (side, still) in still.iter().enumerate() {
            let free: f64 = still.iter().map(|taken| (1.0 - taken).max(0.0)).sum::<f64>() * square[0] * square[1];
            let boxes = scene
                .movable
                .iter()
                .map(|&b| area(&scene.bodies[b].poses[0].whole[side]).max(0.0) * NM * NM);
            let sizes: Vec<f64> = boxes.filter(|&a| a > 0.0).collect();
            let mean = (sizes.iter().sum::<f64>() / sizes.len().max(1) as f64).max(free / 400.0);
            let spare = (free - sizes.iter().sum::<f64>()).max(0.0);
            fillers.extend((0..(spare / mean) as usize).map(|_| (side, mean.sqrt())));
        }
        at.extend(fillers.iter().map(|_| place(0.35)));
        Self {
            scene,
            settings,
            spots,
            square,
            fields: still.map(Field::new),
            at,
            fillers,
        }
    }

    fn within(&self, at: Place) -> Place {
        [0, 1].map(|axis| at[axis].clamp(0.0, self.square[axis] * COUNT as f64))
    }

    fn charge(&self, at: Place, size: Place) -> Charge {
        Charge {
            at: [at[0] / self.square[0], at[1] / self.square[1]],
            size: [size[0] / self.square[0], size[1] / self.square[1]],
        }
    }

    /// The charge of a movable body or a filler on a side, if it is there.
    fn charge_of(&self, n: usize, side: usize) -> Option<Charge> {
        let Some(&b) = self.scene.movable.get(n) else {
            let (own, size) = self.fillers[n - self.scene.movable.len()];
            return (own == side).then(|| self.charge(self.at[n], [size; 2]));
        };
        let (body, turn) = (&self.scene.bodies[b], self.spots[b].turn);
        let own = body.poses[turn as usize].whole[side];
        if own.is_empty() {
            return None;
        }
        let middle = round(body, turn).1;
        let off = |low: Nm, high: Nm, axis: usize| (low + high) as f64 / 2.0 * NM - middle[axis];
        let halo = self.settings.halo.max(self.scene.channels.beside(b) * NM);
        let size = |low: Nm, high: Nm| (high - low) as f64 * NM + 2.0 * halo;
        let at = [
            self.at[n][0] + off(own.min.x, own.max.x, 0),
            self.at[n][1] + off(own.min.y, own.max.y, 1),
        ];
        Some(self.charge(at, [size(own.min.x, own.max.x), size(own.min.y, own.max.y)]))
    }

    /// The push of the field on each, away from where there is too much.
    fn field(&mut self) -> Vec<Place> {
        let mut push = vec![[0.0; 2]; self.at.len()];
        for side in 0..2 {
            let charges: Vec<(usize, Charge)> = (0..self.at.len())
                .filter_map(|n| Some((n, self.charge_of(n, side)?)))
                .collect();
            if !charges.iter().any(|&(n, _)| n < self.scene.movable.len()) {
                continue;
            }
            let all: Vec<Charge> = charges.iter().map(|c| c.1).collect();
            self.fields[side].charge(&all);
            for (n, charge) in charges {
                let by = self.fields[side].push(&charge);
                push[n][0] -= by[0];
                push[n][1] -= by[1];
            }
        }
        push
    }

    /// The share of the bodies that has no room where it is.
    fn too_much(&self) -> f64 {
        let own = |side: usize| (0..self.scene.movable.len()).filter_map(move |n| self.charge_of(n, side));
        let area: f64 = (0..2).flat_map(own).map(|c| c.size[0] * c.size[1]).sum();
        let over: f64 = (0..2).map(|side| self.fields[side].too_much(own(side))).sum();
        over / area.max(1e-9)
    }

    /// The slope for one, by how fast it changes there: more pins and more area make a body slower. These are the
    /// preconditioners of ePlace, equation 34, as DREAMPlace 3.0 has them (J. Gu et al., ICCAD 2020).
    fn eased(&self, n: usize, strength: f64, pull: Place, field: Place) -> Place {
        let (pins, area) = match self.scene.movable.get(n) {
            Some(&b) => (self.scene.wires_of[b].len() as f64, self.scene.bodies[b].area * NM * NM),
            None => (0.0, self.fillers[n - self.scene.movable.len()].1.powi(2)),
        };
        let slow = (pins + strength * area / (self.square[0] * self.square[1])).max(1.0);
        [0, 1].map(|axis| (pull[axis] + strength * field[axis]) / slow)
    }

    /// Turns each body the way that makes its wires the shortest.
    fn settle_turns(&mut self) {
        let mut spots = self.spots();
        for &b in &self.scene.movable {
            let middle = crate::scene::middle(&self.scene.around(b, spots[b]));
            let best = (0..self.scene.bodies[b].poses.len() as u8).map(|turn| {
                let own = round(&self.scene.bodies[b], turn).0;
                spots[b] = Spot {
                    at: middle - crate::scene::middle(&own),
                    turn,
                };
                let wire = |&w: &u32| {
                    half_round(
                        self.scene.wires[w as usize]
                            .pins
                            .iter()
                            .map(|&pin| self.scene.pin(pin, &spots)),
                    )
                };
                let wants = self.scene.wants_of[b].iter().map(|&w| &self.scene.wants[w as usize]);
                let wants = wants
                    .map(|want| want.weight * want.off(self.scene, &spots) / NM)
                    .sum::<f64>();
                (self.scene.wires_of[b].iter().map(wire).sum::<f64>() + wants, spots[b])
            });
            if let Some((_, spot)) = best.min_by(|a, b| a.0.total_cmp(&b.0)) {
                spots[b] = spot;
                self.spots[b].turn = spot.turn;
            }
        }
    }

    fn spots(&self) -> Vec<Spot> {
        let mut spots = self.spots.clone();
        for (&b, at) in self.scene.movable.iter().zip(&self.at) {
            let middle = round(&self.scene.bodies[b], spots[b].turn).1;
            let place = |axis: usize| ((at[axis] - middle[axis]) / NM) as Nm;
            spots[b].at = self.scene.ground.bounds.min + Point::new(place(0), place(1));
        }
        spots
    }
}
