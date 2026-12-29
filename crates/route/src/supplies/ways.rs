//! The cheapest way for an area from the copper it has to a pad that it lacks: wide, straight and off what is needed by
//! others.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use super::cells::{Cell, Cells};

const SIDES: [Cell; 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
/// What a turn costs, in steps, as each is a corner of the outline.
const TURN: u32 = 40;
/// What a step costs with all the room there could be. Others count in tenths of it.
const STEP: u32 = 10;
/// Added where parts of others have their pins.
const UNDER_PART: u32 = 15;

/// What the ways go by.
pub(super) struct Field<'a> {
    pub free: &'a Cells,
    /// The steps from each cell to one that isn't free.
    pub deep: &'a [i32],
    /// What each cell costs besides, in tenths of a step, as others need it.
    pub dear: &'a [u32],
    pub under_parts: &'a Cells,
    /// So far from the nearest thing the middle of the area wants to be, in cells.
    pub wanted: i32,
}

impl Field<'_> {
    fn price(&self, cell: Cell) -> u32 {
        let place = self.free.sheet.place(cell);
        let deep = self.deep[place];
        let lacking = (self.wanted - deep).max(0) as u32 * 2 * STEP / self.wanted.max(1) as u32;
        let under = if self.under_parts.has(cell) { UNDER_PART } else { 0 };
        STEP + lacking + under + self.dear[place]
    }

    /// The cells from the first of `to` back to one of `from`, if there is a way of at most so many steps.
    pub fn way(&self, from: &Cells, to: &Cells, most: usize) -> Option<Vec<Cell>> {
        let sheet = self.free.sheet;
        let mut costs = vec![u32::MAX; sheet.len() * 4];
        let mut came = vec![u32::MAX; sheet.len() * 4];
        let mut open = BinaryHeap::new();
        for cell in from.all().filter(|&cell| self.free.has(cell)) {
            for way in 0..4 {
                let state = sheet.place(cell) * 4 + way;
                costs[state] = 0;
                open.push(Reverse((0, state)));
            }
        }
        while let Some(Reverse((cost, state))) = open.pop() {
            if cost > costs[state] {
                continue;
            }
            let (cell, way) = (sheet.cell(state / 4), state % 4);
            if to.has(cell) {
                return Some(back(sheet, &came, state)).filter(|way| way.len() <= most);
            }
            for (next, (dx, dy)) in SIDES.into_iter().enumerate().filter(|(next, _)| (next + 2) % 4 != way) {
                let there = (cell.0 + dx, cell.1 + dy);
                if !self.free.has(there) {
                    continue;
                }
                let turn = if next == way { 0 } else { TURN };
                let (state_there, cost) = (sheet.place(there) * 4 + next, cost + turn + self.price(there));
                if cost < costs[state_there] {
                    costs[state_there] = cost;
                    came[state_there] = state as u32;
                    open.push(Reverse((cost, state_there)));
                }
            }
        }
        None
    }
}

fn back(sheet: super::cells::Sheet, came: &[u32], mut state: usize) -> Vec<Cell> {
    let mut way = vec![sheet.cell(state / 4)];
    while came[state] != u32::MAX {
        state = came[state] as usize;
        way.push(sheet.cell(state / 4));
    }
    way
}
