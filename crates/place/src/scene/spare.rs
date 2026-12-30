//! The room that is to spare, shared out between the bodies.
//!
//! A placer that only sees to short wires packs the parts as close as their courtyards let it, and leaves the rest of the
//! board empty. Giving the empty room to the places between the parts is what makes a tight design route: C. Li, M. Xie,
//! C.-K. Koh, J. Cong and P. H. Madden, "Routability-Driven Placement and White Space Allocation", IEEE Transactions on
//! Computer-Aided Design 26(5), 2007. For boards, C.-K. Cheng, C.-T. Ho and C. Holtz widen the gaps between parts for
//! the same reason: "Net Separation-Oriented Printed Circuit Board Placement via Margin Maximization", 2022,
//! arXiv 2210.14259.

use std::collections::{BTreeMap, HashSet};

use ecad_model::{Nm, Point};

use super::{Kind, Scene};

/// Room for the name of a part between it and the next: letters 1 mm high, with lines of 0.15 mm (KiCad Library
/// Convention F5.1), and as much again on both sides. It is also more than the 0.5 mm between two parts that IPC-7351B
/// adds from its usual courtyards (level B) to those for easy making and repair (level A).
pub(crate) const ROOM_FOR_NAMES: Nm = 1_300_000;
/// How much of the free area the parts and the room round them may fill. The rest is what is lost between boxes of all
/// sizes.
pub(super) const FILLED: f64 = 0.8;
const STEP: Nm = 50_000;

/// The most room round the parts of a block, and round the block.
const IN_BLOCK: Nm = 800_000;
const ROUND_BLOCK: Nm = 4_000_000;
/// The most room round a module. They are smaller than blocks, and there are more of them.
const ROUND_MODULE: Nm = 3_000_000;

#[derive(Default)]
pub(crate) struct Spare {
    /// How far two bodies on each side want to be from each other, beyond what they have to.
    wanted: [Nm; 2],
    /// The same for two that are not in one block.
    between_blocks: [Nm; 2],
    /// By body, the wish for the block it is in.
    blocks: Vec<Option<u32>>,
    /// Pairs that belong together, both ways round. They may be as close as the rules let them.
    joined: HashSet<(u32, u32)>,
}

impl Spare {
    pub fn of(scene: &Scene) -> Self {
        let mut joined = HashSet::new();
        let mut blocks = vec![None; scene.bodies.len()];
        for (n, want) in (0..).zip(&scene.wants) {
            match &want.kind {
                Kind::Near { .. } | Kind::Loop(_) => {
                    let bodies = want.bodies();
                    let pairs = bodies.iter().flat_map(|&a| bodies.iter().map(move |&b| (a, b)));
                    joined.extend(pairs);
                }
                Kind::Block(bodies) => bodies.iter().for_each(|&b| blocks[b as usize] = Some(n)),
                _ => {}
            }
        }
        // A module is a small block.
        for (b, _) in scene
            .bodies
            .iter()
            .enumerate()
            .filter(|(_, body)| body.moves && body.parts.len() > 1)
        {
            blocks[b].get_or_insert(u32::MAX - b as u32);
        }
        let rooms = [0, 1].map(|side| Room::on(scene, side, &blocks));
        Self {
            wanted: [0, 1].map(|side| rooms[side].inside),
            between_blocks: [0, 1].map(|side| rooms[side].between),
            blocks,
            joined,
        }
    }

    /// For the parts of a module by themselves.
    pub fn in_module(scene: &Scene) -> Self {
        let room = (crate::zz("in", 0.25) * 1e6) as Nm;
        let joined = if crate::zz("joined", 0.0) > 0.0 {
            Self::of(scene).joined
        } else {
            HashSet::new()
        };
        Self {
            wanted: [room; 2],
            between_blocks: [room; 2],
            blocks: vec![None; scene.bodies.len()],
            joined,
        }
    }

    /// Whether they are to be close to each other.
    pub fn belong_together(&self, a: usize, b: usize) -> bool {
        self.joined.contains(&(a as u32, b as u32))
    }

    pub fn between(&self, a: usize, b: usize, side: usize) -> Nm {
        if self.belong_together(a, b) {
            0
        } else if self.in_one_block(a, b) {
            self.wanted[side]
        } else {
            self.between_blocks[side]
        }
    }

    pub fn in_one_block(&self, a: usize, b: usize) -> bool {
        self.blocks[a] == self.blocks[b]
    }

    /// The most that two bodies in one block want.
    pub fn inside(&self) -> Nm {
        self.wanted[0].max(self.wanted[1])
    }

    /// The room between two parts of a block on the side with the least of it.
    pub fn least(&self) -> Nm {
        self.wanted[0].min(self.wanted[1])
    }

    pub fn most(&self) -> Nm {
        self.between_blocks[0].max(self.between_blocks[1])
    }
}

/// How much room there is for each body on a side.
struct Room {
    inside: Nm,
    between: Nm,
}

impl Room {
    /// The most when all bodies get the same, and what is then left for each block.
    fn on(scene: &Scene, side: usize, blocks: &[Option<u32>]) -> Self {
        let free = scene.free(side) * FILLED;
        let moving = scene
            .movable
            .iter()
            .map(|&b| (blocks[b], scene.bodies[b].poses[0].whole[side]));
        let sizes: Vec<_> = moving
            .filter(|(_, r)| !r.is_empty())
            .map(|(block, r)| (block, r.max - r.min))
            .collect();
        let area = |size: &Point, room: Nm| (size.x + room) as f64 * (size.y + room) as f64;
        let needed = |room: Nm| -> f64 { sizes.iter().map(|(_, size)| area(size, room)).sum() };
        let most = |least: Nm, most: Nm, needed: &dyn Fn(Nm) -> f64| {
            let rooms = (least / STEP + 1..=most / STEP).rev().map(|n| n * STEP);
            rooms.into_iter().find(|&room| needed(room) <= free).unwrap_or(least)
        };
        let has_blocks = sizes.iter().any(|(block, _)| block.is_some());
        let inside = most(0, if has_blocks { IN_BLOCK } else { ROOM_FOR_NAMES }, &needed);
        if !has_blocks {
            return Self {
                inside,
                between: inside,
            };
        }
        let mut areas: BTreeMap<Option<u32>, f64> = BTreeMap::new();
        for (block, size) in &sizes {
            *areas.entry(*block).or_default() += area(size, inside);
        }
        let alone = areas.remove(&None).unwrap_or(0.0);
        let needed = |room: Nm| {
            alone
                + areas
                    .values()
                    .map(|area| (area.sqrt() + room as f64).powi(2))
                    .sum::<f64>()
        };
        let is_module = |b: &Option<u32>| b.is_some_and(|b| b as usize >= scene.wants.len());
        let has_modules = blocks.iter().any(is_module);
        let between = most(inside, if has_modules { ROUND_MODULE } else { ROUND_BLOCK }, &needed);
        Self { inside, between }
    }
}
