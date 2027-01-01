//! The copper around a loop as small pieces that carry current, and the places where they meet.

use std::collections::HashMap;

use super::induction::Grid;
use super::kernel::{MEAN_DISTANCE, strip, tubes};
use super::sheets::Frame;
use crate::copper::Outlines;
use crate::sets::Sets;

/// Copper on one level that is one piece as far as it touches.
#[derive(Clone)]
pub(super) struct Sheet {
    /// A place in [`Grid::depths`].
    pub level: usize,
    pub outlines: Outlines,
}

/// The barrel of a plated hole, or a wire.
pub(super) struct Barrel {
    /// In nanometres.
    pub at: [f64; 2],
    /// In metres.
    pub radius: f64,
    /// The sheets it goes through, as places in the list of sheets, from the top. It passes by those without copper
    /// there, as a via has no ring on a layer where nothing joins it.
    pub sheets: Vec<usize>,
}

impl Barrel {
    /// The squares it goes through, the one in its middle first.
    pub(super) fn squares(&self, frame: &Frame) -> Vec<u32> {
        let radius = self.radius * 1e9;
        let around = (radius / frame.side).ceil() as i64;
        let steps = (-around..=around).flat_map(move |x| (-around..=around).map(move |y| [x, y]));
        let mut near: Vec<(f64, u32)> = steps
            .filter_map(|step| {
                let place = [0, 1].map(|k| (self.at[k] + step[k] as f64 * frame.side).round() as i64);
                let square = frame.square_at(ecad_model::Point::new(place[0], place[1]))?;
                let middle = frame.middle(square);
                let off = (middle[0] - self.at[0]).hypot(middle[1] - self.at[1]);
                (step == [0, 0] || off < radius).then_some((off, square))
            })
            .collect();
        near.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        near.into_iter().map(|(_, square)| square).collect()
    }
}

/// The piece of a barrel from one sheet that it joins to the next.
#[derive(Clone, Copy, Debug)]
pub(super) struct Bar {
    pub at: [f64; 2],
    pub radius: f64,
    pub sheets: [usize; 2],
}

/// Where a flat part sits on a pad: every square of the two sheets there is joined.
pub(super) struct Seat {
    /// The sheet of the part, and that of the board under it.
    pub sheets: [usize; 2],
    pub pad: Outlines,
    /// The part, as a place in the list of those in the loop.
    pub part: usize,
    pub end: End,
}

/// What the current does at a seat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    Enters,
    Leaves,
    /// It leaves, and is driven here.
    Driven,
}

/// A piece of flat copper from the middle of one square to that of the next.
#[derive(Clone, Copy, Debug)]
pub(super) struct Flat {
    pub sheet: u32,
    pub square: u32,
    pub down: bool,
    /// The share of the square that is copper.
    pub width: f64,
}

/// A piece between a part and the board.
#[derive(Clone, Copy, Debug)]
pub(super) struct Link {
    /// A place in the list of seats.
    pub seat: u32,
    pub square: u32,
}

/// All pieces, first the flat ones, then the links and then the bars.
pub(super) struct Network {
    pub flats: Vec<Flat>,
    pub links: Vec<Link>,
    pub bars: Vec<Bar>,
    /// The two places each piece joins, along its current.
    pub ends: Vec<[u32; 2]>,
    /// Henries of each piece by itself.
    pub own: Vec<f64>,
    /// How many places there are.
    pub places: usize,
}

impl Network {
    /// `upright` is how far the parts are above the board, in metres.
    pub(super) fn new(
        grid: &Grid,
        frame: &Frame,
        sheets: &[Sheet],
        barrels: &[Barrel],
        seats: &[Seat],
        upright: f64,
    ) -> Self {
        let mut places = Places::default();
        let mut flats = vec![];
        for (number, sheet) in sheets.iter().enumerate() {
            for opening in frame.openings(&sheet.outlines) {
                let next = opening.square + if opening.down { frame.count[0] as u32 } else { 1 };
                let flat = Flat {
                    sheet: number as u32,
                    square: opening.square,
                    down: opening.down,
                    width: opening.width,
                };
                flats.push((flat, [places.of(number, opening.square), places.of(number, next)]));
            }
        }
        let sets = places.joined_by(frame, barrels);
        let one = |mut sets: Sets, count: usize| -> Vec<u32> { (0..count as u32).map(|i| sets.find(i)).collect() };
        let stands_for = one(sets, places.count());
        let mut new = Self {
            flats: vec![],
            links: vec![],
            bars: vec![],
            ends: vec![],
            own: vec![],
            places: places.count(),
        };
        for (flat, ends) in flats {
            let ends = ends.map(|end| stands_for[end as usize]);
            // Inside a barrel there is nothing to spread over.
            if ends[0] != ends[1] {
                new.flats.push(flat);
                new.ends.push(ends);
                new.own.push(strip(grid.side, flat.width * grid.side));
            }
        }
        let own = tubes([0.0, upright], [0.0, upright], MEAN_DISTANCE * grid.side);
        for (number, seat) in seats.iter().enumerate() {
            for square in frame.squares_in(&seat.pad) {
                let ends = seat.sheets.map(|sheet| places.known(sheet, square));
                if let [Some(part), Some(board)] = ends {
                    new.links.push(Link {
                        seat: number as u32,
                        square,
                    });
                    new.ends.push([part, board].map(|end| stands_for[end as usize]));
                    new.own.push(own);
                }
            }
        }
        for barrel in barrels {
            let under = |&sheet: &usize| Some((sheet, places.under(frame, sheet, barrel)?));
            let joined: Vec<(usize, u32)> = barrel.sheets.iter().filter_map(under).collect();
            for &[upper, lower] in joined.array_windows() {
                let depths = [upper, lower].map(|(sheet, _)| grid.depths[sheets[sheet].level]);
                new.bars.push(Bar {
                    at: barrel.at,
                    radius: barrel.radius,
                    sheets: [upper.0, lower.0],
                });
                new.ends.push([upper, lower].map(|(_, end)| stands_for[end as usize]));
                new.own.push(tubes(depths, depths, barrel.radius));
            }
        }
        new
    }
}

/// The squares of each sheet that have copper, numbered as they come.
#[derive(Default)]
struct Places(HashMap<(usize, u32), u32>);

impl Places {
    fn of(&mut self, sheet: usize, square: u32) -> u32 {
        let next = self.0.len() as u32;
        *self.0.entry((sheet, square)).or_insert(next)
    }

    fn known(&self, sheet: usize, square: u32) -> Option<u32> {
        self.0.get(&(sheet, square)).copied()
    }

    fn count(&self) -> usize {
        self.0.len()
    }

    /// The square of a sheet in the middle of a barrel, or one it touches.
    fn under(&self, frame: &Frame, sheet: usize, barrel: &Barrel) -> Option<u32> {
        self.touched(frame, sheet, barrel).next()
    }

    /// The squares of a sheet that a barrel goes through, the one in its middle first.
    fn touched(&self, frame: &Frame, sheet: usize, barrel: &Barrel) -> impl Iterator<Item = u32> {
        let squares = barrel.squares(frame).into_iter();
        squares.filter_map(move |square| self.known(sheet, square))
    }

    /// The squares that a barrel goes through are one place.
    fn joined_by(&self, frame: &Frame, barrels: &[Barrel]) -> Sets {
        let mut sets = Sets::new(self.count());
        for barrel in barrels {
            for &sheet in &barrel.sheets {
                let all: Vec<u32> = self.touched(frame, sheet, barrel).collect();
                all.windows(2).for_each(|two| sets.join(two[0], two[1]));
            }
        }
        sets
    }
}
