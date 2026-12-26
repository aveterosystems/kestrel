//! The edge of a signal, and how much of it is left when it has gone past.
//!
//! At one frequency a wave has been there for ever, and what it loses depends on echoes from vias a long
//! way off. An edge is over before those come back, and what comes later is no part of it. So the edge is
//! followed in time. The one meant here rises as the sum of a bell curve, and its slope is that curve:
//! exp(−t²/2σ²), with the energy ∫exp(−t²/σ²)dt. docs/RETURN_PATHS.md derives what follows.

use std::f64::consts::{PI, SQRT_2};

use super::planes::Number;
use crate::impedance::LIGHT;

/// How many σ such an edge takes from 20 to 80 % of its height: 2·√2·erfinv(0.6).
const RISE: f64 = 1.683_242;
/// The same from 10 to 90 %: 2·√2·erfinv(0.8).
const LONG_RISE: f64 = 2.563_103;
/// Between the angular frequencies that are added up, in 1/σ. The sum repeats itself after 2π/STEP.
const STEP: f64 = 0.4;
/// Past this many steps there is less than 0.001 % of the energy.
const STEPS: usize = 8;
/// So many follow an edge to its last echoes. What is left out grows with time, as the fading is made up for.
const LONG_STEPS: usize = 12;
/// All is worked out for a signal that fades by this much in each σ, and made up for afterwards. What
/// comes a whole repetition late, and does not belong here, is then felt by less than a thousandth.
const FADING: f64 = 0.5;
/// The slope of the edge is over this many σ after its middle, even if a via holds it up.
const OVER: f64 = 4.0;
/// Between the moments that are added up, in σ.
const MOMENT: f64 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    /// Seconds from 20 to 80 % of its height, as IBIS models state it.
    pub rise: f64,
}

/// One of the frequencies that an edge is made of.
struct Part {
    /// In radians for each σ, with how fast it fades.
    turn: Number,
    share: Number,
    hertz: Number,
}

impl Edge {
    /// From the seconds that the same edge takes from 10 to 90 %, as many data sheets state it.
    pub const fn from_10_to_90(seconds: f64) -> Self {
        Self {
            rise: seconds * RISE / LONG_RISE,
        }
    }

    /// Seconds from 10 to 90 % of its height.
    pub fn long_rise(self) -> f64 {
        self.rise * LONG_RISE / RISE
    }

    /// How far it has come at some moment, in seconds after its middle. It goes from nought to one.
    pub(super) fn height(self, seconds: f64) -> f64 {
        let away = seconds / (self.sigma() * SQRT_2);
        // The error function by formula 7.1.26 of Abramowitz and Stegun, which is off by 1.5e-7 at most.
        let t = 1.0 / (1.0 + 0.327_591_1 * away.abs());
        let sum = [
            1.061_405_429,
            -1.453_152_027,
            1.421_413_741,
            -0.284_496_736,
            0.254_829_592,
        ];
        let left = sum.iter().fold(0.0, |all, by| all * t + by) * t * (-away * away).exp() / 2.0;
        if away < 0.0 { left } else { 1.0 - left }
    }

    fn sigma(self) -> f64 {
        self.rise / RISE
    }

    /// The frequencies that the edge is made of, each with its turn in a σ and its share of the slope.
    fn parts(self, steps: usize) -> impl Iterator<Item = Part> {
        (0..=steps).map(move |step| {
            let turn = Number::new(step as f64 * STEP, -FADING);
            // The one at zero stands for itself, and each other one for its twin below zero too.
            let twins = if step == 0 { 1.0 } else { 2.0 };
            Part {
                turn,
                share: (turn * turn * -0.5).exp() * twins * STEP / (2.0 * PI).sqrt(),
                hertz: turn / (2.0 * PI * self.sigma()),
            }
        })
    }

    /// The same frequencies in hertz. They have a part below zero, as the signal fades.
    pub(super) fn frequencies(self) -> Vec<Number> {
        self.parts(LONG_STEPS).map(|part| part.hertz).collect()
    }

    /// What each frequency counts for at some moment, in seconds after the middle of the edge. With what comes of one
    /// volt at each of them, the real part of the sum is what comes of an edge from nought to one volt.
    pub(super) fn weights(self, seconds: f64) -> Vec<Number> {
        let time = Number::new(0.0, seconds / self.sigma());
        // An edge is its slope added up, which divides each part by its turn.
        let one = |part: Part| part.share * (time * part.turn).exp() / (Number::I * part.turn * (2.0 * PI).sqrt());
        self.parts(LONG_STEPS).map(one).collect()
    }

    /// From before the edge comes until its echoes would begin to repeat, in seconds after its middle.
    pub(super) fn span(self) -> [f64; 2] {
        [-3.5, 10.0].map(|sigmas| sigmas * self.sigma())
    }

