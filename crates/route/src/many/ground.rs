//! What all goes at a task share: the grid, what is in the way on it, and what is to be joined.

use std::collections::BTreeMap;
use std::sync::Arc;

use ecad_connect::Connectivity;
use ecad_model::{LayerId, NetId, Nm, Point, Rect};
use ecad_rules::BoardEdge;
use ecad_rules::shape::pad_centre;

use super::brushes::{Brushes, Freedom};
use super::grid::{self, Grid};
use super::pours::Pours;
use super::task::{Line, lines};
use super::traffic::Reaches;
use super::walls::Walls;
use crate::world::World;

pub(super) struct Ground {
    pub grid: Arc<Grid>,
    pub brushes: Brushes,
    pub walls: Walls,
    pub reaches: Arc<Reaches>,
    pub pours: Pours,
    pub lines: Vec<Line>,
}

/// So many steps are at least between the middles of two tracks side by side, so that hardly any room is lost.
const STEPS_APART: Nm = 8;
/// So many steps are at least across a pad.
const STEPS_ACROSS: Nm = 4;

impl Ground {
    pub fn new(
        world: &Arc<World>,
        joined: &Connectivity,
        nets: &[NetId],
        layers: Vec<LayerId>,
        freedom: &BTreeMap<NetId, Freedom>,
    ) -> Self {
        let board = world.board();
        let edge = BoardEdge::new(board);
        let sides = edge.sides().flat_map(|&(a, b)| [a, b]);
        let edge = Some(Rect::around(sides)).filter(|bounds| !bounds.is_empty() && edge.is_whole());
        let parts = board.footprints.iter();
        let pads = parts.flat_map(|part| part.pads.iter().map(move |pad| (pad, &part.place)));
        let own = pads.filter(|(pad, _)| nets.contains(&pad.net));
        let least_pad = own.clone().map(|(pad, _)| pad.size.0.min(pad.size.1)).min();
        let pads: Vec<Point> = own.map(|(pad, place)| pad_centre(pad, place)).collect();
        let brushes = Brushes::new(world, nets, &layers, freedom);
        let finest = (brushes.closest(world, &layers) / STEPS_APART).min(least_pad.unwrap_or(0) / STEPS_ACROSS);
        let grid = Arc::new(Grid::new(grid::bounds(board, edge), finest, &pads, layers));
        let walls = Walls::new(world, &grid, &brushes);
        let reaches = Arc::new(Reaches::new(world, &grid, &brushes));
        let mut pours = Pours::default();
        let lines = lines(world.rules(), joined, &grid, &brushes, &walls, &mut pours);
        Self {
            grid,
            brushes,
            walls,
            reaches,
            pours,
            lines,
        }
    }
}
