//! Filling every area of a board, or only those that an edit has touched.
//!
//! Each layer of each area is poured on its own, so they are poured side by side. Then areas give
//! way to those that go before them, and only then can it be told which copper stands alone.
//!
//! - `steps`: the order of the work
//! - `waves`: which areas can give way at the same time
//! - `wiring`: what tracks, vias and pads join
//! - `islands`: copper that no pad reaches
//! - `settling`: removing islands, and using the room that leaves
//! - `reuse`: what is still good from the fill before

mod islands;
mod reuse;
mod settling;
mod steps;
mod waves;
mod wiring;

use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::{Board, LayerId, LayerSet, Rect, Zone, ZoneFill};

use crate::control::Control;
use crate::job::Job;
use crate::region::{Piece, Region, cut_open};
use crate::settings::{AreaId, Pour};
use settling::Second;

/// One layer of one area.
pub(crate) type PartId = (AreaId, LayerId);

/// The copper of a board's areas, and what the next fill can use again.
#[derive(Clone, Debug, Default)]
pub struct Filled {
    parts: HashMap<PartId, Kept>,
    /// The areas as they were, in the order of the board.
    areas: Vec<(AreaId, Zone, Pour)>,
    outside_fillets: bool,
    edge: Option<Region>,
}

#[derive(Clone, Debug)]
struct Kept {
    /// Before giving way to other areas.
    poured: Arc<Region>,
    /// Before islands were removed.
    first: Arc<Region>,
    /// After giving way again, where an island had gone.
    second: Option<Second>,
    pieces: Arc<Vec<Island>>,
}

/// A piece of copper, and whether it is joined to nothing.
#[derive(Clone, Debug, PartialEq)]
struct Island {
    piece: Piece,
    alone: bool,
}

/// A place where something is different since the last fill.
#[derive(Clone, Copy, Debug)]
pub struct Changed {
    /// Round the whole item, its hole included.
    pub bounds: Rect,
    /// The layers it is on: every one for things with a hole, and for the edge of the board.
    pub layers: LayerSet,
}

/// Fills every area. `None` when it was stopped.
pub fn fill(job: &Job, control: &Control) -> Option<Filled> {
    steps::run(job, None, control)
}

/// Fills again after an edit, keeping what the edit cannot have touched.
///
/// `changed` holds every item that was added, moved, changed or removed, both where it was and
/// where it is now. Areas may be left out: they are compared with those in `previous`.
/// After a change of the design rules, use [`fill`].
pub fn refill(job: &Job, previous: &Filled, changed: &[Changed], control: &Control) -> Option<Filled> {
    steps::run(job, Some((previous, changed)), control)
}

impl Filled {
    /// The copper of an area as the board model holds it, layer by layer.
    pub fn fills(&self, area: AreaId) -> Vec<ZoneFill> {
        let mut parts: Vec<_> = self.parts.iter().filter(|(id, _)| id.0 == area).collect();
        parts.sort_by_key(|(id, _)| id.1);
        let fills = parts.into_iter().flat_map(|(&(_, layer), kept)| {
            kept.pieces.iter().map(move |island| ZoneFill {
                layer,
                outline: cut_open(&island.piece),
                island: island.alone,
            })
        });
        fills.collect()
    }

    /// Puts the copper into the areas of the board it was made for.
    pub fn put_into(&self, board: &mut Board) {
        let on_board = |n: usize| self.fills(AreaId::on_board(n));
        for (n, zone) in Arc::make_mut(&mut board.zones).iter_mut().enumerate() {
            Arc::make_mut(zone).fills = on_board(n);
        }
        let with_areas = |f: &ecad_model::Footprint| !f.zones.is_empty();
        if !board.footprints.iter().any(|f| with_areas(f)) {
            return;
        }
        let footprints = Arc::make_mut(&mut board.footprints).iter_mut().enumerate();
        for (f, footprint) in footprints.filter(|(_, f)| with_areas(f)) {
            for (n, zone) in Arc::make_mut(footprint).zones.iter_mut().enumerate() {
                let id = AreaId {
                    footprint: Some(f as u32),
                    index: n as u32,
                };
                Arc::make_mut(zone).fills = self.fills(id);
            }
        }
    }
}
