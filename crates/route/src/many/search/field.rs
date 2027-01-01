//! What a search looks at and does not change.

use crate::many::bargain::gather::Pitch;
use crate::many::board::grid::Grid;
use crate::many::board::kept::Kept;
use crate::many::board::pours::Pours;
use crate::many::board::reach::Marks;
use crate::many::board::traffic::Traffic;
use crate::many::board::via_lines::ViaLines;
use crate::many::board::walls::Walls;
use crate::many::search::prices::Prices;

pub(in crate::many) struct Field<'a> {
    pub grid: &'a Grid,
    pub walls: &'a Walls,
    pub pours: &'a Pours,
    pub kept: &'a Kept,
    pub via_lines: &'a ViaLines,
    pub pitches: &'a [Pitch],
    pub rows: &'a [(i32, i32)],
    pub traffic: &'a Traffic,
    pub prices: &'a Prices,
    /// Where the net itself is, if it is still on the grid.
    pub own: Option<&'a Marks>,
}
