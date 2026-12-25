//! One space between two planes: the currents that the fields in its openings drive.

use std::f64::consts::PI;
use std::sync::Arc;

use super::barrels::{Barrels, Round, alone};
use super::end::End;
use super::matrix::Matrix;
use super::patterns::{Kind, Patterns};
use super::stack::Gap;
use super::store::Store;
use super::{J, Number, outwards};
use crate::impedance::{ELECTRIC, LIGHT, MAGNETIC};

/// How many shapes over the height are added up. What the rest adds is known as a sum.
const HEIGHTS: usize = 300;

/// What the patterns in the openings of one plane do to those in the same plane, and to those in the
/// other. Each barrel has its place whether it is open in a plane or not.
#[derive(Debug)]
pub struct Space {
    pub own: Matrix,
    pub other: Matrix,
}

/// One shape over the height, and how much of the electric and the magnetic waves it carries.
struct Shape {
    across: Number,
    electric: Number,
    magnetic: Number,
    share: f64,
    /// It points the other way at the other plane.
    turned: bool,
}

/// Every shape that is followed, the flat one first.
fn shapes(gap: &Gap, hertz: Number) -> impl Iterator<Item = Shape> {
    let speed = hertz * 2.0 * PI;
    let (height, permittivity) = (gap.height, gap.permittivity);
    let wave = (speed / LIGHT).powi(2) * permittivity;
    (0..HEIGHTS).map(move |n| {
        let rise = n as f64 * PI / height;
        let across = outwards(-wave + rise * rise);
        Shape {
            across,
            electric: J * speed * ELECTRIC * permittivity / (across * across),
            magnetic: J * rise * rise / (speed * across * across * MAGNETIC),
            share: if n == 0 { 1.0 } else { 2.0 } / height,
            turned: n % 2 == 1,
        }
    })
}

impl Space {
    pub fn new(gap: &Gap, rounds: &[Round], end: Option<End>, hertz: Number, store: &Store) -> Self {
        let barrels = Barrels::new(rounds, end);
        let mut out = Self::empty(barrels.count());
        let mut start = 0;
        for round in rounds {
            let Some(patterns) = &round.patterns else { continue };
            let lone = store.lone(gap, round.radius, patterns, hertz);
            out.own.lay(start, &lone.own);
            out.other.lay(start, &lone.other);
            start += patterns.list.len();
        }
        for shape in shapes(gap, hertz).take_while(|s| barrels.feel_each_other(s.across)) {
            let mut part = barrels.between(shape.across, false);
            part.scale(shape.electric);
            if shape.magnetic != Number::ZERO && barrels.turn() {
                let mut turning = barrels.between(shape.across, true);
                turning.scale(shape.magnetic);
                part.add(1.0, &turning);
            }
            out.add(&shape, &part);
        }
        out
    }

    /// A barrel with nothing around it.
    pub fn lone(gap: &Gap, radius: f64, patterns: &Arc<Patterns>, hertz: Number) -> Self {
        let count = patterns.list.len();
        let turns = patterns.list.iter().any(|p| p.kind == Kind::Te);
        let mut out = Self::empty(count);
        for shape in shapes(gap, hertz) {
            let mut part = alone(shape.across, radius, patterns, false);
            (0..count).for_each(|i| part[(i, i)] += patterns.list[i].norm);
            part.scale(shape.electric);
            if shape.magnetic != Number::ZERO && turns {
                let mut turning = alone(shape.across, radius, patterns, true);
                turning.scale(shape.magnetic);
                part.add(1.0, &turning);
            }
            out.add(&shape, &part);
        }
        // For the heights left out only the norms are felt, and they fall with the square of the height.
        let rest = 2.0 / gap.height * (gap.height / PI).powi(2) / (HEIGHTS as f64 - 0.5);
        let storing = J * hertz * 2.0 * PI * ELECTRIC * gap.permittivity;
        (0..count).for_each(|i| out.own[(i, i)] += storing * patterns.list[i].norm * rest);
        out
    }

    fn empty(count: usize) -> Self {
        Self {
            own: Matrix::zero(count, count),
            other: Matrix::zero(count, count),
        }
    }

    fn add(&mut self, shape: &Shape, part: &Matrix) {
        self.own.add(shape.share, part);
        self.other
            .add(if shape.turned { shape.share } else { -shape.share }, part);
    }
}
