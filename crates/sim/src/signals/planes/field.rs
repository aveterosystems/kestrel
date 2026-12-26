//! The voltage between two planes, at any place that no barrel and no opening takes up.
//!
//! Away from the openings only the wave that is the same over the whole height is left, as the space is far thinner
//! than half a wave. The waves that leave the barrels in the end, which `barrels` finds for the loss, add up to it.
//! Close by an opening, within about the height of the space, there is more to the field than its mean over the
//! height, and this is that mean.

use super::barrels::{Barrels, Orders};
use super::bessel::Table;
#[cfg(test)]
use super::bessel::leaving;
use super::end::End;
use super::patterns::Size;
use super::scatter::{Lines, Scattering};
use super::store::Store;
use super::{Number, Planes, outwards};
use crate::impedance::LIGHT;
use rayon::prelude::*;
use std::f64::consts::PI;

/// The voltage between two planes at one frequency.
pub struct Field {
    /// How fast its waves fade.
    across: Number,
    /// Where waves come from, with the order and the strength of each.
    waves: Vec<([f64; 2], Orders)>,
    /// Where there is metal or an opening, and how far from its middle that goes.
    taken: Vec<([f64; 2], f64)>,
    end: Option<End>,
}

impl Field {
    /// For each space from the top, with a wave of one volt that comes in at the top of the signal via. `None` where
    /// the figures are beyond what can be worked out.
    pub fn between(planes: &Planes, hertz: Number, lines: &Lines, store: &Store) -> Option<Vec<Self>> {
        // The ordinary pattern alone by the ground vias leaves the voltage near them far off at 20 GHz and more.
        let joined = planes.joined(hertz, [Size::USED, Size::FIRST], store)?;
        let scattering = Scattering::of(planes, &joined.admittance(planes)?, lines)?;
        // A wave there is volts over the root of the impedance.
        let volt = 1.0 / lines.ohms[0].sqrt();
        let volts: Vec<Number> = scattering.volts.iter().map(|v| v * volt).collect();
        let strengths = joined.strengths(planes, &volts)?;
        let one = |upper: usize| {
            let (present, rounds) = planes.rounds(upper, &joined.patterns);
            let [above, below] = [upper, upper + 1].map(|plane| joined.starts(&rounds, &present, plane));
            let at = |place: &Option<usize>| place.map_or(Number::ZERO, |k| strengths[k]);
            // A field that points outwards in the lower opening lifts the upper plane, and one in the upper opening
            // pushes it down.
            let drive: Vec<Number> = above.iter().zip(&below).map(|(a, b)| at(a) - at(b)).collect();
            let wave = (hertz * 2.0 * PI / LIGHT).powi(2) * planes.gaps[upper].permittivity;
            let across = outwards(-wave);
            let leave = Barrels::new(&rounds, planes.end).waves(across, &drive)?;
            let mut waves: Vec<_> = leave.iter().map(|(b, all)| (rounds[*b].at, all.clone())).collect();
            if let Some(end) = &planes.end {
                // What the end sends back comes from the image of each barrel and turns the other way.
                let turned = |&(m, by): &(i32, Number)| (-m, by * end.turned(m, false));
                let image = |(b, all): &(usize, Vec<_>)| (end.image(rounds[*b].at), all.iter().map(turned).collect());
                waves.extend(leave.iter().map(image));
            }
            Some(Self {
                across,
                waves,
                taken: rounds.iter().map(|r| (r.at, r.edge())).collect(),
                end: planes.end,
            })
        };
        (0..planes.gaps.len()).map(one).collect()
    }

    /// By how many volts the upper plane is above the lower one. `None` in metal, in an opening and beyond the end.
    #[cfg(test)]
    pub fn volts(&self, at: [f64; 2]) -> Option<Number> {
        self.added_up(at, |m, way| leaving(m, self.across * way))
    }

    /// The same for many places, all within so many metres of the middle. `at` says where each one is.
    pub fn many_volts(&self, within: f64, count: usize, at: impl Fn(usize) -> [f64; 2] + Sync) -> Vec<Option<Number>> {
        let table = self.table(within);
        let one = |i: usize| self.added_up(at(i), |m, way| table.at(m, way));
        (0..count).into_par_iter().map(one).collect()
    }

    /// The waves around a barrel, for every distance between a source and a place so far from the middle.
    fn table(&self, within: f64) -> Table {
        let order = self
            .waves
            .iter()
            .flat_map(|(_, all)| all.iter().map(|w| w.0.abs()))
            .max();
        let nearest = self.taken.iter().map(|t| t.1).fold(f64::INFINITY, f64::min);
        let furthest = self.waves.iter().map(|(at, _)| at[0].hypot(at[1])).fold(0.0, f64::max);
        Table::new(self.across, order.unwrap_or(0), [nearest, furthest + within])
    }

    fn added_up(&self, at: [f64; 2], wave: impl Fn(i32, f64) -> Number) -> Option<Number> {
        let is_taken = |(middle, edge): &([f64; 2], f64)| (at[0] - middle[0]).hypot(at[1] - middle[1]) < *edge;
        let beyond = |end: &End| end.from(at) * end.from(self.taken[0].0) < 0.0;
        if self.taken.iter().any(is_taken) || self.end.as_ref().is_some_and(beyond) {
            return None;
        }
        let from_one = |(from, all): &([f64; 2], Orders)| -> Number {
            let (x, y) = (at[0] - from[0], at[1] - from[1]);
            let (way, turn) = (x.hypot(y), Number::new(x, y) / x.hypot(y));
            all.iter().map(|&(m, by)| by * wave(m.abs(), way) * turn.powi(m)).sum()
        };
        Some(self.waves.iter().map(from_one).sum())
    }
}
