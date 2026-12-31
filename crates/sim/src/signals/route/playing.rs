//! An edge sent down a route, with what hangs on its pins.

use std::sync::atomic::AtomicBool;

use super::{Buffers, NoRoute, Route, buffers};
use crate::signals::waves::{self, Driver, Load, Network, Part, Reading, Run};
use crate::signals::{Edge, QUICKEST};

/// A wave does not tell apart what it crosses within a sixth of its rise: H. Johnson and M. Graham, High-Speed Digital
/// Design, 1993, section 1.3. Copper without a figure of its own may be that long.
const SHORT: f64 = 1.0 / 6.0;

/// What drives a route and what its other pins hold. Pins are places in [`Route::pins`].
#[derive(Clone, Debug, PartialEq)]
pub struct Wiring {
    pub driver: usize,
    /// Of the driver, with any resistor in series at its pin.
    pub ohms: f64,
    pub edge: Edge,
    /// For some pins the resistance to ground, if there is one, and the farads.
    pub loads: Vec<(usize, Option<f64>, f64)>,
    /// Pins with IBIS models. A model on the driver's pin drives instead of `ohms` and `edge`.
    pub buffers: Option<Buffers>,
}

/// An edge from its first moment until all is quiet.
#[derive(Clone, Debug)]
pub struct Played {
    run: Run,
    /// For each line of the route which one it is for the solver. `None` if copper does not join it to the driver.
    lines: Vec<Option<usize>>,
    /// The pins that copper joins to the driver, which are the ones that have figures.
    pub joined: Vec<usize>,
}

impl Route {
    /// Works out where the edge is at every moment. This takes from a millisecond to about a second.
    pub fn play(&self, wiring: &Wiring, stop: &AtomicBool) -> Result<Played, NoRoute> {
        let edge = self.edge(wiring);
        let wiring = &Wiring { edge, ..wiring.clone() };
        if wiring.edge.rise.is_nan() || wiring.edge.rise < QUICKEST {
            return Err(NoRoute::TooQuick);
        }
        if let Some(length) = self.unknown(SHORT * wiring.edge.long_rise()) {
            return Err(NoRoute::NoReturn(length));
        }
        let reached = self.reached(self.pins[wiring.driver].place);
        let joined: Vec<usize> = (0..self.pins.len()).filter(|&p| reached[self.pins[p].place]).collect();
        let (network, lines) = self.network(wiring, &reached);
        // Where there are only vias between pads, no track gives them an impedance.
        let mut parts = network.lines.iter().flat_map(|line| &line.parts);
        if !parts.any(|part| part.ohms > 0.0) {
            return Err(NoRoute::NoTrack);
        }
        let places: Vec<usize> = joined.iter().map(|&p| self.pins[p].place).collect();
        let run = waves::run(&network, &places, stop).ok_or(NoRoute::Stopped)?;
        Ok(Played { run, lines, joined })
    }

    /// The length of the first track in a row that has no figures of its own and takes longer than so many seconds.
    fn unknown(&self, seconds: f64) -> Option<f64> {
        let rows = |line: &'_ super::Line| {
            let rows = line.stretches.chunk_by(|a, b| a.is_assumed == b.is_assumed);
            let long = rows.filter(|row| row[0].is_assumed);
            let sums = long.map(|row| {
                (
                    row.iter().map(|s| s.delay).sum::<f64>(),
                    row.iter().map(|s| s.length()).sum(),
                )
            });
            sums.filter(|(delay, length)| *delay > seconds && *length > 0.0)
                .map(|(_, length)| length)
                .next()
        };
        self.lines.iter().find_map(rows)
    }

    /// The lines that can be reached, for the solver, and which of them each line of the route is.
    pub(super) fn network(&self, wiring: &Wiring, reached: &[bool]) -> (Network, Vec<Option<usize>>) {
        let mut lines = vec![];
        let mut numbers = vec![];
        for line in &self.lines {
            if !reached[line.ends[0]] {
                numbers.push(None);
                continue;
            }
            numbers.push(Some(lines.len()));
            let part = |s: &super::Stretch| Part {
                delay: s.delay,
                ohms: s.ohms,
                resistance: buffers::at_knee(s.resistance, wiring.edge),
            };
            lines.push(waves::Line {
                ends: line.ends,
                parts: line.stretches.iter().map(part).collect(),
            });
        }
        let load = |&(pin, ohms, farads): &(usize, Option<f64>, f64)| Load {
            place: self.pins[pin].place,
            ohms,
            farads,
        };
        let loads = wiring.loads.iter().map(load).filter(|load| reached[load.place]);
        let network = Network {
            places: self.places,
            lines,
            driver: Driver {
                place: self.pins[wiring.driver].place,
                ohms: wiring.ohms,
                edge: wiring.edge,
            },
            loads: loads.collect(),
            dies: self.dies(wiring, reached),
        };
        (network, numbers)
    }
}

impl Played {
    /// How many moments there is a picture of.
    pub fn moments(&self) -> usize {
        self.run.pictures.len()
    }

    /// When a picture was taken, in seconds after the middle of the driver's edge.
    pub fn seconds(&self, moment: f64) -> f64 {
        self.run.first + self.run.every * moment
    }

    /// The voltage at every spot in one picture, as a share of where the signal comes to rest.
    pub fn picture(&self, moment: usize) -> &[f32] {
        &self.run.pictures[moment]
    }

    /// Where the voltage some way down a line of the route is found in a picture: a spot, and how far from there to
    /// the next one. `None` if the edge never gets to that line.
    pub fn spot(&self, line: usize, share: f64) -> Option<(u32, f32)> {
        Some(self.run.spot(self.lines[line]?, share))
    }

    /// The voltage at a pin in every picture, and the figures there.
    pub fn at_pin(&self, pin: usize) -> Option<(&[f32], Reading)> {
        let at = self.joined.iter().position(|&joined| joined == pin)?;
        Some((&self.run.traces[at], self.run.readings[at]))
    }

    /// Where the signal comes to rest, as a share of the driver's own step.
    pub fn level(&self) -> f64 {
        self.run.level
    }

    /// With IBIS models, the volts at a pin at every step: from so many seconds after the driver began to switch,
    /// so many seconds apart.
    pub fn volts_at_pin(&self, pin: usize) -> Option<(&[f32], f64, f64)> {
        let at = self.joined.iter().position(|&joined| joined == pin)?;
        Some((self.run.fine.get(at)?, self.run.first, self.run.step))
    }

    /// With IBIS models, the volts everything rests at before the edge and after it.
    pub fn levels(&self) -> [f64; 2] {
        self.run.levels
    }

    /// Whether it was quiet in the end, or still ringing when it was given up.
    pub fn is_quiet(&self) -> bool {
        self.run.quiet
    }
}
