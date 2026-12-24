//! The other way round: the width or gap that gives an impedance, and impedance against width.

use std::ops::RangeInclusive;

use ecad_model::{Nm, to_mm};
use rayon::prelude::*;

use super::answer::{Answer, on_grid, solve};
use super::section::{Arrangement, Line};
use super::shape::shape;
use super::stackup::Stackup;
use crate::Problem;

/// Close enough to the impedance asked for, as a share of it, and to the length that gives it. Both
/// are needed: impedance steps by up to 0.2 % where the grid gains a panel, so no length may give
/// just the one asked for.
const CLOSE: f64 = 1e-4;

/// What the rules allow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    pub width: RangeInclusive<Nm>,
    pub gap: RangeInclusive<Nm>,
}

/// A line that gives the impedance asked for.
#[derive(Clone, Debug)]
pub struct Found {
    pub line: Line,
    pub answer: Answer,
}

/// The width that gives `ohms`: differential for a pair, and the first track's own otherwise.
pub fn find_width(stack: &Stackup, line: &Line, ohms: f64, width: RangeInclusive<Nm>) -> Result<Found, Problem> {
    let with = |width: Nm| Line { width, ..line.clone() };
    find(stack, ohms, width, "widths", with)
}

/// The gap between tracks that gives `ohms`, with their width kept.
pub fn find_gap(stack: &Stackup, line: &Line, ohms: f64, gap: RangeInclusive<Nm>) -> Result<Found, Problem> {
    if !has_gap(line) {
        return Err(Problem::new("This line has no gap between tracks to change."));
    }
    find(stack, ohms, gap, "gaps", |gap| with_gap(line, gap))
}

/// The tightest pair that gives `ohms`: at the smallest gap if some width allows it, and otherwise
/// at the smallest width.
pub fn find_width_and_gap(stack: &Stackup, line: &Line, ohms: f64, limits: &Limits) -> Result<Found, Problem> {
    let tight = with_gap(line, *limits.gap.start());
    let thin = Line {
        width: *limits.width.start(),
        ..tight.clone()
    };
    if has_gap(line) && impedance(stack, &thin)? < ohms {
        return find_gap(stack, &thin, ohms, limits.gap.clone());
    }
    find_width(stack, &tight, ohms, limits.width.clone())
}

/// Impedance for each width, for a chart. All else stays as it is in `line`.
pub fn impedance_by_width(stack: &Stackup, line: &Line, widths: &[Nm]) -> Result<Vec<f64>, Problem> {
    let one = |&width: &Nm| impedance(stack, &Line { width, ..line.clone() });
    widths.par_iter().map(one).collect()
}

fn has_gap(line: &Line) -> bool {
    matches!(line.arrangement, Arrangement::Pair { .. } | Arrangement::Row { .. })
}

fn with_gap(line: &Line, gap: Nm) -> Line {
    let arrangement = match line.arrangement {
        Arrangement::Pair { .. } => Arrangement::Pair { gap },
        Arrangement::Row { tracks, .. } => Arrangement::Row { tracks, gap },
        other => other,
    };
    Line {
        arrangement,
        ..line.clone()
    }
}

fn impedance(stack: &Stackup, line: &Line) -> Result<f64, Problem> {
    let (_, matrices) = on_grid(&shape(stack, &line.section())?, 1.0)?;
    Ok(matrices.main_impedance())
}

/// Closes in on the length that gives `ohms`. Impedance only ever falls with width and rises with
/// the gap, so one crossing is all there is.
fn find(
    stack: &Stackup,
    ohms: f64,
    range: RangeInclusive<Nm>,
    what: &str,
    with: impl Fn(Nm) -> Line + Sync,
) -> Result<Found, Problem> {
    let (low, high) = (*range.start(), *range.end());
    if low <= 0 || high < low {
        return Err(Problem::new(
            "The limits have to be above zero, and the smallest first.",
        ));
    }
    if !ohms.is_finite() || ohms <= 0.0 {
        return Err(Problem::new("The impedance asked for has to be above zero."));
    }
    // Impedance runs almost straight against the logarithm of a length.
    let miss = |length: f64| Ok::<_, Problem>(impedance(stack, &with(length.exp().round() as Nm))? - ohms);
    let (mut a, mut b) = ((low as f64).ln(), (high as f64).ln());
    let (at_a, at_b) = rayon::join(|| miss(a), || miss(b));
    let (mut at_a, mut at_b) = (at_a?, at_b?);
    let close = |miss: f64| miss.abs() <= CLOSE * ohms;
    if at_a * at_b > 0.0 && !close(at_a) && !close(at_b) {
        return Err(out_of_reach(ohms, low, high, what, at_a, at_b));
    }
    let mut best = if at_a.abs() < at_b.abs() { a } else { b };
    let mut done = close(at_a) || close(at_b);
    // Where a line through both ends crosses. An end that stays put twice counts half, so that both
    // close in.
    let mut stayed = 0;
    while !done {
        best = a - at_a * (b - a) / (at_b - at_a);
        let here = miss(best)?;
        done = close(here) || b - a < CLOSE;
        if here * at_a > 0.0 {
            (a, at_a) = (best, here);
            stayed = if stayed > 0 { 2 } else { 1 };
            at_b /= f64::from(stayed);
        } else {
            (b, at_b) = (best, here);
            stayed = if stayed < 0 { -2 } else { -1 };
            at_a /= f64::from(-stayed);
        }
    }
    let line = with(best.exp().round() as Nm);
    let answer = solve(stack, &line.section())?;
    Ok(Found { line, answer })
}

fn out_of_reach(ohms: f64, low: Nm, high: Nm, what: &str, at_low: f64, at_high: f64) -> Problem {
    let (least, most) = (ohms + at_low.min(at_high), ohms + at_low.max(at_high));
    Problem::new(format!(
        "{ohms} Ω is out of reach. With {what} from {:.3} to {:.3} mm this line gives {least:.1} to {most:.1} Ω. Choose \
         another layer, other limits, or another distance to the plane.",
        to_mm(low),
        to_mm(high)
    ))
}
