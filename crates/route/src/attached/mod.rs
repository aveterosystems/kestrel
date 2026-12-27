//! Tracks that stay joined to the parts that are moved.
//!
//! - `moving`: what moves, and what copper touches it
//! - `whole`: copper that goes along as it is, such as the via of a fan-out
//! - `tied`: tracks from a part to a place that stays, which are laid again
//! - `cuts`: what is left of a track of which a part is laid again
//! - `frame`: where a place on the parts is now
//! - `ways`: new ways for the tracks

mod cuts;
mod frame;
mod moving;
mod tied;
mod ways;
mod whole;

use std::sync::Arc;

use ecad_edit::{Command, Item, Laying, New};
use ecad_model::{Board, Placement, Point, Side, Track};
use ecad_rules::ItemId;

use crate::route::{Laid, Mode};
use crate::shape::Path;
use crate::teardrops::teardrops_on;
use crate::tool::Pen;
use crate::world::World;
use frame::Frame;
use moving::Moving;
use tied::Tied;
use ways::Ways;

/// The tracks and vias attached to parts that are being moved.
pub struct Attached {
    whole: Vec<Item>,
    tied: Vec<Tied>,
    /// What stays of tracks that are laid again in part.
    stays: Vec<Track>,
    /// The tracks that are laid again, and the teardrops on them and on what moves.
    gone: Vec<Item>,
    /// One of the parts, and where it was. The others move as it does.
    part: (u32, Placement, Side),
    ways: Ways,
}

/// The tracks for one place of the parts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brought {
    pub laid: Laid,
    /// What is on the board and has to be hidden, as it goes.
    pub replaced: Vec<Item>,
    /// How many tracks had no room, and leave their net open.
    pub open: usize,
}

impl Attached {
    /// Finds what is attached to the parts among `items`. `None` when nothing is, or there are no parts.
    pub fn to(world: Arc<World>, items: &[Item], mode: Mode) -> Option<Self> {
        let part = items.iter().find_map(|item| match item {
            Item::Footprint(n) => Some(*n),
            _ => None,
        })?;
        let footprint = world.board().footprints.get(part as usize)?;
        let part = (part, footprint.place, footprint.side);
        let mut moving = Moving::new(&world, items);
        let whole = whole::take_along(&world, &mut moving);
        let tied = tied::find(&world, &moving);
        let (gone, stays) = cuts::cut(&world, &tied);
        let mut gone: Vec<Item> = gone.into_iter().map(Item::Track).collect();
        let touched = [items, &whole, &gone].concat();
        gone.extend(teardrops_on(world.board(), &touched));
        if whole.is_empty() && tied.is_empty() && gone.is_empty() {
            return None;
        }
        let ways = Ways::new(world, moving, &gone, mode);
        Some(Self {
            whole,
            tied,
            stays,
            gone,
            part,
            ways,
        })
    }

    /// Tracks and vias that have to be moved with the parts, just as those are.
    pub fn whole(&self) -> &[Item] {
        &self.whole
    }

    /// Lays the other tracks for parts that are `by` from their place on a board, which has the same tracks.
    pub fn move_to(&mut self, board: &Board, by: Point) -> Brought {
        let (n, place, side) = self.part;
        let Some(now) = board.footprints.get(n as usize) else {
            return Brought::default();
        };
        let to = Placement {
            at: now.place.at + by,
            ..now.place
        };
        let frame = Frame::new(place, to, side != now.side);
        if frame.is_still() {
            return Brought::default();
        }
        let tied: Vec<&Tied> = self.tied.iter().filter(|tied| tied.is_joined(board)).collect();
        let (paths, open) = self.ways.lay(&tied, &self.stays, &frame);
        let new = paths.iter().flat_map(|(pen, path)| legs(*pen, path));
        Brought {
            laid: Laid {
                tracks: new.chain(self.stays.iter().copied()).collect(),
                vias: Vec::new(),
            },
            replaced: self.gone.clone(),
            open: open + self.tied.len() - tied.len(),
        }
    }

    /// How many of the vias that go along would be too close to something there, on any layer, and were not before.
    pub fn vias_without_room(&self, board: &Board, by: Point) -> usize {
        let before = self.ways.board();
        let clashes = |item: &&Item| {
            let Item::Via(n) = **item else { return false };
            let (Some(now), Some(was)) = (board.vias.get(n as usize), before.vias.get(n as usize)) else {
                return false;
            };
            !self.ways.has_room(now, now.at + by) && self.ways.has_room(was, was.at)
        };
        self.whole.iter().filter(clashes).count()
    }

    /// How many tracks are laid again.
    pub fn tied(&self) -> usize {
        self.tied.len()
    }
}

impl Brought {
    /// Lays the tracks. The parts are moved by a command of their own.
    pub fn command(&self) -> Option<Command> {
        let tracks = self.laid.tracks.iter().copied().map(New::Track);
        (!self.replaced.is_empty() || !self.laid.tracks.is_empty()).then(|| Command::Route {
            what: Laying::DragTrack,
            remove: self.replaced.clone(),
            add: tracks.collect(),
        })
    }
}

fn legs(pen: Pen, path: &Path) -> impl Iterator<Item = Track> + '_ {
    path.legs().map(move |(a, b)| pen.leg(a, b))
}

/// What to edit to move a piece of copper.
fn item_of(id: ItemId) -> Option<Item> {
    match id {
        ItemId::Track(n) => Some(Item::Track(n)),
        ItemId::Via(n) => Some(Item::Via(n)),
        _ => None,
    }
}
