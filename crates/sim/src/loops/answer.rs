//! The loop on finer grids until its figure holds still.

use std::collections::BTreeMap;

use ecad_model::{Board, LayerId, NetId, Point, Rect, mm, to_mm};

use super::currents::Currents;
use super::induction::{Grid, Induction};
use super::laying::{ABOVE, Laid, around};
use super::moment::length;
use super::network::{End, Network, Seat};
use super::sheets::Frame;
use super::spreading::{Spread, spread};
use super::{CapacitorResult, Loop, LoopMap, LoopResult, LoopSquare};
use crate::control::Control;
use crate::setup::Setup;
use crate::stack::{Stack, unfilled, with_holes};
use crate::{Failure, Problem};

/// The finest squares, in millimetres.
/// What is said when no capacitor is joined to the switches. Decoupling says it in its own words.
pub(crate) const NOT_JOINED: &str =
    "The input capacitors aren't joined to the switches. Finish their tracks, then run again.";
const FINEST: f64 = 0.1;
/// No more squares than this along a side of the grid, whatever that makes of them.
const MOST: usize = 400;
/// Copper this far around the pads is taken in at least, in millimetres, and as far as the loop is long.
const ROOM: f64 = 5.0;
/// The figures of textbook formulas are met to within this share on squares of 0.1 mm, so no answer claims less.
const PROVEN: f64 = 0.03;

/// Every barrel acts on every other one, so more of them than this would need gigabytes.
// shortcut: a loop among more vias than this isn't solved, take the far ones together when a real board needs it
const MOST_BARS: usize = 20_000;

/// Works out the inductance of a loop. The board has to have its copper areas filled.
pub fn inductance(board: &Board, setup: &Setup, asked: &Loop, control: &Control) -> Result<LoopResult, Failure> {
    // The work is many short pieces, and handing each over from a thread outside the pool takes longer than it.
    rayon::scope(|_| solved(board, setup, asked, control))
}

fn solved(board: &Board, setup: &Setup, asked: &Loop, control: &Control) -> Result<LoopResult, Failure> {
    let board = &with_holes(board, setup);
    let stack = Stack::new(board, setup).map_err(Failure::Problems)?;
    let pads = ready(board, asked).map_err(Failure::Problems)?;
    let long = (pads.max.x - pads.min.x).max(pads.max.y - pads.min.y);
    let around = long.max(mm(ROOM));
    let area = pads.grown(around);
    control.now("Reading the copper")?;
    let laid = Laid::new(board, &stack, area);
    let side = side_of(area);
    let mut coarse = Solving::new(&laid, area, 2.0 * side);
    let mut fine = Solving::new(&laid, area, side);
    control.now("Following the current")?;
    let every: Vec<usize> = (0..asked.capacitors.len()).collect();
    let rough = coarse.solve(board, asked, &every, control)?;
    let all = fine.solve(board, asked, &every, control)?;
    let (Some(rough), Some(all)) = (rough, all) else {
        return Err(Failure::Problems(vec![Problem {
            text: NOT_JOINED.into(),
            at: Some(Point::new((pads.min.x + pads.max.x) / 2, (pads.min.y + pads.max.y) / 2)),
        }]));
    };
    let currents = [&all, &rough].map(|solved| solved.currents.clone());
    let [area, rough_area] = currents.each_ref().map(|c| length(c.moment()));
    let mut capacitors = vec![];
    for one in every {
        let alone = match asked.capacitors.len() {
            1 => Some(all.spread.henries),
            // The rough grid, put right by what it was off for all of them, is within the error and much quicker.
            _ => match coarse.solve(board, asked, &[one], control)? {
                Some(found) => Some(found.spread.henries * all.spread.henries / rough.spread.henries),
                // A narrow track can get lost on it.
                None => fine
                    .solve(board, asked, &[one], control)?
                    .map(|found| found.spread.henries),
            },
        };
        let share = all.share(asked.switches.len() + one);
        capacitors.push(CapacitorResult { share, alone });
    }
    Ok(LoopResult {
        henries: all.spread.henries,
        capacitors,
        error: (rough.spread.henries / all.spread.henries - 1.0).abs().max(PROVEN),
        area,
        area_error: (rough_area / area - 1.0).abs().max(PROVEN),
        square_mm: to_mm(side as i64),
        maps: all.maps(&laid, &fine.frame),
        currents,
        // The last level is that of parts on the bottom.
        thickness: laid.depths[laid.depths.len() - 2],
        around: around as f64 * 1e-9,
    })
}

/// The box around the pads of a loop, once its copper is there to be read.
fn ready(board: &Board, asked: &Loop) -> Result<Rect, Vec<Problem>> {
    let nets = nets_of(board, asked);
    let problems: Vec<Problem> = nets.iter().flat_map(|&net| unfilled(board, Some(net))).collect();
    if !problems.is_empty() {
        return Err(problems);
    }
    let pads = around(board, asked.switches.iter().chain(&asked.capacitors));
    if pads.is_empty() || asked.switches.is_empty() || asked.capacitors.is_empty() {
        return Err(vec![Problem::new("The loop has no pads on this board.")]);
    }
    Ok(pads)
}

