//! How whole the ground of a board is: what runs on the ground layer, the cuts that makes in it, and how far the
//! return currents have to go round them.
//!
//! The return current of a fast edge runs in the ground right under its track, where the loop is smallest, and a slot
//! sends it round the end of the slot (Johnson and Graham, *High-Speed Digital Design*, 1993, ch. 5; Bogatin,
//! *Signal and Power Integrity — Simplified*, 3rd ed., 2018, on the return path). None of them, nor TI's or Analog
//! Devices' notes, gives a length that is safe, so nothing here passes or fails. The figures compare layouts.
//!
//! - `grid`: the board as squares; `regions`: squares that hang together
//! - `copper`: the ground as squares, and the vias that join its layers
//! - `runs`: tracks of other nets on the ground layer; `cuts`: the openings in its copper
//! - `nets`: which nets carry signals or supplies
//! - `ways`: the shortest way through the ground
//! - `bare`: where a signal has no ground under it; `returns`: how far its current goes round
//! - `supplies`: how far that of a supply goes
//! - `places`: ways between places all over the board
//! - `words`: all of it in a line or two

mod bare;
mod copper;
mod cuts;
mod grid;
mod nets;
mod places;
mod regions;
mod returns;
mod runs;
mod supplies;
mod ways;
mod words;

use std::collections::HashMap;

use ecad_connect::ground_layers;
use ecad_model::{Board, LayerId, MM, NetId, Nm, Point};
use ecad_rules::BoardEdge;
use rayon::prelude::*;

use copper::Copper;
use cuts::Openings;
use nets::Nets;
use returns::Under;
pub use ways::Way;
pub use words::lines;

/// How whole the ground of a board is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ground {
    /// The layers that serve as ground. Empty if there is none.
    pub layers: Vec<LayerId>,
    /// Whether they have copper. Without it only the runs are known.
    pub is_filled: bool,
    /// Tracks of other nets on them, the longest first.
    pub runs: Vec<Run>,
    /// Openings in their copper, the longest first.
    pub cuts: Vec<Cut>,
    /// How much longer the ways through the ground are than straight ones, on average between places all over the board:
    /// 0 for a whole ground and 0.1 for ways a tenth longer. It doesn't depend on what the nets are, so it compares
    /// any two layouts.
    pub longer: f64,
    /// The nets whose current has to go round something on its way back, the worst first.
    pub returns: Vec<Return>,
}

/// Tracks of one net on a ground layer, joined end to end.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub net: NetId,
    pub layer: LayerId,
    pub length: Nm,
    pub ends: [Point; 2],
}

/// An opening in the ground with nothing but ground round it.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    pub layer: LayerId,
    /// The two places in it that are farthest apart, and how far that is.
    pub ends: [Point; 2],
    pub length: Nm,
    /// The nets whose copper is in it, those with the longest tracks first. None for a hole or a rule area.
    pub nets: Vec<NetId>,
}

/// A net and the places where its return current has to go round something.
#[derive(Clone, Debug, PartialEq)]
pub struct Return {
    pub net: NetId,
    /// Whether it is a supply. Its current is followed from part to part, and that of a signal along its tracks.
    pub is_supply: bool,
    /// The worst first. There is at least one.
    pub detours: Vec<Detour>,
}

/// A stretch where a return current can't go the way it would in a whole ground.
#[derive(Clone, Debug, PartialEq)]
pub struct Detour {
    /// The middle of the stretch, or for a supply the middle of the cut on it.
    pub at: Point,
    pub layer: LayerId,
    /// The way it would go: right under the track of a signal, or straight between two parts on a supply.
    pub over: Vec<Point>,
    pub straight: Nm,
    /// How much longer the loop is for it: the way it goes less the straight one, and twice any track with ground under
    /// it that it leaves to go round two cuts at once. None if no ground joins the two ends.
    pub extra: Option<Nm>,
    pub way: Option<Way>,
    /// The longest cut on the stretch, in [`Ground::cuts`]. None beyond the edge of the ground.
    pub cut: Option<usize>,
}

impl Ground {
    /// Looks at a board as it is, with its areas as they are filled.
    pub fn of(board: &Board) -> Self {
        let layers = ground_layers(board);
        let mut runs: Vec<Run> = layers.iter().flat_map(|&layer| runs::runs(board, layer)).collect();
        runs.sort_by_key(|run| -run.length);
        let mut found = Self {
            is_filled: layers.iter().any(|&layer| is_filled(board, layer)),
            layers,
            runs,
            ..Self::default()
        };
        if found.is_filled {
            found.look_for_ways(board);
        }
        found
    }

