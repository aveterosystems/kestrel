//! Joining the spaces between the planes. Two that lie on one another share the fields in the
//! openings of the plane between them, and no current is left over there.

use std::f64::consts::PI;
use std::sync::Arc;

use super::barrels::Round;
use super::end::End;
use super::matrix::Matrix;
use super::patterns::{Kind, Patterns, Size};
use super::space::Space;
use super::store::Store;
use super::{J, Number, outwards};
use crate::impedance::{ELECTRIC, LIGHT, MAGNETIC};

/// The space between two planes. Lengths are in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap {
    pub height: f64,
    pub permittivity: f64,
}

/// What a barrel does at a plane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meets {
    Joined,
    /// It passes through an opening.
    Open,
    /// It does not reach that far.
    Absent,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Barrel {
    pub at: [f64; 2],
    /// Outer radius.
    pub radius: f64,
    /// Radius of its opening in each plane it is not joined to.
    pub opening: f64,
    /// At each plane, from the top.
    pub meets: Vec<Meets>,
}

/// Planes, and the barrels through them. The signal vias come first and are open in every plane.
#[derive(Clone, Debug, PartialEq)]
pub struct Planes {
    /// From the top. There is one plane more than there are gaps.
    pub gaps: Vec<Gap>,
    pub signals: usize,
    pub barrels: Vec<Barrel>,
    /// Where all the planes end, if that is near. Every barrel is on the same side of it.
    pub end: Option<End>,
}

/// Where the patterns of a barrel in a plane begin among all unknowns, if it is open there.
type Places = Vec<Vec<Option<usize>>>;

impl Planes {
    /// Currents into the ends of the signal vias for one volt across each: the upper ends first, then
    /// the lower ones. `None` where the figures are beyond what can be worked out.
    pub fn admittance(&self, hertz: Number, size: Size, store: &Store) -> Option<Matrix> {
        let free = |b: &Barrel| {
            let edge = if b.meets.contains(&Meets::Open) {
                b.opening
            } else {
                b.radius
            };
            self.end.is_none_or(|end| end.from(b.at).abs() > edge)
        };
        if !self.barrels.iter().all(free) {
            return None;
        }
        let patterns = self.patterns(size, store)?;
        let (places, count) = self.places(&patterns);
        let mut whole = Matrix::zero(count, count);
        for (upper, gap) in self.gaps.iter().enumerate() {
            let (present, rounds) = self.rounds(upper, &patterns);
            let space = Space::new(gap, &rounds, self.end, hertz, store);
            let starts = [upper, upper + 1].map(|plane| starts(&rounds, &present, &places[plane]));
            for (side, across) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                let part = if side == across { &space.own } else { &space.other };
                add_openings(&mut whole, part, &starts[side], &starts[across]);
            }
        }
        self.add_lines(&mut whole, &patterns, &places, hertz);
        let ends = [0, self.gaps.len()].into_iter();
        let first = ends.flat_map(|plane| places[plane][..self.signals].iter().flatten().copied());
        let first: Vec<usize> = first.collect();
        let volts: Vec<f64> = (0..first.len()).map(|i| 1.0 / self.volt(i % self.signals)).collect();
        first_of_each(&whole, &first, &volts)
    }

    /// The barrels between a plane and the next one below it, by their number and as they are there.
    fn rounds(&self, upper: usize, patterns: &[Option<Arc<Patterns>>]) -> (Vec<usize>, Vec<Round>) {
        let meets = |barrel: usize| &self.barrels[barrel].meets[upper..upper + 2];
        let present = (0..self.barrels.len()).filter(|&b| !meets(b).contains(&Meets::Absent));
        let round = |b: usize| Round {
            signal: b < self.signals,
            at: self.barrels[b].at,
            radius: self.barrels[b].radius,
            patterns: patterns[b].clone().filter(|_| meets(b).contains(&Meets::Open)),
        };
        present.map(|b| (b, round(b))).unzip()
    }

    /// The impedance of the coaxial lines at the top and at the bottom, which is where the shape on
    /// paper ends. A real via ends in tracks.
    #[cfg(test)]
    pub fn coaxial(&self) -> [f64; 2] {
        [self.gaps[0], self.gaps[self.gaps.len() - 1]].map(|gap| {
            let plain = MAGNETIC * LIGHT / (2.0 * PI);
            plain / gap.permittivity.sqrt() * self.volt(0)
        })
    }

    /// What one volt is in the figures of the ordinary pattern.
    fn volt(&self, barrel: usize) -> f64 {
        (self.barrels[barrel].opening / self.barrels[barrel].radius).ln()
    }

    /// For each barrel that is open somewhere. The field in the opening of a ground via hardly matters
    /// to the signal, so the ordinary pattern does for those.
    fn patterns(&self, size: Size, store: &Store) -> Option<Vec<Option<Arc<Patterns>>>> {
        let one = |(number, barrel): (usize, &Barrel)| {
            if !barrel.meets.contains(&Meets::Open) {
                return Some(None);
            }
            let size = if number < self.signals { size } else { Size::PLAIN };
            store.patterns(barrel.radius, barrel.opening, size).map(Some)
        };
        self.barrels.iter().enumerate().map(one).collect()
    }

    fn places(&self, patterns: &[Option<Arc<Patterns>>]) -> (Places, usize) {
        let mut count = 0;
        let planes = 0..=self.gaps.len();
        let places = planes.map(|plane| {
            let one = |(barrel, patterns): (&Barrel, &Option<Arc<Patterns>>)| {
                let open = patterns.as_ref().filter(|_| barrel.meets[plane] == Meets::Open)?;
                count += open.list.len();
                Some(count - open.list.len())
            };
            self.barrels.iter().zip(patterns).map(one).collect()
        });
        (places.collect(), count)
    }

    /// The coaxial lines at both ends of the signal vias. The ordinary pattern is left to the ports.
    fn add_lines(&self, whole: &mut Matrix, patterns: &[Option<Arc<Patterns>>], places: &Places, hertz: Number) {
        let speed = hertz * 2.0 * PI;
        let ends = [(0, self.gaps.first()), (self.gaps.len(), self.gaps.last())];
        for (plane, gap) in ends {
            let Some(permittivity) = gap.map(|g| g.permittivity) else {
                return;
            };
            let wave = (speed / LIGHT).powi(2) * permittivity;
            for signal in 0..self.signals {
                let (Some(open), Some(start)) = (&patterns[signal], places[plane][signal]) else {
                    continue;
                };
                for (i, pattern) in open.list.iter().enumerate() {
                    let fade = outwards(-wave + pattern.cutoff.powi(2));
                    let carries = match pattern.kind {
                        Kind::Tem => continue,
                        Kind::Te => fade / (J * speed * MAGNETIC),
                        Kind::Tm => J * speed * ELECTRIC * permittivity / fade,
                    };
                    whole[(start + i, start + i)] += carries * pattern.norm;
                }
            }
        }
    }
}

