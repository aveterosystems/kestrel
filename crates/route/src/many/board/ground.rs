//! What all goes at a task share: the grid, what is in the way on it, and what is to be joined.

use std::collections::BTreeMap;
use std::sync::Arc;

use ecad_connect::Connectivity;
use ecad_model::{Board, LayerId, NetId, Nm, Pad, Point, Rect};
use ecad_rules::BoardEdge;
use ecad_rules::shape::pad_centre;

use crate::many::bargain::gather::{Pitch, pitches, rows};
use crate::many::board::grid::{self, Grid};
use crate::many::board::kept::Kept;
use crate::many::board::pours::Pours;
use crate::many::board::reach::Reaches;
use crate::many::board::via_lines::ViaLines;
use crate::many::board::walls::Walls;
use crate::many::nets::groups::Groups;
use crate::many::nets::passing::Passing;
use crate::many::nets::task::{Line, lines};
use crate::many::widths::brushes::{Brushes, Freedom};
use crate::many::widths::trunks::Trunks;
use crate::world::World;

pub(in crate::many) struct Ground {
    pub grid: Arc<Grid>,
    pub brushes: Brushes,
    pub walls: Walls,
    pub reaches: Arc<Reaches>,
    /// How far apart the tracks of a bundle are, for each track brush.
    pub pitches: Vec<Pitch>,
    /// How far apart the vias of a row are, straight and slanted, for each kind of via.
    pub rows: Vec<(i32, i32)>,
    pub pours: Pours,
    pub kept: Kept,
    pub via_lines: ViaLines,
    pub lines: Vec<Line>,
    pub trunks: Trunks,
    pub groups: Arc<Groups>,
    /// Whether tracks go slantwise while nets bargain, where that is shorter.
    pub is_plain: bool,
}

/// What nets are asked for beside being joined.
#[derive(Clone, Copy, Default)]
pub(in crate::many) struct Asked<'a> {
    pub passing: &'a [Passing],
    pub trunks: &'a [NetId],
    pub groups: &'a [Vec<NetId>],
    pub is_plain: bool,
}

/// So many steps are at least between the middles of two tracks side by side, so that hardly any room is lost.
const STEPS_APART: Nm = 8;
/// So many steps are at least across a pad.
const STEPS_ACROSS: Nm = 4;
/// With so much more room beside it than a track needs, a pad can be left beside its middle as well.
const SPARE: Nm = 50_000;

impl Ground {
    pub fn new(
        world: &Arc<World>,
        joined: &Connectivity,
        nets: &[NetId],
        layers: Vec<LayerId>,
        asked: Asked,
        freedom: &BTreeMap<NetId, Freedom>,
    ) -> Self {
        let board = world.board();
        let edge = BoardEdge::new(board);
        let sides = edge.sides().flat_map(|&(a, b)| [a, b]);
        let edge = Some(Rect::around(sides)).filter(|bounds| !bounds.is_empty() && edge.is_whole());
        let parts = board.footprints.iter();
        let own = parts.flat_map(|part| &part.pads).filter(|pad| nets.contains(&pad.net));
        let least_pad = own.map(|pad| pad.size.0.min(pad.size.1)).min();
        let trunks = Trunks::new(board, &layers, asked.trunks);
        let brushes = Brushes::new(world, nets, &layers, (freedom, &trunks));
        let closest = brushes.closest(world, &layers);
        let finest = (closest / STEPS_APART).min(least_pad.unwrap_or(0) / STEPS_ACROSS);
        let lines_of_pads = lines_of_pads(board, nets, closest + SPARE);
        let grid = Arc::new(Grid::new(grid::bounds(board, edge), finest, &lines_of_pads, layers));
        let walls = Walls::new(world, &grid, &brushes);
        let reaches = Arc::new(Reaches::new(world, &grid, &brushes));
        let mut pours = Pours::default();
        let lines = lines(
            world.rules(),
            joined,
            &grid,
            &brushes,
            &walls,
            asked.passing,
            &mut pours,
        );
        let kept = Kept::new(board, &grid);
        let pitches = pitches(world, &grid, &brushes);
        let rows = rows(world, &grid, &brushes);
        let via_lines = match asked.is_plain {
            true => ViaLines::default(),
            false => via_lines(board, &grid, &brushes, &rows),
        };
        Self {
            grid,
            brushes,
            walls,
            reaches,
            pitches,
            rows,
            pours,
            kept,
            via_lines,
            lines,
            trunks,
            groups: Arc::new(Groups::new(asked.groups)),
            is_plain: asked.is_plain,
        }
    }
}

/// For the kind of via that most nets have.
fn via_lines(board: &Board, grid: &Grid, brushes: &Brushes, rows: &[(i32, i32)]) -> ViaLines {
    let usual = brushes.vias.iter().zip(rows).max_by_key(|(via, _)| via.nets.len());
    usual.map_or_else(ViaLines::default, |(via, &(apart, _))| {
        ViaLines::new(board, grid, via.drill.size, apart)
    })
}

/// The columns and rows with the middles of pads on them. Where pads have others nearer than `room` beside them, a
/// track may only get out along their middle, so then it is those alone.
fn lines_of_pads(board: &Board, nets: &[NetId], room: Nm) -> [Vec<Nm>; 2] {
    let (mut all, mut tight) = (<[Vec<Nm>; 2]>::default(), <[Vec<Nm>; 2]>::default());
    for part in board.footprints.iter() {
        let pads = part.pads.iter().map(|pad| (pad, pad_centre(pad, &part.place)));
        let pads: Vec<(&Pad, Point)> = pads.collect();
        for (pad, at) in pads.iter().filter(|(pad, _)| nets.contains(&pad.net)) {
            let has_near = |is_level: bool| {
                pads.iter().any(|(other, to)| {
                    let half = other.size.0.min(other.size.1) / 2;
                    let is_near = other.net != pad.net && at.distance(*to) < (room + half) as f64;
                    is_near && ((to.x - at.x).abs() > (to.y - at.y).abs()) == is_level
                })
            };
            for (n, line) in [at.x, at.y].into_iter().enumerate() {
                all[n].push(line);
                if has_near(n == 0) {
                    tight[n].push(line);
                }
            }
        }
    }
    for (tight, all) in tight.iter_mut().zip(all) {
        if tight.is_empty() {
            *tight = all;
        }
    }
    tight
}
