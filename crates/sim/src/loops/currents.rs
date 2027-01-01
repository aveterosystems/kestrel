//! The current that the solver found, as short straight pieces that a field can be added up from.
//!
//! Flat pieces lie on the squares of the grid. Each runs from the middle of one square to the middle of the next, and
//! half of it is kept at either end. That leaves the moment of the whole as it was, since its middle stays where it is.
//!
//! The solver takes all squares that a via goes through as one place, so its current ends at their edge. Here it goes on
//! to the middle of the via, as a loop that isn't closed would have a field that falls off too slowly.

use std::collections::HashMap;

use super::induction::Grid;
use super::network::{Barrel, End, Network, Seat, Sheet};
use super::sheets::Frame;

/// The current in all copper around a loop, for one ampere in it.
///
/// Lengths are in metres from [`Currents::corner`]: x and y as on the board, and depth down from the top copper.
#[derive(Clone, Debug, PartialEq)]
pub struct Currents {
    /// The middle of the first square, on the board in nanometres.
    pub corner: [f64; 2],
    /// Of a square.
    pub side: f64,
    /// Squares in a row.
    pub columns: usize,
    pub levels: Vec<Level>,
    pub upright: Vec<Upright>,
}

/// The current at one depth, square by square.
#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    pub depth: f64,
    /// Current times length along x and y, in ampere metres.
    pub squares: Vec<[f32; 2]>,
}

/// The current through a via, or between a part and the board.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Upright {
    pub at: [f64; 2],
    /// Where it starts and where it ends.
    pub depths: [f64; 2],
    pub amps: f64,
}

impl Currents {
    /// Takes in what the solver found, for one ampere where the loop is driven.
    pub(super) fn new(
        network: &Network,
        (sheets, seats, barrels): (&[Sheet], &[Seat], &[Barrel]),
        grid: &Grid,
        frame: &Frame,
        currents: &[f64],
    ) -> Self {
        let (flats, rest) = currents.split_at(network.flats.len());
        let (links, bars) = rest.split_at(network.links.len());
        let driven = links.iter().zip(&network.links);
        let driven = driven.filter(|(_, link)| seats[link.seat as usize].end == End::Driven);
        let whole: f64 = driven.map(|(current, _)| current).sum::<f64>().abs();
        let corner = frame.middle(0);
        let mut squares = vec![vec![[0.0f32; 2]; grid.columns * grid.rows]; grid.depths.len()];
        for (flat, current) in network.flats.iter().zip(flats) {
            let level = &mut squares[sheets[flat.sheet as usize].level];
            let next = flat.square as usize + if flat.down { grid.columns } else { 1 };
            for square in [flat.square as usize, next] {
                level[square][usize::from(flat.down)] += (current / whole * grid.side / 2.0) as f32;
            }
        }
        let mut left = left_over(network, seats, frame, currents);
        for barrel in barrels {
            let through = barrel.squares(frame);
            for &sheet in &barrel.sheets {
                for &square in &through {
                    let Some(amps) = left.remove(&(sheet, square)) else {
                        continue;
                    };
                    let from = frame.middle(square);
                    let level = &mut squares[sheets[sheet].level];
                    for end in [square, through[0]] {
                        let piece = &mut level[end as usize];
                        (0..2).for_each(|k| piece[k] += (amps / whole * (barrel.at[k] - from[k]) * 0.5e-9) as f32);
                    }
                }
            }
        }
        let depth = |sheet: usize| grid.depths[sheets[sheet].level];
        let metres = |at: [f64; 2]| [0, 1].map(|k| (at[k] - corner[k]) * 1e-9);
        // A link runs from the part to the board, which the seat it belongs to says.
        let links = network.links.iter().zip(links).map(|(link, current)| Upright {
            at: metres(frame.middle(link.square)),
            depths: seats[link.seat as usize].sheets.map(depth),
            amps: current / whole,
        });
        let bars = network.bars.iter().zip(bars).map(|(bar, current)| Upright {
            at: metres(bar.at),
            depths: bar.sheets.map(depth),
            amps: current / whole,
        });
        let levels = grid.depths.iter().zip(squares);
        let levels = levels.filter(|(_, squares)| squares.iter().any(|s| *s != [0.0; 2]));
        Self {
            corner,
            side: grid.side,
            columns: grid.columns,
            levels: levels.map(|(&depth, squares)| Level { depth, squares }).collect(),
            upright: links.chain(bars).collect(),
        }
    }

    /// Where the middle of a square is.
    pub(crate) fn middle(&self, square: usize) -> [f64; 2] {
        [square % self.columns, square / self.columns].map(|n| n as f64 * self.side)
    }

    /// The middle of the loop: that of all its current, wherever it runs to.
    pub fn centre(&self) -> [f64; 3] {
        let (mut sum, mut whole) = ([0.0; 3], 0.0);
        let mut add = |at: [f64; 3], much: f64| {
            sum.iter_mut().zip(at).for_each(|(s, v)| *s += v * much);
            whole += much;
        };
        for level in &self.levels {
            for (square, [x, y]) in level.squares.iter().enumerate().filter(|(_, s)| **s != [0.0; 2]) {
                let [column, row] = self.middle(square);
                add([column, row, level.depth], f64::from(x.hypot(*y)));
            }
        }
        for Upright { at, depths, amps } in &self.upright {
            let long = (depths[1] - depths[0]).abs();
            add([at[0], at[1], (depths[0] + depths[1]) / 2.0], amps.abs() * long);
        }
        sum.map(|v| if whole > 0.0 { v / whole } else { 0.0 })
    }
}

/// What comes into each square of each sheet and doesn't go on from there, in amperes. Only where a via is there is any.
fn left_over(network: &Network, seats: &[Seat], frame: &Frame, currents: &[f64]) -> HashMap<(usize, u32), f64> {
    let mut left: HashMap<(usize, u32), f64> = HashMap::new();
    let mut goes = |from: (usize, u32), to: (usize, u32), current: f64| {
        *left.entry(from).or_default() -= current;
        *left.entry(to).or_default() += current;
    };
    let (flats, rest) = currents.split_at(network.flats.len());
    for (flat, &current) in network.flats.iter().zip(flats) {
        let next = flat.square + if flat.down { frame.count[0] as u32 } else { 1 };
        goes((flat.sheet as usize, flat.square), (flat.sheet as usize, next), current);
    }
    for (link, &current) in network.links.iter().zip(rest) {
        let [part, board] = seats[link.seat as usize].sheets;
        goes((part, link.square), (board, link.square), current);
    }
    left
}
