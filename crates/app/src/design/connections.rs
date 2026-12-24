//! What the board's copper joins, and what is still to route.

use std::sync::Arc;

use ecad_connect::{Connectivity, Length};
use ecad_model::{Board, NetId};
use ecad_render::Ratsnest;
use rayon::prelude::*;

/// What is joined on a board. It takes too long to work out for the interface to wait.
pub(crate) struct Connections {
    /// Kept whole, so that an edit has little to work out again, and checks can take loose ends and shorts from it.
    pub state: Connectivity,
    /// How many connections are still to route, and on how many nets.
    pub missing: usize,
    pub open_nets: usize,
    /// The routed length of each net.
    lengths: Vec<Length>,
    /// The connections still to route, ready to draw.
    pub ratsnest: Arc<Ratsnest>,
}

impl Connections {
    /// `state` has to be up to date with the board.
    pub(crate) fn new(state: Connectivity, board: &Board) -> Self {
        let nets = || (0..board.nets.len() as u32).map(NetId);
        let lines = state.lines().map(|line| (line.net, line.from.at, line.to.at));
        Self {
            missing: state.missing(),
            open_nets: nets().filter(|&net| state.missing_on(net) > 0).count(),
            lengths: (0..board.nets.len() as u32)
                .into_par_iter()
                .map(|net| state.length_of(NetId(net)))
                .collect(),
            ratsnest: Arc::new(Ratsnest::new(lines)),
            state,
        }
    }

    /// How many connections of a net are still to route.
    pub(crate) fn missing_on(&self, net: NetId) -> usize {
        self.state.missing_on(net)
    }

    /// How long the tracks and vias of a net are.
    pub(crate) fn length_of(&self, net: NetId) -> Length {
        self.lengths.get(net.0 as usize).copied().unwrap_or_default()
    }
}
