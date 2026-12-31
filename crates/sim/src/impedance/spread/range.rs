//! From solves with one input changed at a time to the range of a figure over made boards.
//!
//! Each input is changed to both ends of its tolerance. Half the difference is how much the figure moves over the
//! tolerance, and what is left over is its bend. With inputs that spread normally and apart from each other, the
//! variance of the figure is the sum of those of each (JCGM 100:2008, the GUM, 5.1.2), here with the second order
//! term of its 5.1.2 note as well. The range is three standard deviations either side, moved for the skew that the
//! bends give by the expansion of Cornish and Fisher (1937). Of a normal spread that holds 99.7 % (GUM, table G.1),
//! which leaves room for what the model misses and still holds the 99 % that is promised.

use super::Input;

/// Standard deviations either side, which hold 99.7 % of a normal spread.
const COVERAGE: f64 = 3.0;
/// A stated tolerance is taken as this many standard deviations.
const LIMIT: f64 = 3.0;

/// What becomes of one figure on made boards.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    /// As drawn.
    pub drawn: f64,
    /// How much each input moves the figure from one end of its tolerance to the middle, in the order of
    /// [`Input::ALL`]. Signed: positive when the figure grows with the input.
    pub effects: [f64; 5],
    /// The lowest and highest, with every input at the end of its tolerance that pushes the figure that way.
    pub corners: [f64; 2],
    /// Between which at least 99 % of boards lie, by the spread of the inputs alone.
    pub boards: [f64; 2],
    /// How far the solver itself may be off, either way. It is added to both ends.
    pub solver: f64,
}

impl Range {
    /// Between which at least 99 % of boards lie, with the solver's own error.
    pub fn likely(&self) -> [f64; 2] {
        [self.boards[0] - self.solver, self.boards[1] + self.solver]
    }

    /// The worst a board can be, with the solver's own error.
    pub fn worst(&self) -> [f64; 2] {
        [self.corners[0] - self.solver, self.corners[1] + self.solver]
    }

    /// How much one input moves the figure over its tolerance. Signed: positive when the figure grows with it.
    pub fn effect(&self, input: Input) -> f64 {
        self.effects[input.index()]
    }

    /// The input that moves the figure most.
    pub fn costliest(&self) -> Input {
        let most = (0..5).max_by(|a, b| self.effects[*a].abs().total_cmp(&self.effects[*b].abs()));
        Input::ALL[most.unwrap_or(0)]
    }

    /// How the likely range stands against a target and the share either way that is still good.
    pub fn against(&self, target: f64, tolerance: f64) -> Verdict {
        let [low, high] = self.likely();
        let band = [target * (1.0 - tolerance), target * (1.0 + tolerance)];
        if low >= band[0] && high <= band[1] {
            Verdict::Within
        } else if high < band[0] || low > band[1] {
            Verdict::Outside
        } else {
            Verdict::Partly
        }
    }
}

/// How a range stands against the band its target allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// At least 99 % of boards are in the band.
    Within,
    /// Some boards are in and some are out.
    Partly,
    /// Nearly every board is out.
    Outside,
}

/// The figure as drawn, at the top and bottom end of each input's tolerance, and at the two solved corners.
pub(super) fn range(drawn: f64, ends: &[[f64; 2]; 5], corners: [f64; 2], solver: f64) -> Range {
    let effects = ends.map(|[high, low]| (high - low) / 2.0);
    let bends = ends.map(|[high, low]| (high + low) / 2.0 - drawn);
    // Each input is a x + b x² of a normal x of one standard deviation.
    let a = effects.map(|e| e / LIMIT);
    let b = bends.map(|bend| bend / (LIMIT * LIMIT));
    let mean = drawn + b.iter().sum::<f64>();
    let variance: f64 = (0..5).map(|i| a[i].powi(2) + 2.0 * b[i].powi(2)).sum();
    let third: f64 = (0..5).map(|i| 6.0 * a[i].powi(2) * b[i] + 8.0 * b[i].powi(3)).sum();
    let deviation = variance.sqrt();
    let skew = if deviation > 0.0 {
        third / deviation.powi(3)
    } else {
        0.0
    };
    let quantile = |z: f64| mean + deviation * (z + (z * z - 1.0) * skew / 6.0);
    Range {
        drawn,
        effects,
        corners: [corners[0].min(corners[1]), corners[0].max(corners[1])],
        boards: [quantile(-COVERAGE), quantile(COVERAGE)],
        solver,
    }
}

/// The share each input takes at the corner where the figure is highest. Its opposite gives the lowest.
pub(super) fn corner(ends: &[[f64; 2]; 5], tolerances: &[f64; 5]) -> [f64; 5] {
    std::array::from_fn(|i| {
        let [high, low] = ends[i];
        // `signum` of nought is one, and an input that moves nothing has no side.
        if high == low {
            0.0
        } else {
            tolerances[i] * (high - low).signum()
        }
    })
}
