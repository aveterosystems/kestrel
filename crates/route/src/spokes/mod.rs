//! Spokes for pads that too few of them join to their area, as tracks or neighbours stand where the others would be.
//!
//! A short straight track from the pad into the filled copper does the work of a spoke, and design rule checks count it
//! as one. It is laid only where it is one: its whole width leaves the pad, beside every spoke that is there, and ends
//! past the gap in the copper of the area.
//!
//! - `site`: one pad in its area, and what a spoke there may measure
//! - `ways`: the places where a spoke can lead out of it
//! - `through`: one straight on through a via of the pad's own
//! - `clearing`: tracks of other nets laid again elsewhere, so that a pad gets its spokes

mod clearing;
mod site;
mod through;
mod ways;

use std::sync::Arc;

use ecad_model::{LayerId, Track};
use ecad_rules::{Constraint, Item, shape};

use crate::world::World;
pub use clearing::{Cleared, clear_for};
use site::Site;

/// A pad with too few spokes on one layer of an area. The numbers are those of the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Starved {
    pub footprint: u32,
    pub pad: u32,
    pub zone: u32,
    pub layer: LayerId,
    /// How many spokes it needs besides those it has.
    pub missing: usize,
}

/// The tracks that do the work of the missing spokes. Nothing of it is on the board yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spokes {
    /// The pads that get all they need, each with its tracks.
    pub joined: Vec<(Starved, Vec<Track>)>,
    /// Those where there is no room for that. They get none.
    pub left: Vec<Starved>,
}

/// Finds a track for each spoke that is missing, beside everything on the board and beside each other.
pub fn add_spokes(world: &Arc<World>, starved: &[Starved]) -> Spokes {
    let mut spokes = Spokes::default();
    let mut laid: Vec<Track> = Vec::new();
    for &pad in starved {
        let before = laid.len();
        let mut missing = pad.missing;
        if let Some(site) = Site::new(world, &pad) {
            // Two pads can be in one place, as in connectors that go in either way up.
            missing = missing.saturating_sub(laid.iter().filter(|track| site.has(track)).count());
            let through = (missing > 0).then(|| through::own_via(&site, &laid)).flatten();
            let others = missing - usize::from(through.is_some());
            laid.extend(through);
            for _ in 0..others {
                laid.extend(ways::best(&site, &laid, None));
            }
        }
        if laid.len() - before == missing {
            spokes.joined.push((pad, laid[before..].to_vec()));
        } else {
            laid.truncate(before);
            spokes.left.push(pad);
        }
    }
    spokes
}

/// Whether a track may lie beside another that is not on the board yet. Those of one net may not touch, as two spokes
/// that run into each other are one.
fn is_beside(world: &World, track: &Track, other: &Track) -> bool {
    if track.layer != other.layer {
        return true;
    }
    let (a, b) = (Item::Track(track), Some(Item::Track(other)));
    let apart = match track.net == other.net {
        true => 0,
        false => world
            .rules()
            .ask(Constraint::Clearance, a, b, Some(track.layer))
            .least(),
    };
    shape::track(track)
        .nearest(&shape::track(other), (apart + 1) as f64)
        .is_none()
}
