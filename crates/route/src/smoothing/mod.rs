//! Lays tracks that are there already as a designer would: without needless corners, with right angles cut to 45
//! degrees, straight out of long pads, and as far from their neighbours as there is room for.
//!
//! Each stretch between two places that stay is tidied beside everything else as it is, and this goes on in rounds until
//! nothing gets better. The areas are filled round the new tracks then, and it goes on if that changes anything, so that
//! smoothing a second time does nothing. A stretch is only laid anew when that makes it no longer, and worse in nothing
//! else. Locked tracks, arcs, pairs, guard tracks and bends that give a net its length stay.
//!
//! - `round`: the tracks as they are by now, and one round
//! - `stays`: the tracks that stay as they are
//! - `sheet`: the stretches of one net on one layer
//! - `joints`: where its tracks join each other and other copper, and which of these places stay
//! - `stretch`: what lies between two of those
//! - `better`: a better way for one stretch
//! - `exits`: straight out of pads
//! - `jogs`: small steps to the side taken out
//! - `cuts`: corners cut as wide as people cut them
//! - `grid`: legs between others put back on the router's grid
//! - `grounds`: the areas that a stretch passes
//! - `lay`: what of a round can be laid together
//! - `size`: how many corners there are, and how long it all is

mod better;
mod cuts;
mod exits;
mod grid;
mod grounds;
mod jogs;
mod joints;
mod lay;
mod round;
mod sheet;
mod size;
mod stays;
mod stretch;

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ecad_edit::{Command, Item, Laying, New};

use crate::world::World;
use round::Work;
pub use size::Size;

/// What smoothing has made of some tracks.
#[derive(Clone)]
pub struct Smoothed {
    /// `None` when there was nothing to make better.
    pub command: Option<Command>,
    /// The tracks that are laid anew.
    pub changed: Vec<u32>,
    /// All tracks of the nets that it was about, before and after.
    pub before: Size,
    pub after: Size,
}

/// So many rounds are more than it takes. Most boards are done after five.
const ROUNDS: usize = 200;
/// From this round on neighbours take turns.
const TURNS: usize = 10;
/// The areas are filled so often at most, after which what was refused is tried again. Most boards are done after two.
const FILLINGS: usize = 5;

/// Smooths each stretch that has one of these tracks in it, on a board whose areas are filled. `keep` are tracks that
/// stay as they are, besides those that are locked. `None` when it was stopped.
pub fn smooth_tracks(
    world: &Arc<World>,
    tracks: &[u32],
    keep: &HashSet<u32>,
    stop: Option<&AtomicBool>,
) -> Option<Smoothed> {
    let is_stopped = || stop.is_some_and(|stop| stop.load(Ordering::Relaxed));
    let mut work = Work::new(world, tracks, keep);
    for _ in 0..FILLINGS {
        let laid = work.laid.len();
        for round in 0..ROUNDS {
            if !work.round(round >= TURNS, &is_stopped) {
                break;
            }
        }
        if is_stopped() {
            return None;
        }
        if work.laid.len() == laid {
            break;
        }
        work.refill(stop)?;
    }
    let (remove, add) = work.changes();
    Some(Smoothed {
        before: Size::of(world, &work.nets),
        after: Size::of(&work.world, &work.nets),
        command: (!remove.is_empty()).then(|| Command::Route {
            what: Laying::Smooth,
            remove: remove.iter().copied().map(Item::Track).collect(),
            add: add.into_iter().map(New::Track).collect(),
        }),
        changed: remove,
    })
}
