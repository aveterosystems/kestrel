//! What temperatures measured on the real board tell of the rest of it.
//!
//! A board that is warmer than worked out at one place has weaker cooling, thinner copper or a worse laminate, and that
//! warms its other places too. `doubt` says how much each of these moves every place. From that follows how places move
//! together, and with it the likeliest temperature of each and what doubt is left, as in equations 2.25 and 2.26 of
//! Rasmussen and Williams, Gaussian Processes for Machine Learning (MIT Press, 2006). It works on the logarithm of the
//! rise, since what is not known multiplies it. `place` says what places have in common.

use rayon::prelude::*;

use super::doubt::{COVER, Doubt, Shares};
use super::place::{OnWay, Place};
use super::{PartResult, ReadingResult};
use crate::impedance::dense::Square;
use crate::mesh::{Sheet, Xy};
use crate::setup::{Expected, Measured, Reading};

/// How far a measured temperature may itself be off: 2 °C or 2 %, whichever is more. That is what cameras state, and what
/// their errors add up to (Teledyne FLIR, Infrared Camera Accuracy and Uncertainty in Plain Language). A thermocouple of
/// class 2 is within 2.5 °C (IEC 60584-1). Taken as one standard doubt and not as a limit, for paint and contact come on top.
const READ: [f64; 2] = [2.0, 0.02];

/// The readings that fit, ready to be asked about any place.
pub(super) struct Readings {
    used: Vec<Place>,
    /// How the readings vary together, turned round, and that times by how much each is off.
    inverse: Square,
    weights: Vec<f64>,
}

/// What the readings make of one place.
pub(super) struct Judged {
    /// To multiply its rise by.
    pub by: f64,
    /// The share by which that may still be off.
    pub within: f64,
}

impl Readings {
    /// Takes the readings that fit, and says of each what it was held against. `expect` gives what is worked out for a
    /// place of this board and where that is, and `error` is the share by which the mesh may be off.
    pub fn new(
        readings: &[Reading],
        error: f64,
        expect: impl Fn(&Measured) -> Option<(Expected, Option<OnWay>)>,
    ) -> (Self, Vec<ReadingResult>) {
        let mut results = Vec::new();
        let (mut used, mut off, mut noise) = (vec![], vec![], vec![]);
        for r in readings {
            let here = expect(&r.of);
            let on = here.as_ref().and_then(|h| h.1);
            let expected = r.against.clone().or(here.map(|h| h.0));
            let fit = expected.as_ref().and_then(|e| fitting(r.celsius, e, error));
            if let (Some(e), Some((o, n))) = (&expected, fit) {
                used.push(Place { shares: e.shares, on });
                off.push(o);
                noise.push(n);
            }
            results.push(ReadingResult {
                expected,
                used: fit.is_some(),
            });
        }
        let vary = |i: usize, j: usize| match i == j {
            true => squares(&used[i].shares) + noise[i],
            false => used[i].varies_with(&used[j]),
        };
        // What each reading may be off by itself is never zero, so this can always be turned round.
        let inverse = Square::from_fn(used.len(), vary).inverse();
        let inverse = inverse.unwrap_or_else(|| Square::zero(used.len()));
        let weights = if used.is_empty() { vec![] } else { inverse.apply(&off) };
        let made = Self { used, inverse, weights };
        (made, results)
    }

    /// The rise of every value of these sheets. The others stay as they are.
    pub fn corrected(&self, rise: &[f64], sheets: &[(&Sheet, usize)], heated: &[Xy], doubt: &Doubt) -> Vec<f64> {
        let mut out = rise.to_vec();
        for &(sheet, first) in sheets {
            let values = out[first..first + sheet.free].par_iter_mut();
            values.zip(sheet.places()).enumerate().for_each(|(i, (v, at))| {
                let place = Place {
                    shares: doubt.shares_at(first + i, *v),
                    on: OnWay::new(*v, at, heated),
                };
                *v *= self.factor(&place);
            });
        }
        out
    }

    pub fn are_used(&self) -> bool {
        !self.used.is_empty()
    }

    /// What to multiply the rise of a place by. Far from all heat a rise is next to nothing and its shares mean little, so
    /// they are kept from running away.
    fn factor(&self, place: &Place) -> f64 {
        let each = self.used.iter().zip(&self.weights);
        let off: f64 = each.map(|(u, w)| w * u.varies_with(place)).sum();
        off.clamp(-1.0, 1.0).exp()
    }

    pub fn judge(&self, place: &Place) -> Judged {
        let with: Vec<f64> = self.used.iter().map(|u| u.varies_with(place)).collect();
        let known = if with.is_empty() {
            0.0
        } else {
            self.inverse.between(&with, &with)
        };
        Judged {
            by: self.factor(place),
            within: COVER * (squares(&place.shares) - known).max(0.0).sqrt(),
        }
    }

    /// A part's temperatures. `under` is the board under its pads, and `body` the part itself.
    pub fn part(&self, part: PartResult, under: &Place, body: &Place, ambient: f64, error: f64) -> PartResult {
        let [board, body] = [under, body].map(|p| self.judge(p));
        let by = |celsius: f64, j: &Judged| ambient + (celsius - ambient) * j.by;
        let hottest = by(part.hottest, &board);
        PartResult {
            board: by(part.board, &board),
            within: board.within.hypot(error) * (hottest - ambient),
            hottest,
            top: part.top.map(|t| by(t, &body)),
            junction: part.junction.map(|t| by(t, &body)),
            body_within: body.within.hypot(error),
            ..part
        }
    }
}