    /// The energy that has come out when the edge is over, for one unit that goes in. `waves` says what
    /// comes out of each end for one volt at a frequency in hertz, which has a part below zero as the
    /// signal fades.
    pub fn passed(self, waves: impl Fn(Number) -> Option<Vec<Number>>) -> Option<f64> {
        let part = |part: Part| Some((part.turn, part.share, waves(part.hertz)?));
        let parts: Vec<(Number, Number, Vec<Number>)> = self.parts(STEPS).map(part).collect::<Option<_>>()?;
        let moments = (0..=(2.0 * OVER / MOMENT) as usize).map(|i| i as f64 * MOMENT - OVER);
        let ends = parts.first()?.2.len();
        let height = |end: usize, time: f64| -> f64 {
            let one = |(turn, share, waves): &(Number, Number, Vec<Number>)| {
                (waves[end] * share * (Number::new(0.0, time) * turn).exp()).re
            };
            parts.iter().map(one).sum()
        };
        let energy = moments.flat_map(|time| (0..ends).map(move |end| (end, time)));
        Some(energy.map(|(end, time)| height(end, time).powi(2)).sum::<f64>() * MOMENT / PI.sqrt())
    }

    /// How far off, in metres, a thing between two planes can still matter: a wave needs four rise times to
    /// go there and back. The edge is then over but for 0.001 %.
    pub fn reach(self, permittivity: f64) -> f64 {
        2.0 * self.rise * LIGHT / permittivity.sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDGE: Edge = Edge { rise: 50e-12 };

    /// A wave that comes out some σ late.
    fn late(hertz: Number, by: f64) -> Number {
        (Number::new(0.0, -2.0 * PI * by * EDGE.sigma()) * hertz).exp()
    }

    #[test]
    fn an_edge_is_the_same_whichever_way_it_is_stated() {
        // The normal distribution has 20 % below −0.841621 σ, and 10 % below −1.281552 σ.
        assert!((RISE / 2.0 - 0.841_621).abs() < 1e-6 && (LONG_RISE / 2.0 - 1.281_552).abs() < 1e-6);
        assert!((Edge::from_10_to_90(EDGE.long_rise()).rise - EDGE.rise).abs() < 1e-24);
    }

    #[test]
    fn what_goes_straight_through_is_all_there() {
        for by in [0.0, 0.5, 1.0] {
            let passed = EDGE.passed(|f| Some(vec![late(f, by)])).unwrap();
            assert!((passed - 1.0).abs() < 1e-4, "{by}: {passed}");
        }
        assert!(EDGE.passed(|_| None).is_none());
    }

    #[test]
    fn echoes_count_only_while_the_edge_lasts() {
        // Half comes at once and half later. The two add up as far as they are there together.
        for by in [0.0, 1.0, 2.0, 3.0] {
            let passed = EDGE.passed(|f| Some(vec![(late(f, 0.0) + late(f, by)) * 0.5])).unwrap();
            let there = 0.5 + 0.5 * (-by * by / 4.0).exp();
            assert!((passed - there).abs() < 0.02, "{by}: {passed} for {there}");
        }
        for by in [8.0, 15.0, 16.0, 40.0, 200.0] {
            let passed = EDGE.passed(|f| Some(vec![(late(f, 0.0) + late(f, by)) * 0.5])).unwrap();
            assert!((passed - 0.25).abs() < 1e-3, "{by}: {passed}");
        }
    }

    #[test]
    fn added_up_it_is_a_step_from_nought_to_one() {
        let at = |seconds: f64, by: f64| -> f64 {
            let all = EDGE.weights(seconds).into_iter().zip(EDGE.frequencies());
            all.map(|(weight, hertz)| (weight * late(hertz, by)).re).sum()
        };
        // 20 and 80 % are the rise time apart by definition, and 2.275 % is two σ before the middle.
        let half = EDGE.rise / 2.0;
        for (seconds, wanted) in [(0.0, 0.5), (-half, 0.2), (half, 0.8), (-2.0 * EDGE.sigma(), 0.022_75)] {
            assert!((at(seconds, 0.0) - wanted).abs() < 1e-3, "{seconds}");
            let late = seconds + 3.0 * EDGE.sigma();
            assert!((at(late, 3.0) - wanted).abs() < 1e-3, "{seconds} later");
        }
        let [from, to] = EDGE.span();
        assert!(at(from, 0.0).abs() < 1e-3 && (at(to, 0.0) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn it_reaches_as_far_as_waves_go_in_two_rise_times() {
        assert!((EDGE.reach(4.0) - 0.014_99).abs() < 1e-5);
    }
}