/// The nets that the current of a loop runs on.
fn nets_of(board: &Board, asked: &Loop) -> Vec<NetId> {
    let mut nets: Vec<NetId> = vec![];
    for passed in asked.switches.iter().chain(&asked.capacitors) {
        let pads = passed.enters.iter().chain(&passed.leaves);
        nets.extend(pads.filter_map(|&pad| Some(board.footprints.get(passed.part)?.pads.get(pad)?.net)));
    }
    nets.sort_unstable();
    nets.dedup();
    nets
}

/// The side of the squares for an area, in nanometres.
fn side_of(area: Rect) -> f64 {
    let long = (area.max.x - area.min.x).max(area.max.y - area.min.y) as f64;
    (long / MOST as f64).max(FINEST * 1e6)
}

/// A grid over the copper, made ready.
struct Solving<'a> {
    laid: &'a Laid,
    grid: Grid,
    frame: Frame,
    induction: Induction,
}

/// The current in a loop with some of its capacitors.
struct Solved {
    network: Network,
    seats: Vec<Seat>,
    spread: Spread,
    currents: Currents,
}

impl<'a> Solving<'a> {
    fn new(laid: &'a Laid, area: Rect, side: f64) -> Self {
        let count = [area.max.x - area.min.x, area.max.y - area.min.y].map(|v| (v as f64 / side).ceil() as usize);
        let grid = Grid {
            columns: count[0],
            rows: count[1],
            side: side * 1e-9,
            depths: laid.depths.clone(),
        };
        Self {
            laid,
            frame: Frame {
                corner: [area.min.x as f64, area.min.y as f64],
                side,
                count,
            },
            induction: Induction::new(grid.clone(), ABOVE),
            grid,
        }
    }

    fn solve(
        &mut self,
        board: &Board,
        asked: &Loop,
        capacitors: &[usize],
        control: &Control,
    ) -> Result<Option<Solved>, Failure> {
        let (sheets, seats) = self.laid.with_parts(board, asked, capacitors);
        let network = Network::new(&self.grid, &self.frame, &sheets, &self.laid.barrels, &seats, ABOVE);
        if network.bars.len() > MOST_BARS {
            let text =
                "Too many vias around this loop. Move its input capacitors closer to the switches, then run again.";
            return Err(Failure::Problems(vec![Problem::new(text)]));
        }
        let spread = spread(&network, &mut self.induction, &self.grid, &sheets, &seats, control)?;
        Ok(spread.map(|spread| Solved {
            currents: Currents::new(
                &network,
                (&sheets, &seats, &self.laid.barrels),
                &self.grid,
                &self.frame,
                &spread.currents,
            ),
            network,
            seats,
            spread,
        }))
    }
}

impl Solved {
    /// The share of the current that a part carries, by its place among those of the loop.
    fn share(&self, part: usize) -> f64 {
        let is_ours = |seat: &Seat| seat.part == part && seat.end == End::Enters;
        (self.through(is_ours) / self.through(|seat| seat.end == End::Driven)).abs()
    }

    /// The current through some seats.
    fn through(&self, is_ours: impl Fn(&Seat) -> bool) -> f64 {
        let currents = &self.spread.currents[self.network.flats.len()..];
        let links = self.network.links.iter().zip(currents);
        let ours = links.filter(|(link, _)| is_ours(&self.seats[link.seat as usize]));
        ours.map(|(_, current)| current).sum()
    }

    /// The current on each layer of the board, for one ampere in the loop.
    fn maps(&self, laid: &Laid, frame: &Frame) -> Vec<LoopMap> {
        let whole = self.through(|seat| seat.end == End::Driven).abs();
        // What enters each square across its left and upper side, and what leaves it on the others.
        let mut squares: BTreeMap<(u32, u32), [f64; 2]> = BTreeMap::new();
        for (flat, current) in self.network.flats.iter().zip(&self.spread.currents) {
            let next = flat.square + if flat.down { frame.count[0] as u32 } else { 1 };
            for square in [flat.square, next] {
                squares.entry((flat.sheet, square)).or_default()[usize::from(flat.down)] += current / 2.0;
            }
        }
        let mut maps: BTreeMap<LayerId, LoopMap> = BTreeMap::new();
        for ((sheet, square), [across, down]) in squares {
            // The plates of the parts come after the copper of the board.
            let Some(&(net, layer)) = laid.on.get(sheet as usize) else {
                continue;
            };
            let map = maps.entry(layer).or_insert_with(|| LoopMap {
                layer,
                side: frame.side,
                squares: vec![],
            });
            map.squares.push(LoopSquare {
                net,
                min: frame.middle(square).map(|v| v - frame.side / 2.0),
                density: across.hypot(down) / whole / (frame.side * 1e-6),
            });
        }
        maps.into_values().collect()
    }
}
