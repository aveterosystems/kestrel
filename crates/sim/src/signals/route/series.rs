//! Which resistor in series at a driver with an IBIS model: each one tried on both edges, and the one that meets
//! every receiver's thresholds soonest.

use std::sync::atomic::AtomicBool;

use rayon::prelude::*;

use super::{Buffers, NoRoute, Played, Route, Wiring};
use crate::signals::{Thresholds, Verdict};

/// No resistor, and the E24 values from 10 to 100 Ω (IEC 60063).
pub const SERIES: [f64; 26] = [
    0.0, 10.0, 11.0, 12.0, 13.0, 15.0, 16.0, 18.0, 20.0, 22.0, 24.0, 27.0, 30.0, 33.0, 36.0, 39.0, 43.0, 47.0, 51.0,
    56.0, 62.0, 68.0, 75.0, 82.0, 91.0, 100.0,
];

/// What one resistor does.
#[derive(Clone, Debug, PartialEq)]
pub struct Tried {
    pub ohms: f64,
    /// On the rising edge and on the falling one: each receiving pin with a model, and what the edge did there.
    pub edges: [Vec<(usize, Verdict)>; 2],
}

impl Tried {
    /// Whether both edges meet the thresholds at every receiver.
    pub fn meets(&self) -> bool {
        self.edges.iter().flatten().all(|(_, verdict)| verdict.meets)
    }

    /// Seconds from the driver beginning to switch until the last receiver has switched, on the slower edge.
    pub fn delay(&self) -> f64 {
        let last = |(_, verdict): &(usize, Verdict)| verdict.crossings.map_or(f64::INFINITY, |[_, far]| far);
        self.edges.iter().flatten().map(last).fold(0.0, f64::max)
    }
}

impl Route {
    /// Every resistor of [`SERIES`] at a driver with a model. Each is a run of its own, so they go side by side.
    pub fn try_series(&self, wiring: &Wiring, stop: &AtomicBool) -> Result<Vec<Tried>, NoRoute> {
        let Some(buffers) = &wiring.buffers else {
            return Ok(vec![]);
        };
        let runs: Vec<(f64, bool)> = SERIES.iter().flat_map(|&ohms| [(ohms, true), (ohms, false)]).collect();
        let verdicts: Result<Vec<Vec<(usize, Verdict)>>, NoRoute> = runs
            .par_iter()
            .map(|&(series, is_rising)| {
                let buffers = Buffers {
                    series,
                    is_rising,
                    ..buffers.clone()
                };
                self.judge(
                    &Wiring {
                        buffers: Some(buffers),
                        ..wiring.clone()
                    },
                    stop,
                )
            })
            .collect();
        let verdicts = verdicts?;
        let tried = verdicts.chunks(2).zip(SERIES).map(|(pair, ohms)| Tried {
            ohms,
            edges: [pair[0].clone(), pair[1].clone()],
        });
        Ok(tried.collect())
    }

    /// One edge at every receiving pin with a model.
    pub fn judge(&self, wiring: &Wiring, stop: &AtomicBool) -> Result<Vec<(usize, Verdict)>, NoRoute> {
        Ok(verdicts(&self.play(wiring, stop)?, wiring))
    }
}

/// What an edge that was played did at every receiving pin with a model.
pub fn verdicts(played: &Played, wiring: &Wiring) -> Vec<(usize, Verdict)> {
    let Some(buffers) = &wiring.buffers else {
        return vec![];
    };
    let receivers = buffers
        .pins
        .iter()
        .filter(|b| b.pin != wiring.driver && b.model.kind.receives());
    let verdict = |buffered: &super::Buffered| {
        let (volts, first, step) = played.volts_at_pin(buffered.pin)?;
        let thresholds = Thresholds::of(&buffered.model, buffers.corner);
        Some((buffered.pin, thresholds.judge(volts, first, step, played.levels())))
    };
    receivers.filter_map(verdict).collect()
}

/// The resistor that meets every threshold with the least delay, if one does.
pub fn recommend(tried: &[Tried]) -> Option<usize> {
    let meeting = tried.iter().enumerate().filter(|(_, tried)| tried.meets());
    meeting
        .min_by(|a, b| a.1.delay().total_cmp(&b.1.delay()))
        .map(|(at, _)| at)
}
