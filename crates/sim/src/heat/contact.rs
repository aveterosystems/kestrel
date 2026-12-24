//! Tying copper to the plane of laminate it lies on.

use std::collections::BTreeMap;

use crate::equations::Entry;
use crate::mesh::{Sheet, Square, Xy, corner_weights, quadrature_or_full};

/// Square metres of copper at a place, for one of its corners or squares.
pub(super) type Lump = (u32, f64, Xy);

/// Where copper touches the laminate.
#[derive(Clone)]
pub(super) struct Touching {
    /// The share of each corner of the copper.
    pub corners: Vec<Lump>,
    /// For squares that lie on smaller ones, the corners of pieces as small as those. Large squares
    /// would touch them in a few points only.
    pub pieces: Vec<Lump>,
}

impl Touching {
    pub(super) fn new(copper: &Sheet, plane: &Sheet) -> Self {
        let mut touching = Self {
            corners: no_lumps(copper),
            pieces: Vec::new(),
        };
        let sides = plane.cells.iter().map(|c| plane.square(c).side);
        let least = sides.fold(f64::MAX, f64::min);
        for (i, c) in (0..).zip(&copper.cells) {
            let whole = copper.square(c);
            let mut todo = vec![(whole, c.clip.as_deref().cloned())];
            while let Some((sq, clip)) = todo.pop() {
                if lies_on_smaller(sq, plane, least) {
                    let parts = clip.map_or([const { None }; 4], |c| c.quarters(sq.mid()).map(Some));
                    let square = |i: usize| Square {
                        min: [0, 1].map(|k| (sq.min[k] + sq.corner(i)[k]) / 2.0),
                        side: sq.side / 2.0,
                    };
                    todo.extend(parts.into_iter().enumerate().map(|(i, part)| (square(i), part)));
                    continue;
                }
                for (p, w) in quadrature_or_full(clip.as_ref(), sq) {
                    let m2 = w * (sq.side * 1e-9).powi(2);
                    let at = [0, 1].map(|k| sq.min[k] + p[k] * sq.side);
                    if sq.side < whole.side {
                        touching.pieces.push((i, m2, at));
                        continue;
                    }
                    for (&n, w) in c.nodes.iter().zip(corner_weights(p)) {
                        gather(&mut touching.corners[n as usize], m2 * w, at);
                    }
                }
            }
        }
        touching
    }
}

/// Whether some square of the plane under this one is much smaller. `least` is the smallest of all.
fn lies_on_smaller(sq: Square, plane: &Sheet, least: f64) -> bool {
    let quarter = |i| [0, 1].map(|k| (sq.corner(i)[k] + sq.mid()[k]) / 2.0);
    let side = |i| {
        let under = plane.near(quarter(i));
        under.map_or(f64::MAX, |c| plane.square(&plane.cells[c]).side)
    };
    sq.side > 1.5 * least && (0..4).any(|i| sq.side > 1.5 * side(i))
}

/// An empty lump for each corner.
pub(super) fn no_lumps(sheet: &Sheet) -> Vec<Lump> {
    (0..sheet.nodes() as u32).map(|n| (n, 0.0, [0.0; 2])).collect()
}

/// Adds some copper to a lump, which lies at the middle of all it holds.
pub(super) fn gather(lump: &mut Lump, m2: f64, at: Xy) {
    lump.1 += m2;
    if lump.1 != 0.0 {
        (0..2).for_each(|k| lump.2[k] += (at[k] - lump.2[k]) * m2 / lump.1);
    }
}

/// Ties copper to a plane of laminate where they touch, `g` W/K for each square metre. Each lump is
/// tied to what the plane has at that very place. Ties to the plane's own corners around it would
/// carry heat sideways as well. `first` is where the values of the copper and of the plane start.
pub(super) fn bond([copper, plane]: [&Sheet; 2], first: [u32; 2], touching: &Touching, g: f64) -> Vec<Entry> {
    let mut bond = Bond {
        copper,
        plane,
        first,
        ties: Vec::new(),
        under: BTreeMap::new(),
    };
    for &(corner, m2, at) in touching.corners.iter().filter(|c| c.1 != 0.0) {
        bond.add_corner(corner, g * m2, at);
    }
    for run in touching.pieces.chunk_by(|a, b| a.0 == b.0) {
        bond.add_pieces(run, g);
    }
    for (cell, k) in bond.under {
        plane.scatter(&plane.cells[cell].nodes, &k, |i, j, v| {
            bond.ties.push((first[1] + i, first[1] + j, v))
        });
    }
    bond.ties
}

/// What the corners of two squares have to do with each other.
type Corners = [[f64; 4]; 4];

fn add(k: &mut Corners, g: f64, a: [f64; 4], b: [f64; 4]) {
    (0..4).for_each(|i| (0..4).for_each(|j| k[i][j] += g * a[i] * b[j]));
}

struct Bond<'a> {
    copper: &'a Sheet,
    plane: &'a Sheet,
    first: [u32; 2],
    ties: Vec<Entry>,
    /// What each square of the plane gets among its own corners.
    under: BTreeMap<usize, Corners>,
}

impl Bond<'_> {
    /// The square of the plane at a place, and the weights of its corners there.
    fn below(&self, at: Xy) -> Option<(usize, [f64; 4])> {
        let cell = self.plane.near(at)?;
        let local = self.plane.square(&self.plane.cells[cell]).local(at);
        Some((cell, corner_weights(local.map(|v| v.clamp(0.0, 1.0)))))
    }

    /// Ties one corner of the copper to one of the plane.
    fn cross(&mut self, own: u32, n: u32, g: f64) {
        for &(i, w) in self.copper.ties(own) {
            for &(j, v) in self.plane.ties(n) {
                let (i, j, g) = (self.first[0] + i, self.first[1] + j, -g * w * v);
                self.ties.extend([(i, j, g), (j, i, g)]);
            }
        }
    }

    fn add_corner(&mut self, corner: u32, g: f64, at: Xy) {
        let Some((cell, weights)) = self.below(at) else { return };
        let (copper, plane) = (self.copper, self.plane);
        let (own, first) = (copper.ties(corner), self.first[0]);
        for &(i, w) in own {
            self.ties
                .extend(own.iter().map(|&(j, v)| (first + i, first + j, g * w * v)));
        }
        for (&n, w) in plane.cells[cell].nodes.iter().zip(weights) {
            self.cross(corner, n, g * w);
        }
        add(self.under.entry(cell).or_default(), g, weights, weights);
    }

    /// Adds the pieces of one square of copper.
    fn add_pieces(&mut self, run: &[Lump], g: f64) {
        let (copper, plane, first) = (self.copper, self.plane, self.first[0]);
        let cell = &copper.cells[run[0].0 as usize];
        let mut own = Corners::default();
        let mut met: BTreeMap<usize, Corners> = BTreeMap::new();
        for &(_, m2, at) in run {
            let Some((there, weights)) = self.below(at) else {
                continue;
            };
            let here = corner_weights(copper.square(cell).local(at));
            add(&mut own, g * m2, here, here);
            add(met.entry(there).or_default(), g * m2, here, weights);
            add(self.under.entry(there).or_default(), g * m2, weights, weights);
        }
        copper.scatter(&cell.nodes, &own, |i, j, v| self.ties.push((first + i, first + j, v)));
        for (there, k) in met {
            for (&a, row) in cell.nodes.iter().zip(k) {
                for (&b, g) in plane.cells[there].nodes.iter().zip(row) {
                    self.cross(a, b, g);
                }
            }
        }
    }
}
