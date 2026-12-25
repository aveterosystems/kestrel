//! A review of what harms signals on a board.
//!
//! - `pairs`: which nets belong together
//! - `changes`: where a signal goes from one layer to another
//! - `areas`: quick answers about filled copper
//! - `edge`: the frequencies in the edge of a signal, and how far it feels
//! - `holes`: the vias and the pads that go through a board
//! - `returns`: the planes and ground vias that a layer change meets
//! - `lost`: the figure for an edge, and how far it may be off
//! - `planes`: the power that vias lose between planes, for a layout made simple

mod areas;
mod changes;
mod edge;
mod holes;
mod lost;
mod pairs;
mod planes;
mod returns;
#[cfg(test)]
mod tests;

use ecad_model::{Board, LayerId, NetId, Point};
use rayon::prelude::*;

use crate::Problem;
use crate::impedance::{Probe, Stackup};
use changes::{Change, Nets};
pub use edge::Edge;
pub use lost::Lost;
use lost::lost;
pub use pairs::Signal;
use planes::{Lines, Planes, Store};
use returns::Returns;
pub use returns::Unknown;

/// Nothing is said of edges quicker than this many seconds, as most of what is past 10 GHz in them was
/// never compared with a 3D solution.
const QUICKEST: f64 = 25e-12;

/// A place where a signal goes from one layer to another through planes, and what that costs it.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerChange {
    /// Places in [`Board::vias`]: one, or one for each half of a pair.
    pub vias: Vec<usize>,
    pub at: Point,
    /// The upper layer, and the lower one.
    pub layers: [LayerId; 2],
    /// What runs off between the planes.
    pub lost: Result<Lost, Unknown>,
}

/// A board made ready to be asked about its signals.
pub struct Review<'a> {
    board: &'a Board,
    nets: Nets<'a>,
    returns: Returns<'a>,
    probe: Probe,
    store: Store,
}

impl<'a> Review<'a> {
    /// Fails with everything that is missing from the board's stackup.
    pub fn new(board: &'a Board) -> Result<Self, Vec<Problem>> {
        Ok(Self {
            board,
            nets: Nets::new(board),
            returns: Returns::new(board),
            probe: Probe::new(board, Stackup::new(board)?),
            store: Store::default(),
        })
    }

    /// Every layer change of a net, or of the pair it belongs to.
    pub fn layer_changes(&self, net: NetId, edge: Edge) -> Vec<LayerChange> {
        let changes = self.nets.changes(Signal::of(self.board, net));
        let one = |change: Change| LayerChange {
            at: self.board.vias[change.vias[0]].at,
            layers: change.layers,
            lost: self.lost(&change, edge),
            vias: change.vias,
        };
        changes.into_par_iter().map(one).collect()
    }

    /// Of the tracks on the upper and on the lower layer. A via in a pad has none on that side, and
    /// what is there is taken to fit the track on the other.
    fn ohms(&self, change: &Change) -> Result<[f64; 2], Unknown> {
        let partner = change.vias.get(1).map(|&v| self.board.vias[v].net);
        let [upper, lower] = change.layers.map(|layer| {
            let (track, at, along) = self.nets.leaving(change.vias[0], layer)?;
            self.probe.ohms(track, at, along, partner)
        });
        let one = upper.or(lower).ok_or(Unknown::NoPlane)?;
        Ok([upper.unwrap_or(one), lower.unwrap_or(one)])
    }

    fn lost(&self, change: &Change, edge: Edge) -> Result<Lost, Unknown> {
        if edge.rise.is_nan() || edge.rise < QUICKEST {
            return Err(Unknown::TooQuick);
        }
        let crossed = self.returns.crossed(change, self.probe.stack(), edge)?;
        let lines = Lines {
            drive: &[1.0, -1.0][..change.vias.len()],
            ohms: self.ohms(change)?,
        };
        let one = |planes: &Option<Planes>| lost(planes.as_ref(), &lines, edge, &self.store).ok_or(Unknown::OutOfReach);
        let near_end = crossed.most.as_ref().is_some_and(|p| p.end.is_some());
        let (least, most) = (one(&crossed.least)?, one(&crossed.most)?);
        Ok(Lost::between(least, most, change.vias.len() > 1, near_end))
    }
}
