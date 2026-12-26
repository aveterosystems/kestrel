//! A first idea of where everything goes: all bodies move at once, pulled together by wires and pushed apart by an
//! electric field that gets stronger. This is the method of Cypress (N. Zhang et al., "Cypress: VLSI-inspired PCB
//! placement with GPU acceleration", ISPD 2025), which builds on ePlace, RePlAce and DREAMPlace.
//!
//! Bodies turn as in its algorithm 2, between steps. With so few of them each simply takes the best of its four
//! turns, instead of learning how likely each is.
//!
//! - `pull`: wires and crossings
//! - `density`: the field

mod density;
mod pull;

use ecad_model::{Nm, Point, Rect};

use crate::anneal::Line;
use crate::dice::Dice;
use crate::scene::{Body, Kind, PinAt, Scene, Spot, area, half_round};
use density::{COUNT, Charge, Field};
use pull::Place;

/// How it goes about it. Each try has its own.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Settings {
    /// What a crossing counts, in millimetres of wire.
    pub crossing: f64,
    /// How much larger bodies are than they are, in millimetres on each side: the halo of A. Agnesina et al.,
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
    let (mut last, mut last_push) = (global.at.clone(), Vec::new());
    let (mut ahead, mut momentum) = (global.at.clone(), 1.0f64);
    for step in 0..STEPS {
        if step % 20 == 0 {
            global.settle_turns();
            if !goes_on() || step > 60 && global.too_much() < 0.07 {
                break;
            }
        }
        let before = std::mem::replace(&mut global.at, ahead.clone());
        let pull = global.pull();
        let field = global.field();
        if step == 0 {
            let sum = |list: &[Place]| {
                list.iter()
                    .take(scene.movable.len())
                    .flatten()
                    .map(|v| v.abs())
                    .sum::<f64>()
            };
            strength = 0.1 * sum(&pull) / sum(&field).max(1e-9);
        }
        let push: Vec<Place> = (0..ahead.len())
            .map(|n| global.eased(n, strength, pull[n], field[n]))
            .collect();
        // Nesterov's method with the step of ePlace, algorithm 2: as far as the slope changed over the last step.
        let length = if last_push.is_empty() {
            let steepest = push.iter().flatten().fold(1e-9f64, |most, v| most.max(v.abs()));
            global.square[0].min(global.square[1]) / steepest
        } else {
            distance(&ahead, &last) / distance(&push, &last_push).max(1e-12)
        };
        let next: Vec<Place> = (0..push.len())
            .map(|n| global.within([0, 1].map(|axis| ahead[n][axis] - length * push[n][axis])))
            .collect();
        let faster = (1.0 + (4.0 * momentum * momentum + 1.0).sqrt()) / 2.0;
        let carry = (momentum - 1.0) / faster;
        (last, last_push, momentum) = (ahead, push, faster);
        let further =
            |n: usize| global.within([0, 1].map(|axis| next[n][axis] + carry * (next[n][axis] - before[n][axis])));
        ahead = (0..next.len()).map(further).collect();
        global.at = next;
        strength *= STRONGER;
    }
    global.spots()
}

