//! Meshes of shapes whose answers are known exactly.

use std::collections::HashSet;

use ecad_model::{MM, Point, mm};
use i_overlay::core::fill_rule::FillRule;

use super::moments::quadrature;
use super::*;
use crate::copper::{capsule, circle, join};
use crate::sets::Sets;

const SIZES: Sizes = Sizes {
    largest: 1e6,
    smallest: 1e5,
};

fn sheet(rings: &[Vec<Point>]) -> Sheet {
    Sheet::new(rings, SIZES, &[], &HashSet::new())
}

fn area(s: &Sheet) -> f64 {
    s.cells
        .iter()
        .map(|c| c.moments[0] * s.square(c).side.powi(2))
        .sum::<f64>()
        / (MM * MM) as f64
}

fn slab(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point> {
    vec![
        Point::mm(x0, y0),
        Point::mm(x1, y0),
        Point::mm(x1, y1),
        Point::mm(x0, y1),
    ]
}

#[test]
fn the_mesh_holds_all_the_copper_and_no_more() {
    let mut hole = circle(Point::mm(5.0, 5.0), mm(1.3) as f64);
    hole.reverse();
    let s = sheet(&[slab(0.0, 0.0, 10.0, 7.0), hole]);
    let exact = 70.0 - std::f64::consts::PI * 1.69;
    assert!((area(&s) - exact).abs() < 1e-3, "{}", area(&s));
    assert!(s.find([mm(5.0) as f64, mm(5.0) as f64]).is_none());
    assert!(s.find([mm(1.0) as f64, mm(1.0) as f64]).is_some());
}

/// A straight track at any angle, with squares larger or smaller than it is wide, must accept
/// an even slope along it as an exact solution: no current appears or vanishes on the way.
#[test]
fn a_slanted_track_is_exact_whatever_the_square_size() {
    for (angle, width) in [(0.0f64, 0.3), (17.0, 0.3), (45.0, 0.12), (73.0, 2.4)] {
        let dir = [angle.to_radians().cos(), angle.to_radians().sin()];
        let end = Point::mm(30.0 * dir[0], 30.0 * dir[1]);
        let s = sheet(&[capsule(Point::ZERO, end, mm(width) as f64)]);
        let mut flow = vec![0.0; s.free];
        let mut along = vec![0.0f64; s.free];
        for c in &s.cells {
            let (sq, k) = (s.square(c), stiffness(&c.moments));
            let v = |i: usize| (sq.corner(i)[0] * dir[0] + sq.corner(i)[1] * dir[1]) / MM as f64;
            for (a, row) in k.iter().enumerate() {
                let i: f64 = (0..4).map(|b| row[b] * v(b)).sum();
                for &(j, w) in s.ties(c.nodes[a]) {
                    flow[j as usize] += w * i;
                    if s.ties(c.nodes[a]).len() == 1 {
                        along[j as usize] = v(a);
                    }
                }
            }
        }
        for i in 0..s.free {
            // The round ends reach one square's diagonal inwards.
            if (2.0..28.0).contains(&along[i]) {
                // The slope is 1 V/mm, so the track carries `width` amps for 1 S per square.
                assert!(flow[i].abs() < 1e-6 * width, "{angle}°: {} at {} mm", flow[i], along[i]);
            }
        }
    }
}

#[test]
fn copper_across_a_gap_stays_apart() {
    // Two tracks closer together than one square, joined only at one end.
    let gap = 0.03;
    let u = [
        slab(0.0, 0.0, 10.0, 1.0),
        slab(0.0, 1.0 + gap, 10.0, 2.0),
        slab(-1.0, 0.0, 0.0, 2.0),
    ];
    for joined in [true, false] {
        let rings = join(&u[..if joined { 3 } else { 2 }], FillRule::NonZero);
        let s = sheet(&rings);
        let mut sets = Sets::new(s.free);
        for c in &s.cells {
            let all: Vec<u32> = c.nodes.iter().flat_map(|&n| s.ties(n)).map(|t| t.0).collect();
            all.iter().for_each(|&j| sets.join(all[0], j));
        }
        let mut value = |x: f64, y: f64| {
            let cell = &s.cells[s.find([mm(x) as f64, mm(y) as f64]).unwrap()];
            sets.find(s.ties(cell.nodes[0])[0].0)
        };
        assert_eq!(value(5.0, 0.5) == value(5.0, 1.5), joined);
    }
}

#[test]
fn an_overlay_measures_the_part_it_covers() {
    let s = sheet(&[slab(0.0, 0.0, 10.0, 10.0)]);
    let disc = circle(Point::mm(4.0, 4.0), mm(2.0) as f64);
    let cover = s.coverage(std::slice::from_ref(&disc));
    let total: f64 = s
        .cells
        .iter()
        .zip(&cover)
        .map(|(c, m)| m[0] * s.square(c).side.powi(2))
        .sum();
    assert!((total / 1e12 - std::f64::consts::PI * 4.0).abs() < 1e-3);
    // Exact up to the fourth power.
    let sq = Square {
        min: [0.0; 2],
        side: 1.0,
    };
    let half = Clip {
        points: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
        ends: vec![3],
    };
    let got: f64 = quadrature(&half, sq).iter().map(|([x, y], w)| x * x * y * y * w).sum();
    assert!((got - 1.0 / 18.0).abs() < 1e-12, "{got}");
}