/// How far off a reading says its place is, as a logarithm, and the square of the doubt of the two temperatures
/// themselves. Nothing when it is further off than all that is not known explains: then something else is wrong.
fn fitting(celsius: f64, expected: &Expected, error: f64) -> Option<(f64, f64)> {
    let [measured, ours] = [celsius, expected.celsius].map(|c| c - expected.ambient_c);
    if measured <= 0.0 || ours <= 0.0 {
        return None;
    }
    let read = READ[0].max(READ[1] * celsius) / ours;
    let noise = read * read + error * error;
    let off = (measured / ours).ln();
    (off.abs() <= COVER * (squares(&expected.shares) + noise).sqrt()).then_some((off, noise))
}

fn squares(shares: &Shares) -> f64 {
    shares.iter().map(|s| s * s).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reading of a place at 100 °C, by a part of its own.
    fn told(readings: &[(f64, Shares)], error: f64) -> (Readings, Vec<ReadingResult>) {
        let one = |(i, &(celsius, shares)): (usize, &(f64, Shares))| Reading {
            of: Measured::Chip(i.to_string()),
            celsius,
            against: Some(Expected {
                ambient_c: 20.0,
                celsius: 100.0,
                shares,
            }),
        };
        let given: Vec<Reading> = readings.iter().enumerate().map(one).collect();
        let expect = |of: &Measured| {
            let Measured::Chip(i) = of else { return None };
            let expected = given[i.parse::<usize>().unwrap()].against.clone()?;
            Some((expected, chip(i.parse().unwrap(), 80.0)))
        };
        Readings::new(&given, error, expect)
    }

    fn chip(part: usize, rise: f64) -> Option<OnWay> {
        OnWay::new(rise, [part as f64, 0.0], &[[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]])
    }

    /// The likeliest state of what is not known makes the sum of all squares least: its own, and those of what each
    /// reading then still misses, over its doubt. At the least sum every slope is zero.
    #[test]
    fn the_likeliest_board_has_the_least_squares() {
        let shares = [[0.1, 0.0, 0.05, 0.02, 0.08, 0.2], [0.15, 0.1, 0.02, 0.0, 0.03, 0.2]];
        let measured = [112.0f64, 94.0];
        let (made, results) = told(&[(measured[0], shares[0]), (measured[1], shares[1])], 0.01);
        assert!(results.iter().all(|r| r.used));
        // A place that hangs on one unknown alone tells how far that one is off.
        let one = |k: usize, on: Option<OnWay>| {
            let mut shares = [0.0; 6];
            shares[k] = 1e-3;
            made.judge(&Place { shares, on }).by.ln() / 1e-3
        };
        let whole: Vec<f64> = (0..5).map(|k| one(k, None)).collect();
        let parts = [0, 1].map(|i| one(5, chip(i, 80.0)));
        let missed = [0, 1].map(|i| {
            let explained: f64 = whole.iter().zip(shares[i]).map(|(x, s)| x * s).sum::<f64>() + parts[i] * shares[i][5];
            let noise = (2f64.max(0.02 * measured[i]) / 80.0).powi(2) + 1e-4;
            (((measured[i] - 20.0) / 80.0).ln() - explained) / noise
        });
        for (k, x) in whole.iter().enumerate() {
            let slope = x - missed[0] * shares[0][k] - missed[1] * shares[1][k];
            assert!(slope.abs() < 1e-9, "{k}: {slope}");
        }
        for i in 0..2 {
            assert!((parts[i] - missed[i] * shares[i][5]).abs() < 1e-9);
        }
    }

    #[test]
    fn a_reading_helps_its_own_part_most() {
        let shares = [0.1, 0.0, 0.05, 0.02, 0.08, 0.2];
        let before = COVER * squares(&shares).sqrt();
        let (made, _) = told(&[(120.0, shares)], 0.0);
        let [own, board, other] =
            [chip(0, 80.0), chip(0, 40.0), chip(2, 80.0)].map(|on| made.judge(&Place { shares, on }));
        assert!(own.by > board.by && board.by > other.by && other.by > 1.0 && own.by < 100.0 / 80.0);
        assert!(own.within < board.within && board.within < other.within && other.within < before);
    }

    #[test]
    fn a_reading_that_nothing_explains_is_left_out() {
        let shares = [0.1, 0.0, 0.05, 0.02, 0.08, 0.2];
        let used = |celsius: f64| told(&[(celsius, shares)], 0.0).1[0].used;
        // The range is the root of the squares, twice: 49 %, and the reading's own 2.5 % with it.
        assert!(used(20.0 + 80.0 * 0.62) && !used(20.0 + 80.0 * 0.60));
        assert!(used(20.0 + 80.0 * 1.62) && !used(20.0 + 80.0 * 1.68));
        // As cold as the room, or colder, says nothing at all.
        assert!(!used(20.0) && !used(5.0));
    }
}
