//! A review of what harms signals on a board.
//!
//! - `pairs`: which nets belong together
//! - `speeds`: how fast each signal is, and what says so; `words`: the words in a name
//! - `links`: the kinds of link there are, and how quick their edges may be
//! - `changes`: where a signal goes from one layer to another
//! - `areas`: quick answers about filled copper
//! - `edge`: the frequencies in the edge of a signal, and how far it feels
//! - `holes`: the vias and the pads that go through a board
//! - `returns`: the planes and ground vias that a layer change meets
//! - `room`: keeping the openings of those clear of each other
//! - `lost`: the figure for an edge, and how far it may be off
//! - `moving`: the voltage between the planes at any moment while an edge goes past, to be drawn
//! - `planes`: the power that vias lose between planes, for a layout made simple
//! - `route`: the copper of a net as lines, and an edge sent down them; `waves`: how it runs and what comes back

mod areas;
mod changes;
mod edge;
mod holes;
mod links;
mod lost;
mod moving;
mod pairs;
mod planes;
mod returns;
mod room;
pub mod route;
mod speeds;
#[cfg(test)]
mod tests;
mod waves;
mod words;

use std::sync::atomic::{AtomicBool, Ordering};

use ecad_model::{Board, LayerId, NetId, Point};
use rayon::prelude::*;

use crate::Problem;
use crate::impedance::{Probe, Stackup};
use changes::{Change, Nets};
pub use edge::Edge;
pub use links::{Kind, LINKS, Link};
pub use lost::Lost;
use lost::lost;
pub use moving::{Course, Moving};
pub use pairs::Signal;
use planes::{Lines, Planes, Store};
pub use returns::Unknown;
use returns::{Crossed, Returns};
pub use speeds::{Speed, Speeds, Told};
pub use waves::Reading;

/// Nothing is said of edges quicker than this many seconds, as most of what is past 10 GHz in them was
/// never compared with a 3D solution.
const QUICKEST: f64 = 25e-12;

/// So many signals are worked out before the next ones start, so that those that come first are told first.
const TOGETHER: usize = 16;

/// So many ground vias are enough for a first look. With fewer the loss reads higher or the same: of 2040 figures
/// on real boards none read more than 0.02 points lower, and docs/RETURN_PATHS.md says how that was measured.
const FEW_GROUNDS: usize = 10;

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

    /// The layer changes of many signals, each with its own edge. `tell` hears of each signal soon after it is
    /// worked out, on the thread this was called on, and of nothing more once `stop` is set.
    pub fn every(
        &self,
        signals: &[(Signal, Edge)],
        stop: &AtomicBool,
        mut tell: impl FnMut(Signal, Edge, Vec<LayerChange>),
    ) {
        let is_stopped = || stop.load(Ordering::Relaxed);
        for some in signals.chunks(TOGETHER) {
            let one = |&(signal, edge): &(Signal, Edge)| (!is_stopped()).then(|| self.layer_changes(signal.net, edge));
            let found: Vec<_> = some.par_iter().map(one).collect();
            if is_stopped() {
                return;
            }
            for (&(signal, edge), changes) in some.iter().zip(found) {
                tell(signal, edge, changes.unwrap_or_default());
            }
        }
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

    /// What an edge does between the planes at one layer change, for each space between two of them. That is with
    /// all the planes it may cross, where [`Lost::most`] comes from, so nothing if there is none to cross.
    pub fn moving(&self, change: &LayerChange, edge: Edge) -> Result<Vec<Moving>, Unknown> {
        let change = Change {
            vias: change.vias.clone(),
            layers: change.layers,
        };
        let crossed = self.crossed(&change, edge)?;
        let Some(planes) = &crossed.most else { return Ok(vec![]) };
        let lines = self.lines(&change)?;
        let middle = self.board.vias[change.vias[0]].at;
        moving::moving(planes, &crossed.layers, middle, &lines, edge, &self.store).ok_or(Unknown::OutOfReach)
    }

    fn crossed(&self, change: &Change, edge: Edge) -> Result<Crossed, Unknown> {
        if edge.rise.is_nan() || edge.rise < QUICKEST {
            return Err(Unknown::TooQuick);
        }
        self.returns.crossed(change, self.probe.stack(), edge)
    }

    fn lines(&self, change: &Change) -> Result<Lines<'static>, Unknown> {
        Ok(Lines {
            drive: if change.vias.len() == 1 { &[1.0] } else { &[1.0, -1.0] },
            ohms: self.ohms(change)?,
        })
    }

    fn lost(&self, change: &Change, edge: Edge) -> Result<Lost, Unknown> {
        let crossed = self.crossed(change, edge)?;
        let lines = self.lines(change)?;
        let first = self.between(&crossed.with_few_grounds(FEW_GROUNDS), &lines, edge);
        // Most places lose too little to matter, and this takes a quarter of the time.
        if let Ok(first) = first
            && !first.stands_out()
        {
            return Ok(Lost { least: 0.0, ..first });
        }
        self.between(&crossed, &lines, edge)
    }

    fn between(&self, crossed: &Crossed, lines: &Lines, edge: Edge) -> Result<Lost, Unknown> {
        let one = |planes: &Option<Planes>| lost(planes.as_ref(), lines, edge, &self.store).ok_or(Unknown::OutOfReach);
        Ok(Lost::between(one(&crossed.least)?, one(&crossed.most)?))
    }
}
