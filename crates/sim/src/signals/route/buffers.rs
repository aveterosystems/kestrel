//! Pins that have IBIS models, and the resistance of the copper at the frequency an edge holds most.

use std::sync::Arc;

use super::{Route, Wiring};
use crate::ibis::{Buffer, Corner, Die, Model, Switching};
use crate::impedance::RESISTANCE_HERTZ;
use crate::signals::Edge;
use crate::signals::waves::FINE;

/// The frequency an edge holds most is half over its rise from 10 to 90 %: H. Johnson and M. Graham, High-Speed
/// Digital Design, 1993, section 1.1.
const KNEE: f64 = 0.5;

/// A pin with an IBIS model.
#[derive(Clone, Debug)]
pub struct Buffered {
    /// A place in [`Route::pins`].
    pub pin: usize,
    pub model: Arc<Model>,
    /// Resistance and inductance between its die and its pin, and capacitance at the pin.
    pub package: [f64; 3],
}

/// The same model is the same one shared: a model holds `NaN` for the figures it doesn't give, which never equal
/// themselves.
impl PartialEq for Buffered {
    fn eq(&self, other: &Self) -> bool {
        self.pin == other.pin && Arc::ptr_eq(&self.model, &other.model) && self.package == other.package
    }
}

/// The pins of a route that have IBIS models, and how they are asked.
#[derive(Clone, Debug, PartialEq)]
pub struct Buffers {
    pub pins: Vec<Buffered>,
    pub corner: Corner,
    /// Of a driver with a model: whether it rises or falls.
    pub is_rising: bool,
    /// Ohms of a resistor between the pin of a driver with a model and the track.
    pub series: f64,
}

impl Buffers {
    /// The switching of the driver, if it has a model that can drive.
    fn switching(&self, driver: usize) -> Option<(&Buffered, Switching)> {
        let buffered = self.pins.iter().find(|b| b.pin == driver)?;
        let buffer = Buffer::new(&buffered.model, self.corner);
        let switching = Switching::new(&buffered.model, &buffer, self.corner, self.is_rising)?;
        Some((buffered, switching))
    }
}

impl Route {
    /// The edge the time steps are made for: that of a driver with a model, or the one asked for.
    pub(super) fn edge(&self, wiring: &Wiring) -> Edge {
        let switching = wiring.buffers.as_ref().and_then(|b| b.switching(wiring.driver));
        switching.map_or(wiring.edge, |(_, switching)| Edge::from_10_to_90(long_rise(&switching)))
    }

    /// A die for every pin with a model that copper joins to the driver. The time steps are those of the edge.
    pub(super) fn dies(&self, wiring: &Wiring, reached: &[bool]) -> Vec<(usize, Die)> {
        let Some(buffers) = &wiring.buffers else { return vec![] };
        let step = wiring.edge.long_rise() / FINE;
        let die = |buffered: &Buffered| {
            let place = self.pins.get(buffered.pin)?.place;
            let buffer = Buffer::new(&buffered.model, buffers.corner);
            let is_driver = buffered.pin == wiring.driver;
            let switching = is_driver
                .then(|| buffers.switching(wiring.driver))
                .flatten()
                .map(|(_, s)| s);
            let series = if is_driver { buffers.series } else { 0.0 };
            let die = Die::new(buffer, switching, buffered.package, step).with_series(series);
            reached[place].then_some((place, die))
        };
        buffers.pins.iter().filter_map(die).collect()
    }
}

/// Ohms in series at the knee of an edge, read between the frequencies they are given at on scales of ten.
pub(super) fn at_knee(resistance: [f64; 4], edge: Edge) -> f64 {
    let hertz = (KNEE / edge.long_rise()).clamp(RESISTANCE_HERTZ[0], RESISTANCE_HERTZ[3]);
    let at = RESISTANCE_HERTZ.partition_point(|f| *f <= hertz).clamp(1, 3);
    let share = (hertz / RESISTANCE_HERTZ[at - 1]).log10() / (RESISTANCE_HERTZ[at] / RESISTANCE_HERTZ[at - 1]).log10();
    let (low, high) = (resistance[at - 1], resistance[at]);
    if low <= 0.0 || high <= 0.0 {
        return low + (high - low) * share;
    }
    (low.ln() + (high.ln() - low.ln()) * share).exp()
}

/// How long the pullup or the pulldown takes from 10 to 90 % of the way, whichever moves the most.
fn long_rise(switching: &Switching) -> f64 {
    const MOMENTS: usize = 1000;
    let times: Vec<f64> = (0..=MOMENTS)
        .map(|n| switching.end() * n as f64 / MOMENTS as f64)
        .collect();
    let shares: Vec<(f64, f64)> = times.iter().map(|&t| switching.at(t)).collect();
    let one = |of: &dyn Fn(usize) -> f64| {
        let (from, to) = (of(0), of(MOMENTS));
        let crossing = |share: f64| {
            let level = from + (to - from) * share;
            (0..=MOMENTS)
                .find(|&n| (of(n) - level) * (to - from) >= 0.0)
                .map(|n| times[n])
        };
        let seconds = crossing(0.9)
            .zip(crossing(0.1))
            .map_or(0.0, |(late, early)| late - early);
        (seconds, (to - from).abs())
    };
    let up = one(&|n| shares[n].0);
    let down = one(&|n| shares[n].1);
    let (seconds, _) = if up.1 >= down.1 { up } else { down };
    seconds.max(f64::MIN_POSITIVE)
}
