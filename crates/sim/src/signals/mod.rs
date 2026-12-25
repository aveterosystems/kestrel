//! A review of what harms signals on a board.
//!
//! - `pairs`: which nets belong together
//! - `changes`: where a signal goes from one layer to another
//! - `areas`: quick answers about filled copper
//! - `returns`: the planes and ground vias that a layer change meets
//! - `planes`: the power that vias lose between planes, for a layout made simple

mod areas;
mod changes;
mod pairs;
mod planes;
mod returns;
#[cfg(test)]
mod tests;

use ecad_model::{Board, LayerId, NetId, Point};

use crate::Problem;
use crate::impedance::{Probe, Stackup};
use changes::{Change, Nets};
pub use pairs::Signal;
use planes::{Lines, Planes, Scattering, Store};
use returns::Returns;
pub use returns::Unknown;

/// Shares of the power that a signal brings. The truth lies between the two.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lost {
    pub least: f64,
    pub most: f64,
}

/// A place where a signal goes from one layer to another through planes, and what that costs it.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerChange {
    /// Places in [`Board::vias`]: one, or one for each half of a pair.
    pub vias: Vec<usize>,
    pub at: Point,
    /// The upper layer, and the lower one.
    pub layers: [LayerId; 2],
    /// The power that runs off between the planes, at the frequency asked for.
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
    pub fn layer_changes(&self, net: NetId, hertz: f64) -> Vec<LayerChange> {
        let changes = self.nets.changes(Signal::of(self.board, net));
        let one = |change: Change| LayerChange {
            at: self.board.vias[change.vias[0]].at,
            layers: change.layers,
            lost: self.lost(&change, hertz),
            vias: change.vias,
        };
        changes.into_iter().map(one).collect()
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

    fn lost(&self, change: &Change, hertz: f64) -> Result<Lost, Unknown> {
        let crossed = self.returns.crossed(change, self.probe.stack())?;
        let lines = Lines {
            drive: &[1.0, -1.0][..change.vias.len()],
            ohms: self.ohms(change)?,
        };
        let lost = |planes: Option<Planes>| match planes {
            Some(planes) => Scattering::new(&planes, hertz, &lines, &self.store)
                .map(|s| s.lost())
                .ok_or(Unknown::OutOfReach),
            None => Ok(0.0),
        };
        let (least, most) = (lost(crossed.least)?, lost(crossed.most)?);
        Ok(Lost {
            least: least.min(most),
            most: most.max(least),
        })
    }
}
