//! The copper of one net as lines that an edge can be sent down.
//!
//! A [`Route`] is made of the tracks as the impedance solver has cut them, and of the barrels between their layers. It
//! holds branches, stubs and loops as they are drawn. A net that is no line anywhere is refused with the reason.
//!
//! - `strands`: the tracks, as lines that one can go along
//! - `islands`: pads, vias and small drawn copper
//! - `touching`: where all of those touch
//! - `lines`: the stretches from one meeting of copper to the next
//! - `playing`: an edge sent down them, with what hangs on the pins
//! - `buffers`: pins that have IBIS models, and the resistance of the copper for the edge
//! - `series`: which resistor at a driver with a model meets the receivers' thresholds soonest

mod buffers;
mod islands;
mod lines;
mod playing;
mod series;
mod strands;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_real;
#[cfg(test)]
mod tests_series;
mod touching;

use std::collections::HashSet;

use ecad_model::{Board, LayerId, NetId, Nm, Point};

use crate::impedance::{AlongNet, Stackup};
pub use buffers::{Buffered, Buffers};
use islands::What;
pub use playing::{Played, Wiring};
pub use series::{SERIES, Tried, recommend, verdicts};
use strands::Strand;
use touching::{Spot, Web};

/// Why an edge cannot be followed down a net.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NoRoute {
    /// A part of the net is a copper area, or drawn copper that is too large to be one place.
    Area,
    /// Nothing carries the current back along so many nanometres of track, which is too much to go by its neighbours.
    NoReturn(f64),
    /// The edge is quicker than what this was checked for.
    TooQuick,
    /// No track leaves the pin that drives.
    NoTrack,
    /// The work was stopped.
    Stopped,
}

/// A length of copper with one impedance: of a track, or of a barrel, which begins and ends at the same point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    /// Of a track they are the same. A barrel goes from the first to the second.
    pub layers: [LayerId; 2],
    pub from: Point,
    pub to: Point,
    /// Nothing for a barrel.
    pub width: Nm,
    /// Seconds from one end to the other.
    pub delay: f64,
    pub ohms: f64,
    /// In series from one end to the other, at each of [`RESISTANCE_HERTZ`](crate::impedance::RESISTANCE_HERTZ).
    /// Nothing where the impedance is assumed.
    pub resistance: [f64; 4],
    /// Whether it has no figure of its own, and has that of the copper next to it.
    pub is_assumed: bool,
}

impl Stretch {
    /// Nanometres along the board, which is nothing for a barrel.
    pub fn length(&self) -> f64 {
        self.from.distance(self.to)
    }
}

/// Stretches in a row, from one meeting of copper to the next.
#[derive(Clone, Debug)]
pub struct Line {
    pub ends: [usize; 2],
    pub stretches: Vec<Stretch>,
}

/// A pad of a part that is joined to the net.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pin {
    /// Places in [`Board::footprints`] and in the pads of that part.
    pub part: usize,
    pub pad: usize,
    pub at: Point,
    place: usize,
}

/// The copper of a net between its pins.
#[derive(Clone, Debug)]
pub struct Route {
    places: usize,
    pub lines: Vec<Line>,
    /// One for each number of a pad on a part, however many pads have it.
    pub pins: Vec<Pin>,
}

impl Route {
    /// `along` is what the impedance solver says of the net's tracks.
    pub fn new(board: &Board, stack: &Stackup, net: NetId, along: &AlongNet) -> Result<Self, NoRoute> {
        let islands = islands::islands(board, net).ok_or(NoRoute::Area)?;
        let strands = Strand::all(along);
        let mut web = Web::new(&strands, &islands);
        let mut pins: Vec<Pin> = vec![];
        for (spot, at) in web.spots.iter().enumerate() {
            let Spot::Island(island, layer) = *at else { continue };
            let What::Pad(part, pad) = islands[island].what else {
                continue;
            };
            let pads = &board.footprints[part].pads;
            let is_known = |pin: &Pin| pin.part == part && pads[pin.pad].number == pads[pad].number;
            if islands[island].pin == Some(layer) && !pins.iter().any(is_known) {
                pins.push(Pin {
                    part,
                    pad,
                    at: islands[island].middle,
                    place: spot,
                });
            }
        }
        pins.iter_mut().for_each(|pin| pin.place = web.place(pin.place));
        pins.sort_by_key(|pin| (pin.part, pin.pad));
        let fixed: HashSet<usize> = pins.iter().map(|pin| pin.place).collect();
        let lines = lines::lines(&strands, &mut web, stack, &fixed)?;
        Ok(Self {
            places: web.spots.len(),
            lines,
            pins,
        })
    }

    /// The pins that copper joins to one of them, itself among them.
    pub fn joined_to(&self, pin: usize) -> Vec<bool> {
        let reached = self.reached(self.pins[pin].place);
        self.pins.iter().map(|other| reached[other.place]).collect()
    }

    /// The places that can be reached from one of them.
    fn reached(&self, from: usize) -> Vec<bool> {
        let mut reached = vec![false; self.places];
        reached[from] = true;
        let mut before = 0;
        // Each round goes one line further at least.
        loop {
            for Line { ends: [a, b], .. } in &self.lines {
                let any = reached[*a] || reached[*b];
                (reached[*a], reached[*b]) = (any, any);
            }
            let count = reached.iter().filter(|r| **r).count();
            if count == before {
                return reached;
            }
            before = count;
        }
    }
}
