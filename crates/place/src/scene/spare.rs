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
const SHARES: u32 = 100;

/// The most room round the parts of a block or a module.
const IN_BLOCK: Nm = 800_000;
/// And round the block itself, as a share of its side: a light with its resistor stands apart with little, and a
/// converter only with more.
const ROUND_BLOCK: f64 = 0.5;
const MOST: Nm = 8_000_000;

#[derive(Default)]
pub(crate) struct Spare {
    /// How far two bodies on each side want to be from each other, beyond what they have to.
    wanted: [Nm; 2],
    /// By body, the same round the block it is in. Two that aren't in one block are half of both apart.
    round_blocks: [Vec<Nm>; 2],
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
            round_blocks: [0, 1].map(|side| {
                let round = &rooms[side].round;
                blocks
                    .iter()
                    .map(|block| round.get(block).copied().unwrap_or(rooms[side].inside))
                    .collect()
            }),
            blocks,
            joined,
        }
    }

    /// For the parts of a module by themselves.
    pub fn in_module(scene: &Scene) -> Self {
        Self {
            wanted: [0; 2],
            round_blocks: [0, 1].map(|_| vec![0; scene.bodies.len()]),
            blocks: vec![None; scene.bodies.len()],
            joined: Self::of(scene).joined,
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
            let round = &self.round_blocks[side];
            (round[a] + round[b]) / 2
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
        self.round_blocks.iter().flatten().copied().max().unwrap_or(0)
    }
}

/// How much room there is for each body on a side.
struct Room {
    inside: Nm,
    round: BTreeMap<Option<u32>, Nm>,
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
        let has_blocks = sizes.iter().any(|(block, _)| block.is_some());
        let most = if has_blocks { IN_BLOCK } else { ROOM_FOR_NAMES };
        let rooms = (0..=most / STEP).rev().map(|n| n * STEP);
        let inside = rooms.into_iter().find(|&room| needed(room) <= free).unwrap_or(0);

        let mut areas: BTreeMap<Option<u32>, f64> = BTreeMap::new();
        for (block, size) in &sizes {
            *areas.entry(*block).or_default() += area(size, inside);
        }
        let alone = areas.remove(&None).unwrap_or(0.0);
        // All get the same share of what they would have with room enough.
        let wanted = |area: f64| (area.sqrt() * ROUND_BLOCK).clamp(ROOM_FOR_NAMES as f64, MOST as f64);
        let round = |area: f64, share: f64| (wanted(area) * share).max(inside as f64);
        let needed = |share: f64| -> f64 {
            let with_room = |area: &f64| (area.sqrt() + round(*area, share)).powi(2);
            alone + areas.values().map(with_room).sum::<f64>()
        };
        let shares = (0..=SHARES).rev().map(|n| f64::from(n) / f64::from(SHARES));
        let share = shares.into_iter().find(|&share| needed(share) <= free).unwrap_or(0.0);
        let round = areas.iter().map(|(&block, &area)| (block, round(area, share) as Nm));
        Self {
            inside,
            round: round.collect(),
        }
    }
}
