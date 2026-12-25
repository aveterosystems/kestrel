//! The shapes a pad can be flashed with.

use std::f64::consts::{PI, TAU};

use ecad_model::{Nm, Point, Polygon};

use super::areas::TOLERANCE;

/// A round spot, or a corner when its width is zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Disc {
    pub at: Point,
    pub width: Nm,
}

/// A shape relative to where it is flashed, already turned.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Aperture {
    /// A band stretched around discs, which come in clockwise order on screen. This holds every
    /// round, square, oval, rounded, chamfered and slanted pad exactly.
    Hull(Vec<Disc>),
    Areas(Vec<Polygon>),
}

impl Aperture {
    pub(crate) fn circle(width: Nm) -> Self {
        Self::Hull(vec![Disc { at: Point::ZERO, width }])
    }

    /// A band around discs, turned by `angle` degrees. The same shape always gives the same value.
    pub(crate) fn hull(discs: impl IntoIterator<Item = Disc>, angle: f64) -> Self {
        let mut discs: Vec<Disc> = discs
            .into_iter()
            .map(|d| Disc {
                at: d.at.rotated(angle),
                ..d
            })
            .collect();
        discs.dedup();
        if discs.len() > 1 && discs.first() == discs.last() {
            discs.pop();
        }
        let first = (0..discs.len()).min_by_key(|&i| discs[i]).unwrap_or(0);
        discs.rotate_left(first);
        Self::Hull(discs)
    }

    /// The edge as closed rings, never further than [`TOLERANCE`] from the real one.
    pub(crate) fn outline(&self) -> Vec<Polygon> {
        match self {
            Self::Hull(discs) => vec![vec![hull_outline(discs)]],
            Self::Areas(areas) => areas.clone(),
        }
    }
}

/// Where a band around the discs leaves each and reaches the next.
pub(crate) fn tangents(discs: &[Disc]) -> Vec<[[f64; 2]; 2]> {
    let next = discs.iter().cycle().skip(1);
    let pairs = discs.iter().zip(next).filter(|(a, b)| a.at != b.at);
    pairs.map(|(a, b)| tangent(a, b)).collect()
}

fn tangent(a: &Disc, b: &Disc) -> [[f64; 2]; 2] {
    let d = b.at - a.at;
    let (dx, dy) = (d.x as f64, d.y as f64);
    let (ra, rb) = (a.width as f64 / 2.0, b.width as f64 / 2.0);
    let long = dx.hypot(dy);
    let lean = ((ra - rb) / long).clamp(-1.0, 1.0);
    let across = (1.0 - lean * lean).sqrt();
    // The way out of the band, square to its edge.
    let out = [(dx * lean + dy * across) / long, (dy * lean - dx * across) / long];
    let edge = |c: Point, r: f64| [c.x as f64 + out[0] * r, c.y as f64 + out[1] * r];
    [edge(a.at, ra), edge(b.at, rb)]
}

fn hull_outline(discs: &[Disc]) -> Vec<Point> {
    let mut ring = vec![];
    let lines = tangents(discs);
    if let ([], [disc, ..]) = (&*lines, discs) {
        fan(&mut ring, disc, 0.0, TAU);
    }
    let way = |[a, b]: [[f64; 2]; 2]| (b[1] - a[1]).atan2(b[0] - a[0]) - PI / 2.0;
    for (i, disc) in discs.iter().enumerate().take(lines.len()) {
        // The line before this one ends at the disc, and this one leaves it.
        let before = way(lines[(i + lines.len() - 1) % lines.len()]);
        let turn = (way(lines[i]) - before).rem_euclid(TAU);
        fan(&mut ring, disc, before, turn);
    }
    ring.dedup();
    if ring.len() > 1 && ring.first() == ring.last() {
        ring.pop();
    }
    ring
}

/// Adds the points of an arc around a disc, or its middle when it is a corner.
pub(super) fn fan(ring: &mut Vec<Point>, disc: &Disc, from: f64, by: f64) {
    let r = disc.width as f64 / 2.0;
    if r < 1.0 {
        return ring.push(disc.at);
    }
    let step = 2.0 * (1.0 - (TOLERANCE as f64 / r).min(1.0)).acos();
    let n = (by.abs() / step).ceil().max(1.0) as usize;
    ring.extend((0..=n).map(|i| {
        let (s, c) = (from + by * i as f64 / n as f64).sin_cos();
        disc.at + Point::new((r * c).round() as Nm, (r * s).round() as Nm)
    }));
}

/// Shapes that IPC-2581 and ODB++ have names for, with their sizes.
#[derive(Debug, PartialEq)]
pub(crate) enum Standard {
    Circle(Nm),
    Rect(Nm, Nm),
    Oval(Nm, Nm),
    Rounded(Nm, Nm, Nm),
}