    fn look_for_ways(&mut self, board: &Board) {
        let edge = BoardEdge::new(board);
        let copper = Copper::new(board, &edge);
        let is_ours = |n: &usize| self.layers.contains(&copper.layers[*n]);
        let layers: Vec<usize> = (0..copper.layers.len()).filter(is_ours).collect();
        let openings: Vec<Openings> = layers
            .par_iter()
            .map(|&layer| Openings::new(board, &edge, &copper, layer))
            .collect();
        let numbered = openings.iter().enumerate().flat_map(|(n, openings)| {
            let cuts = openings.cuts(&copper.grid, copper.layers[layers[n]]);
            (0..).zip(cuts).map(move |(opening, cut)| ((n, opening), cut))
        });
        let mut numbered: Vec<((usize, u32), Cut)> = numbered.collect();
        numbered.sort_by_key(|(name, cut)| (-cut.length, *name));
        let places = numbered.iter().enumerate();
        let places: HashMap<_, _> = places.map(|(n, (name, cut))| (*name, (n, cut.length))).collect();
        let steps = copper.layers.len().max(2) as Nm - 1;
        let under = Under {
            board,
            copper: &copper,
            layers: &layers,
            openings: &openings,
            cuts: &places,
            apart: board.thickness / steps,
        };
        let nets = Nets::new(board);
        let signals = nets.signals.par_iter().map(|&net| under.signal_back(net, nets.on(net)));
        let supplies = nets
            .supplies
            .par_iter()
            .map(|&net| under.supply_back(net, nets.on(net)));
        self.returns = signals.chain(supplies).flatten().collect();
        self.returns
            .sort_by_key(|back| (!back.is_cut_off(), -back.extra(), back.net));
        self.longer = under.longer();
        self.cuts = numbered.into_iter().map(|(_, cut)| cut).collect();
    }

    /// How much further all return currents together go than they would in a whole ground. It compares layouts of one
    /// board: there is no limit for it, and it says nothing of how strong or how quick those currents are.
    pub fn extra(&self) -> Nm {
        self.returns.iter().map(Return::extra).sum()
    }
}

/// Ground areas with less clearance than this seldom join the rings round neighbouring vias to a cut.
const TIGHT: Nm = MM / 4;

/// The widest clearance of the areas that make a ground layer, if it is wide enough for vias close together to cut the
/// ground between them.
pub fn wide_clearance(board: &Board) -> Option<Nm> {
    let layers = ground_layers(board);
    let grounds = board.zones.iter().filter(|zone| {
        zone.keepout.is_none()
            && !zone.teardrop
            && copper::is_ground_net(board, zone.net)
            && layers.iter().any(|layer| zone.layers.contains(*layer))
    });
    grounds
        .map(|zone| zone.clearance)
        .max()
        .filter(|clearance| *clearance > TIGHT)
}

impl Return {
    fn new(net: NetId, is_supply: bool, mut detours: Vec<Detour>) -> Option<Self> {
        detours.sort_by_key(|detour| -detour.extra.unwrap_or(Nm::MAX));
        (!detours.is_empty()).then_some(Self {
            net,
            is_supply,
            detours,
        })
    }

    /// How much further its current goes at all places together, as far as there is a way.
    pub fn extra(&self) -> Nm {
        self.detours.iter().filter_map(|detour| detour.extra).sum()
    }

    /// Whether there is a place where its current has no way back through the ground at all.
    pub fn is_cut_off(&self) -> bool {
        self.detours.iter().any(|detour| detour.extra.is_none())
    }
}

impl Detour {
    /// The area between the stretch and the way back, in square millimetres. A narrow slot has next to none, however
    /// far the current goes round it, so the length says more.
    pub fn area(&self) -> Option<f64> {
        let mut ring = self.over.clone();
        ring.extend(self.way.as_ref()?.points.iter().rev());
        Some(ecad_rules::shape::twice_area(&ring).abs() / 2e12)
    }
}

fn is_filled(board: &Board, layer: LayerId) -> bool {
    let fills = board.zones.iter().filter(|zone| copper::is_ground_net(board, zone.net));
    fills.flat_map(|zone| &zone.fills).any(|fill| fill.layer == layer)
}
