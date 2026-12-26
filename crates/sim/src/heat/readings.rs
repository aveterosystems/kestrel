//! What temperatures measured on the real board tell of the rest of it.
//!
//! A board that is warmer than worked out at one place has weaker cooling, thinner copper or a worse laminate, and that
//! warms its other places too. `doubt` says how much each of these moves every place. From that follows how places move
//! together, and with it the likeliest temperature of each and what doubt is left, as in equations 2.25 and 2.26 of
//! Rasmussen and Williams, Gaussian Processes for Machine Learning (MIT Press, 2006). It works on the logarithm of the
//! rise, since what is not known multiplies it.
//!
//! What is not known of a part itself, the last of the shares, says nothing of any other place.

use super::doubt::{COVER, Doubt, Shares};
use super::{PartResult, ReadingResult};
use crate::impedance::dense::Square;
use crate::setup::{Expected, Measured, Reading};

/// How far a measured temperature may itself be off: 2 °C or 2 %, whichever is more. That is what cameras state, and what
/// their errors add up to (Teledyne FLIR, Infrared Camera Accuracy and Uncertainty in Plain Language). A thermocouple of
/// class 2 is within 2.5 °C (IEC 60584-1). Taken as one standard doubt and not as a limit, for paint and contact come on top.
const READ: [f64; 2] = [2.0, 0.02];

/// The readings that fit, ready to be asked about any place.
pub(super) struct Readings {
    used: Vec<(Measured, Shares)>,
    /// How the readings vary together, turned round, and that times by how much each is off.
    inverse: Square,
    weights: Vec<f64>,
    /// The same for the whole board: how far each thing that is not known seems to be off, in standard doubts.
    seems: Shares,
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
    /// place of this board, and `error` is the share by which the mesh may be off.
    pub fn new(
        readings: &[Reading],
        error: f64,
        expect: impl Fn(&Measured) -> Option<Expected>,
    ) -> (Self, Vec<ReadingResult>) {
        let mut results = Vec::new();
        let (mut used, mut off, mut noise) = (vec![], vec![], vec![]);
        for r in readings {
            let expected = r.against.clone().or_else(|| expect(&r.of));
            let fit = expected.as_ref().and_then(|e| fitting(r.celsius, e, error));
            if let (Some(e), Some((o, n))) = (&expected, fit) {
                used.push((r.of.clone(), e.shares));
                off.push(o);
                noise.push(n);
            }
            results.push(ReadingResult {
                expected,
                used: fit.is_some(),
            });
        }
        let vary = |i: usize, j: usize| {
            let own = if i == j { noise[i] } else { 0.0 };
            together(&used[i], Some(&used[j].0), &used[j].1) + own
        };
        // What each reading may be off by itself is never zero, so this can always be turned round.
        let inverse = Square::from_fn(used.len(), vary).inverse();
        let inverse = inverse.unwrap_or_else(|| Square::zero(used.len()));
        let weights = if used.is_empty() { vec![] } else { inverse.apply(&off) };
        let mut seems = [0.0; 6];
        for ((_, shares), w) in used.iter().zip(&weights) {
            // The part itself is left at zero.
            (0..5).for_each(|k| seems[k] += w * shares[k]);
        }
        let made = Self {
            used,
            inverse,
            weights,
            seems,
        };
        (made, results)
    }

    /// The rise of every value of the board.
    pub fn corrected(&self, rise: &[f64], doubt: &Doubt) -> Vec<f64> {
        let one = |(i, &rise): (usize, &f64)| {
            let shares = doubt.shares_at(i, rise);
            rise * factor(self.seems.iter().zip(shares).map(|(a, s)| a * s).sum())
        };
        rise.iter().enumerate().map(one).collect()
    }

    pub fn are_used(&self) -> bool {
        !self.used.is_empty()
    }

    /// What is known of a place with these shares. `of` says when it can be measured by itself.
    pub fn judge(&self, shares: &Shares, of: Option<&Measured>) -> Judged {
        let with: Vec<f64> = self.used.iter().map(|u| together(u, of, shares)).collect();
        let known = if with.is_empty() {
            0.0
        } else {
            self.inverse.between(&with, &with)
        };
        Judged {
            by: factor(with.iter().zip(&self.weights).map(|(a, b)| a * b).sum()),
            within: COVER * (squares(shares) - known).max(0.0).sqrt(),
        }
    }

