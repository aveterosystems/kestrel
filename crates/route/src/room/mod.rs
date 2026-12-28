//! Whether there is room for a track or via, by the exact outlines of everything and by what the rules ask
//! for between the two.
//!
//! - `demand`: what the rules ask for between the track or via and one thing
//! - `hits`: what a leg is too close to
//! - `tied`: what may be near the parts that join nets on purpose
//! - `rings`: where a leg can pass things
//! - `kept`: what everything on a layer asks of a track, to show it
//! - `hold`: which of that a track lies against
//! - `nearest`: the nearest place with room
//! - `beside`: how much more room a leg has than it needs

mod beside;
mod demand;
mod hits;
mod hold;
mod kept;
mod nearest;
mod rings;
mod tied;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_model::{LayerSet, NetId, Nm, Point};
use ecad_rules::{Constraint, ItemId};

use crate::shape::Corners;
use crate::tool::Tool;
use crate::world::World;
use demand::Need;
pub(crate) use demand::{BESIDE, NOWHERE};
pub use hold::{Hold, held_by};
pub use kept::{Asking, Kept, kept_clear};
pub(crate) use nearest::{nearest, nearest_where};

/// Something in the way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Obstacle {
    /// A thing of the [`World`].
    Thing(u32),
    /// A place where one of the project's own rules does not allow it, by the corners of its box.
    Place(Point, Point),
    /// The place is not on the board.
    Outside(Point),
}

/// The room for one track or via. It remembers what it has found, as neighbouring places of the pointer ask
/// the same things again.
pub(crate) struct Room {
    world: Arc<World>,
    tool: Tool,
    corners: Corners,
    layers: LayerSet,
    reach: Nm,
    /// What is on the board but goes.
    without: HashSet<ItemId>,
    /// When it is given, nothing else is in the way.
    only: Option<HashSet<ItemId>>,
    /// Whether net ties are kept off like anything else.
    keeps_off_ties: bool,
    /// Other nets whose copper is not in the way either, as they are laid together: the other half of a pair, or the
    /// rest of a bus.
    mates: Vec<NetId>,
    has_bans: bool,
    needs: Vec<Option<Need>>,
    legs: HashMap<(Point, Point), Option<Obstacle>>,
    rings: HashMap<Obstacle, Arc<[Point]>>,
    /// How many things have been looked at, which is what takes the time.
    looked_at: u64,
}

/// Past this many legs the memory starts afresh.
const REMEMBERED: usize = 200_000;

impl Room {
    pub fn new(world: Arc<World>, tool: Tool, corners: Corners) -> Self {
        let largest = |constraint| world.rules().largest(constraint);
        let mut asked = vec![
            Constraint::Clearance,
            Constraint::HoleClearance,
            Constraint::EdgeClearance,
        ];
        asked.extend([Constraint::PhysicalClearance, Constraint::PhysicalHoleClearance]);
        if matches!(tool, Tool::Via(_)) {
            asked.push(Constraint::HoleToHole);
        }
        let farthest = asked.into_iter().map(largest).max().unwrap_or(0);
        Self {
            layers: tool.layers(&world),
            reach: tool.half() + farthest,
            without: HashSet::new(),
            only: None,
            keeps_off_ties: false,
            mates: Vec::new(),
            has_bans: world.rules().has_custom(Constraint::Disallow),
            needs: vec![None; world.len()],
            legs: HashMap::new(),
            rings: HashMap::new(),
            looked_at: 0,
            world,
            tool,
            corners,
        }
    }

    /// The room there is once `items` are gone.
    pub fn without(self, items: impl IntoIterator<Item = ItemId>) -> Self {
        Self {
            without: items.into_iter().collect(),
            ..self
        }
    }

    /// The room there is among some things alone.
    pub fn only(self, items: impl IntoIterator<Item = ItemId>) -> Self {
        Self {
            only: Some(items.into_iter().collect()),
            ..self
        }
    }

    /// The room there is when net ties are kept off like anything else, for whoever must not go nearer to one than before.
    pub fn off_ties(self) -> Self {
        Self {
            keeps_off_ties: true,
            ..self
        }
    }

    /// The room there is for several nets at once, which a wide track stands for.
    pub fn with_mates(self, mates: impl IntoIterator<Item = NetId>) -> Self {
        Self {
            mates: mates.into_iter().collect(),
            ..self
        }
    }

    pub fn tool(&self) -> &Tool {
        &self.tool
    }

    /// Goes up with the time that is spent, and is the same on every machine.
    pub fn work(&self) -> u64 {
        self.looked_at
    }

    /// Whether nothing is in the way of a leg, or of a via when it starts and ends in one place.
    pub fn is_clear(&mut self, a: Point, b: Point) -> bool {
        self.first(a, b).is_none()
    }

    /// The first thing in the way when going from `a` to `b`.
    pub fn first(&mut self, a: Point, b: Point) -> Option<Obstacle> {
        self.looked_at += 1;
        if let Some(known) = self.legs.get(&(a, b)) {
            return *known;
        }
        if self.legs.len() > REMEMBERED {
            self.legs.clear();
        }
        let found = self.find_first(a, b);
        self.legs.insert((a, b), found);
        found
    }
}