impl Aperture {
    /// What the shape is, if it is one of the plain ones.
    pub(crate) fn standard(&self) -> Option<Standard> {
        let Aperture::Hull(discs) = self else {
            return None;
        };
        let width = discs.first()?.width;
        if discs.iter().any(|d| d.width != width) {
            return None;
        }
        match discs.as_slice() {
            [Disc { at: Point::ZERO, .. }] if width > 0 => Some(Standard::Circle(width)),
            [a, b] if a.at == -b.at && width > 0 && (a.at.x == 0 || a.at.y == 0) => {
                let (w, h) = (2 * a.at.x.abs(), 2 * a.at.y.abs());
                Some(Standard::Oval(w + width, h + width))
            }
            [_, _, _, _] => {
                let (w, h) = centred_box(discs)?;
                match width {
                    0 => Some(Standard::Rect(w, h)),
                    _ => Some(Standard::Rounded(w + width, h + width, width / 2)),
                }
            }
            _ => None,
        }
    }
}

/// The size of an upright box centred on 0, 0 whose corners are these points.
fn centred_box(discs: &[Disc]) -> Option<(Nm, Nm)> {
    let (x, y) = (discs[0].at.x.abs(), discs[0].at.y.abs());
    let corners = [(1, 1), (1, -1), (-1, 1), (-1, -1)].map(|(sx, sy)| Point::new(sx * x, sy * y));
    let is_box = x > 0 && y > 0 && corners.iter().all(|c| discs.iter().any(|d| d.at == *c));
    is_box.then_some((2 * x, 2 * y))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hull(width: Nm, points: &[(Nm, Nm)]) -> Aperture {
        Aperture::Hull(
            points
                .iter()
                .map(|&(x, y)| Disc {
                    at: Point::new(x, y),
                    width,
                })
                .collect(),
        )
    }

    #[test]
    fn plain_pads_get_the_files_own_shapes() {
        assert_eq!(Aperture::circle(10).standard(), Some(Standard::Circle(10)));
        let corners = [(5, 3), (5, -3), (-5, -3), (-5, 3)];
        assert_eq!(hull(0, &corners).standard(), Some(Standard::Rect(10, 6)));
        assert_eq!(hull(2, &corners).standard(), Some(Standard::Rounded(12, 8, 1)));
        assert_eq!(hull(4, &[(-3, 0), (3, 0)]).standard(), Some(Standard::Oval(10, 4)));
        assert_eq!(hull(0, &[(5, 3), (5, -3), (-5, -3), (-4, 3)]).standard(), None);
        assert_eq!(hull(4, &[(-3, 1), (3, -1)]).standard(), None);
    }

    use crate::image::areas::twice_area;

    fn disc(x: Nm, y: Nm, width: Nm) -> Disc {
        Disc {
            at: Point::new(x, y),
            width,
        }
    }

    #[test]
    fn a_band_has_the_area_it_should() {
        let r = 200_000.0;
        let corners = [
            disc(0, 0, 400_000),
            disc(600_000, 0, 400_000),
            disc(600_000, 100_000, 400_000),
            disc(0, 100_000, 400_000),
        ];
        let round = 0.6e6 * 0.1e6 + 2.0 * r * 0.7e6 + PI * r * r;
        let oval = 2.0 * r * 0.6e6 + PI * r * r;
        for (discs, exact) in [
            (&corners[..], round),
            (&corners[..2], oval),
            (&corners[..1], PI * r * r),
        ] {
            let Aperture::Hull(discs) = Aperture::hull(discs.iter().copied(), 30.0) else {
                unreachable!()
            };
            let area = twice_area(&hull_outline(&discs)) as f64 / 2.0;
            assert!((area / exact - 1.0).abs() < 0.01, "{area} {exact}");
        }
    }

    #[test]
    fn a_corner_beside_a_round_disc_is_reached_by_a_tangent() {
        let discs = [disc(0, 0, 200_000), disc(500_000, 0, 0)];
        for [a, b] in tangents(&discs) {
            let along = [b[0] - a[0], b[1] - a[1]];
            let disc_end = if a[0].hypot(a[1]) < 150_000.0 { a } else { b };
            let dot = along[0] * disc_end[0] + along[1] * disc_end[1];
            assert!(dot.abs() < 1.0, "{dot}");
            assert!((disc_end[0].hypot(disc_end[1]) - 100_000.0).abs() < 1e-3);
        }
    }

    #[test]
    fn half_a_turn_of_an_oval_is_the_same_oval() {
        let discs = [disc(-300_000, 0, 200_000), disc(300_000, 0, 200_000)];
        assert_eq!(Aperture::hull(discs, 40.0), Aperture::hull(discs, 220.0));
    }
}
