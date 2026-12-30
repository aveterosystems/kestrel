//! The room that the tracks of each body need beside it.
//!
//! Without it the pull of the wires pushes a chip right against the connector that its bus goes to, with no way for the
//! tracks in between. That the room has to grow with the pins and shrink with the layers is the channel width of
//! chip floor plans: a side with so many pins needs as many tracks beside it, shared out among the layers.

use super::spare::FILLED;
use super::{Scene, Wire};

/// With so many pins to lead away, small parts right at a body would shut some of them in.
const MANY: u32 = 16;
/// The least that any body has beside it.
const LEAST: f64 = 50_000.0;
/// How finely the share is found that there is room for.
const STEPS: u32 = 20;

/// By body.
#[derive(Default)]
pub(crate) struct Channels {
    /// How many of its pins a track leads away from.
    leading: Vec<u32>,
    /// How wide the channel on each side of it is.
    wide: Vec<f64>,
}

impl Channels {
    /// As wide as the tracks of a side need, or as much of that as there is room for on the board.
    pub fn of(scene: &Scene) -> Self {
        let leading = leading(scene.bodies.len(), &scene.wires);
        let whole = |body: usize| f64::from(leading[body]) / 4.0 * scene.tracks.each();
        let share = |side: usize| {
            let free = scene.free(side) * FILLED;
            let fits = |share: f64| {
                let area = |&body: &usize| {
                    let r = scene.bodies[body].poses[0].whole[side];
                    if r.is_empty() {
                        return 0.0;
                    }
                    let round = 2.0 * whole(body) * share;
                    ((r.max.x - r.min.x) as f64 + round) * ((r.max.y - r.min.y) as f64 + round)
                };
                scene.movable.iter().map(area).sum::<f64>() <= free
            };
            let shares = (1..=STEPS).rev().map(|n| f64::from(n) / f64::from(STEPS));
            shares.into_iter().find(|&share| fits(share)).unwrap_or(0.0)
        };
        let share = share(0).min(share(1));
        Self {
            wide: (0..leading.len()).map(|body| whole(body) * share + LEAST).collect(),
            leading,
        }
    }

    /// In nanometres.
    pub fn beside(&self, body: usize) -> f64 {
        self.wide[body]
    }

    /// How many tracks have to get out between two bodies at most.
    pub fn between(&self, a: usize, b: usize) -> u32 {
        self.leading[a].min(self.leading[b])
    }

    /// Whether one of two bodies needs the room right at its pins, for the vias that lead away from them.
    pub fn has_many(&self, a: usize, b: usize) -> bool {
        self.leading[a].max(self.leading[b]) >= MANY
    }
}

fn leading(bodies: usize, wires: &[Wire]) -> Vec<u32> {
    let mut leading = vec![0; bodies];
    for wire in wires.iter().filter(|wire| !wire.is_poured) {
        wire.pins.iter().for_each(|pin| leading[pin.0 as usize] += 1);
    }
    leading
}
