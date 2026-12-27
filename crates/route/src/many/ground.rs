//! What all goes at a task share: the grid, what is in the way on it, and what is to be joined.

use std::sync::Arc;

use ecad_connect::Connectivity;
use ecad_model::{LayerId, NetId, Point, Rect};
use ecad_rules::BoardEdge;
use ecad_rules::shape::pad_centre;

use super::brushes::Brushes;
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

impl Ground {
    pub fn new(world: &Arc<World>, joined: &Connectivity, nets: &[NetId], layers: Vec<LayerId>) -> Self {
        let board = world.board();
        let edge = BoardEdge::new(board);
        let sides = edge.sides().flat_map(|&(a, b)| [a, b]);
        let edge = Some(Rect::around(sides)).filter(|bounds| !bounds.is_empty() && edge.is_whole());
        let pads = board.footprints.iter().flat_map(|part| {
            let own = part.pads.iter().filter(|pad| nets.contains(&pad.net));
            own.map(|pad| pad_centre(pad, &part.place))
        });
        let pads: Vec<Point> = pads.collect();
        let grid = Arc::new(Grid::new(grid::bounds(board, edge), &pads, layers));
        let brushes = Brushes::new(world, nets, &grid.layers);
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
