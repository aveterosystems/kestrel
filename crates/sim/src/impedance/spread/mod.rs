//! The range of impedance, delay and loss of a line over boards as made, from the tolerances of what goes into it.
//!
//! Each input is solved at both ends of its tolerance, one at a time, and the two corners where all push the same
//! way are solved in full. The solver's own error, from the grid, is added to both ends.
//!
//! - `tolerances`: what each input may be off by, and where that is published
//! - `vary`: a board with its inputs off by given shares
//! - `range`: from those solves to the range over boards, and how it stands against a target

mod range;
mod tolerances;
mod vary;

use rayon::prelude::*;

pub use range::{Range, Verdict};
pub use tolerances::{Input, Tolerances};

use super::answer::{Answer, solve_on_grid};
use super::section::Section;
use super::stackup::Stackup;
use crate::Problem;
use range::{corner, range};
pub(super) use vary::as_made;

/// What becomes of a line on made boards. For a pair, of the pair driven against itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    /// Ohms.
    pub impedance: Range,
    /// Seconds per metre.
    pub delay: Range,
    /// Decibels per metre, at `hertz`.
    pub loss: Range,
    /// Of the loss.
    pub hertz: f64,
    /// What the range was worked out with.
    pub tolerances: Tolerances,
}

/// Works out the range of a cut over boards made to these tolerances, with the loss at `hertz`. Takes 18 solves.
pub fn spread(stack: &Stackup, section: &Section, tolerances: &Tolerances, hertz: f64) -> Result<Made, Problem> {
    let solve = |shares: &[f64; 5]| -> Result<[f64; 3], Problem> {
        let (stack, section) = as_made(stack, section, shares)?;
        Ok(figures(&solve_on_grid(&stack, &section, 1.0)?, hertz))
    };
    let drawn = solve(&[0.0; 5])?;
    let coarse = figures(&solve_on_grid(stack, section, 0.5)?, hertz);
    let one_at_a_time: Vec<[f64; 5]> = (0..10)
        .map(|k| {
            std::array::from_fn(|i| {
                if i == k / 2 {
                    tolerances.shares[i] * [1.0, -1.0][k % 2]
                } else {
                    0.0
                }
            })
        })
        .collect();
    let solved = one_at_a_time.par_iter().map(solve).collect::<Result<Vec<_>, _>>()?;
    let ends = |j: usize| -> [[f64; 2]; 5] { std::array::from_fn(|i| [solved[2 * i][j], solved[2 * i + 1][j]]) };
    let corners: Vec<[f64; 5]> = (0..3)
        .flat_map(|j| {
            let high = corner(&ends(j), &tolerances.shares);
            [high, high.map(|share| -share)]
        })
        .collect();
    let at_corners = corners.par_iter().map(solve).collect::<Result<Vec<_>, _>>()?;
    let of = |j: usize| {
        let both = [at_corners[2 * j][j], at_corners[2 * j + 1][j]];
        range(drawn[j], &ends(j), both, (coarse[j] - drawn[j]).abs())
    };
    Ok(Made {
        impedance: of(0),
        delay: of(1),
        loss: of(2),
        hertz,
        tolerances: *tolerances,
    })
}

/// Impedance, delay and loss: what a designer reads off a line.
fn figures(answer: &Answer, hertz: f64) -> [f64; 3] {
    let main = answer.main();
    [main.impedance, main.delay, main.at(hertz).loss]
}
