//! The voltage between two planes, at any place that no barrel and no opening takes up.
//!
//! Away from the openings only the wave that is the same over the whole height is left, as the space is far thinner
//! than half a wave. The waves that leave the barrels in the end, which `barrels` finds for the loss, add up to it.
//! Close by an opening, within about the height of the space, there is more to the field than its mean over the
//! height, and this is that mean.

use super::barrels::Barrels;
use super::bessel::leaving;
use super::end::End;
use super::patterns::Size;
use super::scatter::{Lines, Scattering};
use super::store::Store;
use super::{Number, Planes, outwards};
use crate::impedance::LIGHT;
use std::f64::consts::PI;

/// The voltage between two planes at one frequency.
pub struct Field {
    /// How fast its waves fade.
    across: Number,
    /// Waves by where they come from, their order and their strength.
    waves: Vec<([f64; 2], i32, Number)>,
    /// Where there is metal or an opening, and how far from its middle that goes.
    taken: Vec<([f64; 2], f64)>,
    end: Option<End>,
}

impl Field {
    /// For each space from the top, with a wave of one volt that comes in at the top of the signal via. `None` where
    /// the figures are beyond what can be worked out.
    pub fn between(planes: &Planes, hertz: Number, lines: &Lines, store: &Store) -> Option<Vec<Self>> {
        let joined = planes.joined(hertz, Size::USED, store)?;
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
            let waves = Barrels::new(&rounds, planes.end).waves(across, &drive)?;
            let mut all: Vec<_> = waves.iter().map(|&(b, m, by)| (rounds[b].at, m, by)).collect();
            if let Some(end) = &planes.end {
                // What the end sends back comes from the image of each barrel and turns the other way.
                let image =
                    |&(b, m, by): &(usize, i32, Number)| (end.image(rounds[b].at), -m, by * end.turned(m, false));
                all.extend(waves.iter().map(image));
            }
            Some(Self {
                across,
                waves: all,
                taken: rounds.iter().map(|r| (r.at, r.edge())).collect(),
                end: planes.end,
            })
        };
        (0..planes.gaps.len()).map(one).collect()
    }

    /// By how many volts the upper plane is above the lower one. `None` in metal, in an opening and beyond the end.
    pub fn volts(&self, at: [f64; 2]) -> Option<Number> {
        let is_taken = |(middle, edge): &([f64; 2], f64)| (at[0] - middle[0]).hypot(at[1] - middle[1]) < *edge;
        let beyond = |end: &End| end.from(at) * end.from(self.taken[0].0) < 0.0;
        if self.taken.iter().any(is_taken) || self.end.as_ref().is_some_and(beyond) {
            return None;
        }
        let wave = |(from, m, by): &([f64; 2], i32, Number)| {
            let (x, y) = (at[0] - from[0], at[1] - from[1]);
            by * leaving(*m, self.across * x.hypot(y)) * Number::cis(f64::from(*m) * y.atan2(x))
        };
        Some(self.waves.iter().map(wave).sum())
    }
}
