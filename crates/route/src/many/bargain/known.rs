//! Ways that nets have already, from a go or a pass before. The next one starts from them, and they may still move.

use std::collections::BTreeMap;
use std::sync::Arc;

use ecad_model::NetId;

use crate::many::bargain::rounds::Net;
use crate::many::board::grid::Grid;
use crate::many::board::ground::Ground;
use crate::many::search::way::Way;

#[derive(Default)]
pub(in crate::many) struct Known {
    /// The grid that they are on. On another they say nothing.
    grid: Option<Arc<Grid>>,
    ways: BTreeMap<NetId, Vec<Way>>,
    /// Whether they are of a first round, in which nets still lie across each other.
    pub is_rough: bool,
}

impl Known {
    /// Those of the nets that are whole, if they are among the `wanted`.
    pub fn new(ground: &Ground, nets: &[Net], wanted: impl Fn(NetId) -> bool) -> Self {
        let whole = ground.lines.iter().zip(nets).filter(|(_, net)| net.open.is_empty());
        let ways = whole.map(|(line, net)| (line.own.net, net.ways.clone()));
        Self {
            grid: Some(ground.grid.clone()),
            ways: ways.filter(|(net, ways)| !ways.is_empty() && wanted(*net)).collect(),
            is_rough: false,
        }
    }

    /// What a first round gives. Laid again it would be the same, but for nets that got more freedom.
    pub fn rough(ground: &Ground, nets: &[Net]) -> Self {
        Self {
            is_rough: true,
            ..Self::new(ground, nets, |_| true)
        }
    }

    pub fn is_empty(&self) -> bool {
        self.ways.is_empty()
    }

    pub fn has(&self, net: NetId) -> bool {
        self.ways.contains_key(&net)
    }

    /// The ways of a line, if they are on the same grid.
    pub fn of(&self, ground: &Ground, n: usize) -> Option<&Vec<Way>> {
        let is_same = self.grid.as_ref() == Some(&ground.grid);
        self.ways.get(&ground.lines[n].own.net).filter(|_| is_same)
    }
}
