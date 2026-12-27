//! The room that is to spare, shared out between the bodies.
//!
//! A placer that only sees to short wires packs the parts as close as their courtyards let it, and leaves the rest of the
//! board empty. Giving the empty room to the places between the parts is what makes a tight design route: C. Li, M. Xie,
//! C.-K. Koh, J. Cong and P. H. Madden, "Routability-Driven Placement and White Space Allocation", IEEE Transactions on
//! Computer-Aided Design 26(5), 2007. For boards, C.-K. Cheng, C.-T. Ho and C. Holtz widen the gaps between parts for
//! the same reason: "Net Separation-Oriented Printed Circuit Board Placement via Margin Maximization", 2022,
//! arXiv 2210.14259.

use std::collections::HashSet;

use ecad_model::{Nm, Rect};

use super::{Kind, Scene, moved};

/// Room for the name of a part between it and the next: letters 1 mm high, with lines of 0.15 mm (KiCad Library
/// Convention F5.1), and as much again on both sides. It is also more than the 0.5 mm between two parts that IPC-7351B
/// adds from its usual courtyards (level B) to those for easy making and repair (level A).
pub(crate) const ROOM_FOR_NAMES: Nm = 1_300_000;
/// How much of the free area the parts and the room round them may fill. The rest is what is lost between boxes of all
/// sizes.
const FILLED: f64 = 0.8;
const STEP: Nm = 50_000;

#[derive(Default)]
pub(crate) struct Spare {
    /// How far two bodies on each side want to be from each other, beyond what they have to.
    wanted: [Nm; 2],
    /// Pairs that belong together, both ways round. They may be as close as the rules let them.
    joined: HashSet<(u32, u32)>,
}

impl Spare {
    pub fn of(scene: &Scene) -> Self {
        let mut joined = HashSet::new();
        for want in &scene.wants {
            if matches!(want.kind, Kind::Near { .. } | Kind::Loop(_)) {
                let bodies = want.bodies();
                let pairs = bodies.iter().flat_map(|&a| bodies.iter().map(move |&b| (a, b)));
                joined.extend(pairs);
            }
        }
        Self {
            wanted: [0, 1].map(|side| wanted(scene, side)),
            joined,
        }
    }

    pub fn between(&self, a: usize, b: usize, side: usize) -> Nm {
        if self.joined.contains(&(a as u32, b as u32)) {
            return 0;
        }
        self.wanted[side]
    }

    pub fn most(&self) -> Nm {
        self.wanted[0].max(self.wanted[1])
    }
}

/// The most room each body can have on a side when all get the same.
fn wanted(scene: &Scene, side: usize) -> Nm {
    let starts = scene.starts();
    let staying = scene.bodies.iter().zip(&starts).filter(|(body, _)| !body.moves);
    let taken: Vec<Rect> = staying
        .flat_map(|(body, spot)| body.poses[0].boxes[side].iter().map(|r| moved(r, spot.at)))
        .collect();
    let free = scene.ground.free_area(side, &taken) * FILLED;
    let moving = scene.movable.iter().map(|&b| scene.bodies[b].poses[0].whole[side]);
    let sizes: Vec<_> = moving.filter(|r| !r.is_empty()).map(|r| r.max - r.min).collect();
    let needed = |room: Nm| -> f64 { sizes.iter().map(|s| (s.x + room) as f64 * (s.y + room) as f64).sum() };
    let rooms = (1..=ROOM_FOR_NAMES / STEP).rev().map(|n| n * STEP);
    rooms.into_iter().find(|&room| needed(room) <= free).unwrap_or(0)
}
