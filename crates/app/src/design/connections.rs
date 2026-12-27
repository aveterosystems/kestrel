//! What the board's copper joins, and what is still to route.

use std::{collections::HashSet, sync::Arc};

use ecad_connect::{Connectivity, ItemId, Length, Line};
use ecad_model::{Board, NetId, Point};
use ecad_render::{Pulled, Ratsnest};
use rayon::prelude::*;

/// What is joined on a board. It takes too long to work out for the interface to wait.
pub(crate) struct Connections {
    /// Kept whole, so that an edit has little to work out again, and checks can take loose ends and shorts from it.
    pub state: Connectivity,
    /// How many connections are still to route.
    pub missing: usize,
    /// The routed length of each net.
    lengths: Vec<Length>,
    /// The nets whose connections are not drawn.
    hidden: HashSet<NetId>,
    /// The connections still to route, ready to draw.
    pub ratsnest: Arc<Ratsnest>,
}

impl Connections {
    /// `state` has to be up to date with the board.
    pub(crate) fn new(state: Connectivity, board: &Board) -> Self {
        let nets = (0..board.nets.len() as u32).map(NetId);
        let hidden = nets.filter(|net| board.routing_of(*net).is_some_and(|own| own.hides_ratsnest));
        let mut connections = Self {
            missing: state.missing(),
            lengths: (0..board.nets.len() as u32)
                .into_par_iter()
                .map(|net| state.length_of(NetId(net)))
                .collect(),
            hidden: hidden.collect(),
            ratsnest: Arc::default(),
            state,
        };
        connections.ratsnest = Arc::new(Ratsnest::new(connections.joins()));
        connections
    }

    /// The connections still to route, but for those of nets that hide theirs.
    pub(crate) fn drawn(&self) -> impl Iterator<Item = Line> {
        self.state.lines().filter(|line| !self.hidden.contains(&line.net))
    }

    /// The same as nets and places.
    pub(crate) fn joins(&self) -> impl Iterator<Item = (NetId, Point, Point)> {
        self.drawn().map(plain)
    }

    /// The same with the lines apart that end on something that is being moved, and is `by` from its place. They are
    /// kept as from there, so that they can follow it until all this has been worked out for the next step.
    pub(crate) fn pulled(mut self, moves: impl Fn(ItemId) -> bool, by: Point) -> Self {
        let end = |end: ecad_connect::End| {
            if moves(end.item) {
                (end.at - by, true)
            } else {
                (end.at, false)
            }
        };
        let (pulled, still): (Vec<Line>, Vec<Line>) =
            self.drawn().partition(|l| moves(l.from.item) || moves(l.to.item));
        let pulled = pulled.into_iter().map(|l| Pulled {
            net: l.net,
            ends: [end(l.from), end(l.to)],
        });
        self.ratsnest = Arc::new(Ratsnest::new(still.into_iter().map(plain)).with_pulled(pulled.collect()));
        self
    }

    /// How many connections of a net are still to route.
    pub(crate) fn missing_on(&self, net: NetId) -> usize {
        self.state.missing_on(net)
    }

    #[cfg(test)]
    pub(crate) fn open_nets(&self) -> usize {
        let nets = (0..self.lengths.len() as u32).map(NetId);
        nets.filter(|net| self.missing_on(*net) > 0).count()
    }

    /// How long the tracks and vias of a net are.
    pub(crate) fn length_of(&self, net: NetId) -> Length {
        self.lengths.get(net.0 as usize).copied().unwrap_or_default()
    }
}

fn plain(line: Line) -> (NetId, Point, Point) {
    (line.net, line.from.at, line.to.at)
}