    /// A part's temperatures. `shares` are those of the board under its pads.
    pub fn part(&self, part: PartResult, shares: &Shares, ambient: f64, error: f64) -> PartResult {
        let board = self.judge(shares, Some(&Measured::Board(part.part.clone())));
        let body = self.judge(shares, Some(&Measured::Chip(part.part.clone())));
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

/// How a reading and a place vary together.
fn together(reading: &(Measured, Shares), of: Option<&Measured>, shares: &Shares) -> f64 {
    let (measured, own) = reading;
    let known = if of.is_some_and(|of| same(measured, of)) { 6 } else { 5 };
    own.iter().zip(shares).take(known).map(|(a, b)| a * b).sum()
}

/// Whether two temperatures hang on the same unknowns of the same part. The top of a part and its chip do.
fn same(a: &Measured, b: &Measured) -> bool {
    use Measured::{Chip, Top};
    match (a, b) {
        (Chip(a) | Top(a), Chip(b) | Top(b)) => a == b,
        _ => a == b,
    }
}

fn squares(shares: &Shares) -> f64 {
    shares.iter().map(|s| s * s).sum()
}

/// Far from all heat a rise is next to nothing and its shares mean little, so they are kept from running away.
fn factor(off: f64) -> f64 {
    off.clamp(-1.0, 1.0).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(of: Measured, celsius: f64, shares: Shares) -> Reading {
        let against = Some(Expected {
            ambient_c: 20.0,
            celsius: 100.0,
            shares,
        });
        Reading { of, celsius, against }
    }

    fn chip(part: &str) -> Measured {
        Measured::Chip(part.into())
    }

    /// The likeliest state of what is not known makes the sum of all squares least: its own, and those of what each
    /// reading then still misses, over its doubt. At the least sum every slope is zero.
    #[test]
    fn the_likeliest_board_has_the_least_squares() {
        let shares = [[0.1, 0.0, 0.05, 0.02, 0.08, 0.2], [0.15, 0.1, 0.02, 0.0, 0.03, 0.2]];
        let measured = [112.0f64, 94.0];
        let given: Vec<Reading> = [0, 1]
            .map(|i| reading(chip(["U1", "U2"][i]), measured[i], shares[i]))
            .into();
        let (made, results) = Readings::new(&given, 0.01, |_| None);
        assert!(results.iter().all(|r| r.used));
        // A place that hangs on one unknown alone tells how far that one is off.
        let one = |k: usize, of: Option<Measured>| {
            let mut only = [0.0; 6];
            only[k] = 1e-3;
            made.judge(&only, of.as_ref()).by.ln() / 1e-3
        };
        let whole: Vec<f64> = (0..5).map(|k| one(k, None)).collect();
        let parts = [one(5, Some(chip("U1"))), one(5, Some(chip("U2")))];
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
        let (made, _) = Readings::new(&[reading(chip("U1"), 120.0, shares)], 0.0, |_| None);
        let [own, board, other] = [
            Measured::Top("U1".into()),
            Measured::Board("U1".into()),
            Measured::Top("U2".into()),
        ]
        .map(|of| made.judge(&shares, Some(&of)));
        assert!(own.by > board.by && board.by > 1.0 && own.by < 100.0 / 80.0);
        assert!(own.within < board.within && board.within < before);
        assert_eq!((board.by, board.within), (other.by, other.within));
    }

    #[test]
    fn a_reading_that_nothing_explains_is_left_out() {
        let shares = [0.1, 0.0, 0.05, 0.02, 0.08, 0.2];
        let used = |celsius: f64| Readings::new(&[reading(chip("U1"), celsius, shares)], 0.0, |_| None).1[0].used;
        // The range is the root of the squares, twice: 49 %, and the reading's own 2.5 % with it.
        assert!(used(20.0 + 80.0 * 0.62) && !used(20.0 + 80.0 * 0.60));
        assert!(used(20.0 + 80.0 * 1.62) && !used(20.0 + 80.0 * 1.68));
        // As cold as the room, or colder, says nothing at all.
        assert!(!used(20.0) && !used(5.0));
    }
}