fn distance(a: &[Place], b: &[Place]) -> f64 {
    let square = |(a, b): (&Place, &Place)| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2);
    a.iter().zip(b).map(square).sum::<f64>().sqrt()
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
        let size = |low: Nm, high: Nm| (high - low) as f64 * NM + 2.0 * self.settings.halo;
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

    /// Where a pin is.
    fn pin(&self, (b, pin): PinAt, numbers: &[usize]) -> Place {
        let (body, spot) = (&self.scene.bodies[b as usize], self.spots[b as usize]);
        let own = body.poses[spot.turn as usize].pins[pin as usize];
        let base = match self.at.get(numbers[b as usize]) {
            Some(at) => {
                let middle = round(body, spot.turn).1;
                [at[0] - middle[0], at[1] - middle[1]]
            }
            None => {
                let from = spot.at - self.scene.ground.bounds.min;
                [from.x as f64 * NM, from.y as f64 * NM]
            }
        };
        [base[0] + own.x as f64 * NM, base[1] + own.y as f64 * NM]
    }

    /// The place of each body among those that move, or none.
    fn numbers(&self) -> Vec<usize> {
        let mut numbers = vec![usize::MAX; self.scene.bodies.len()];
        self.scene.movable.iter().enumerate().for_each(|(n, &b)| numbers[b] = n);
        numbers
    }

    /// How the length of the wires and the crossings grow with the place of each.
    fn pull(&self) -> Vec<Place> {
        let numbers = self.numbers();
        let mut slopes = vec![[0.0; 2]; self.at.len()];
        let mut add = |body: u32, axis: usize, by: f64| {
            if let Some(slope) = slopes.get_mut(numbers[body as usize]) {
                slope[axis] += by;
            }
        };
        let mut net = |pins: &[PinAt], weight: f64| {
            let places: Vec<Place> = pins.iter().map(|&pin| self.pin(pin, &numbers)).collect();
            for axis in 0..2 {
                let along: Vec<f64> = places.iter().map(|p| p[axis]).collect();
                // As smooth as the squares of the field are coarse (ePlace, section 5).
                pull::wire(&along, self.square[axis], weight, |n, by| add(pins[n].0, axis, by));
            }
        };
        for wire in self.scene.wires.iter().filter(|wire| !wire.is_poured) {
            net(&wire.pins, 1.0);
        }
        for want in &self.scene.wants {
            match &want.kind {
                Kind::Near {
                    from: (b, Some(pin)),
                    to,
                    ..
                } => net(&[(*b, *pin), *to], want.weight),
                Kind::Loop(pins) => net(pins, want.weight),
                _ => {}
            }
        }
        let lines = self.lines();
        let places: Vec<[Place; 2]> = lines
            .iter()
            .map(|(_, pins)| pins.map(|pin| self.pin(pin, &numbers)))
            .collect();
        for (n, (line, pins)) in lines.iter().enumerate() {
            for (m, (other, others)) in lines.iter().enumerate().skip(n + 1) {
                if line.wire == other.wire || line.side < 2 && other.side < 2 && line.side != other.side {
                    continue;
                }
                let ends = [places[n][0], places[n][1], places[m][0], places[m][1]];
                if let Some((_, slopes)) = pull::crossing(ends) {
                    for (pin, slope) in pins.iter().chain(others).zip(slopes) {
                        // Where two lines are nearly level the slope has no end.
                        for (axis, by) in slope.into_iter().enumerate() {
                            add(pin.0, axis, self.settings.crossing * by.clamp(-1.0, 1.0));
                        }
                    }
                }
            }
        }
        slopes
    }

    fn lines(&self) -> Vec<(Line, [PinAt; 2])> {
        let spots = self.spots();
        let links = self.scene.links(&spots);
        links
            .iter()
            .map(|link| (Line::of(self.scene, link, &spots), [link.from, link.to]))
            .collect()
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

/// How much of each square on a side has no room for anything that moves.
fn still(scene: &Scene, spots: &[Spot], side: usize) -> Vec<f64> {
    let bounds = scene.ground.bounds;
    let size = bounds.max - bounds.min;
    let corner =
        |x: usize, y: usize| bounds.min + Point::new(size.x * x as Nm / COUNT as Nm, size.y * y as Nm / COUNT as Nm);
    let fixed = (0..scene.bodies.len()).filter(|&b| !scene.bodies[b].moves);
    let taken: Vec<Rect> = fixed
        .flat_map(|b| {
            scene.pose(b, spots[b]).boxes[side]
                .iter()
                .map(move |r| crate::scene::moved(r, spots[b].at))
        })
        .chain(scene.ground.walls[side].iter().copied())
        .collect();
    let share = |n: usize| {
        let (x, y) = (n % COUNT, n / COUNT);
        let square = Rect::around([corner(x, y), corner(x + 1, y + 1)]);
        if !scene.ground.holds(&square) {
            return 1.0;
        }
        let shared = |r: &Rect| {
            let across = (r.max.x.min(square.max.x) - r.min.x.max(square.min.x)).max(0) as f64;
            across * (r.max.y.min(square.max.y) - r.min.y.max(square.min.y)).max(0) as f64
        };
        (taken.iter().map(shared).sum::<f64>() / area(&square).max(1.0)).min(1.0)
    };
    (0..COUNT * COUNT).map(share).collect()
}