/// Where each unknown of a space goes among all of them, for one of its planes.
fn starts(rounds: &[Round], present: &[usize], places: &[Option<usize>]) -> Vec<Option<usize>> {
    let each = rounds.iter().zip(present).flat_map(|(round, &b)| {
        let count = round.patterns.as_ref().map_or(0, |p| p.list.len());
        (0..count).map(move |i| Some(places[b]? + i))
    });
    each.collect()
}

fn add_openings(whole: &mut Matrix, part: &Matrix, rows: &[Option<usize>], columns: &[Option<usize>]) {
    for (i, row) in rows.iter().enumerate() {
        for (j, column) in columns.iter().enumerate() {
            if let (Some(row), Some(column)) = (row, column) {
                whole[(*row, *column)] += part[(i, j)];
            }
        }
    }
}

/// Only some of the unknowns left. The others find their own level.
fn first_of_each(whole: &Matrix, first: &[usize], volts: &[f64]) -> Option<Matrix> {
    let rest: Vec<usize> = (0..whole.rows()).filter(|i| !first.contains(i)).collect();
    let block = |rows: &[usize], columns: &[usize]| {
        Matrix::from_fn(rows.len(), columns.len(), |i, j| whole[(rows[i], columns[j])])
    };
    let mut answer = block(first, first);
    if !rest.is_empty() {
        let levels = block(&rest, &rest).solve(block(&rest, first))?;
        answer.add(-1.0, &block(first, &rest).times(&levels));
    }
    let scaled = Matrix::from_fn(first.len(), first.len(), |i, j| answer[(i, j)] * volts[i] * volts[j]);
    scaled.is_finite().then_some(scaled)
}
