//! Shapes whose answer is known on paper.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use super::compare;
use crate::impedance::Answer;
use crate::impedance::answer::{answer, on_grid};
use crate::impedance::place::Spot;
use crate::impedance::shape::{Corner, Edge, Face, Shape};
use crate::impedance::stackup::{Medium, skin_resistance};

/// Ohms of empty space.
pub(super) const SPACE: f64 = 376.730_313_67;

fn medium(permittivity: f64, loss_tangent: f64) -> Medium {
    Medium {
        permittivity,
        loss_tangent,
        slope: 0.0,
    }
}

fn solved(shape: &Shape, fineness: f64) -> Answer {
    let (field, matrices) = on_grid(shape, fineness).unwrap();
    answer(shape, &field, &matrices)
}

fn copper(track: Option<usize>, outside: Medium, angle: Option<f64>) -> Face {
    Face::Copper {
        track,
        outside,
        roughness: 0.0,
        corners: [angle; 2],
    }
}

/// A closed ring of edges with the circle's own area. Clockwise, so that its left side is outside.
fn ring(radius: f64, sides: usize, outward: bool, face: Face) -> Vec<Edge> {
    let turn = TAU / sides as f64;
    let r = radius * (turn / turn.sin()).sqrt();
    let at = |i: usize| {
        let (s, c) = (turn * i as f64).sin_cos();
        [r * s, r * c]
    };
    let edge = |i: usize| {
        let (from, to) = if outward {
            (at(i), at(i + 1))
        } else {
            (at(i + 1), at(i))
        };
        Edge { from, to, face }
    };
    (0..sides).map(edge).collect()
}

/// Flat copper without thickness at some height.
fn sheet(left: f64, right: f64, y: f64, track: Option<usize>, outside: Medium, shape: &mut Shape) {
    let ends = [[left, y], [right, y]];
    shape.edges.push(Edge {
        from: ends[0],
        to: ends[1],
        face: copper(track, outside, None),
    });
    if track.is_some() {
        shape.corners.extend(ends.map(|at| Corner {
            at,
            detail: (right - left) * 5e-4,
        }));
        shape.direct.push(0.0);
    }
}

/// K(k) / K(k'), by the arithmetic and geometric mean.
pub(super) fn elliptic_ratio(k: f64) -> f64 {
    let mean = |mut b: f64| {
        let mut a = 1.0;
        for _ in 0..40 {
            (a, b) = ((a + b) / 2.0, (a * b).sqrt());
        }
        a
    };
    mean(k) / mean((1.0 - k * k).sqrt())
}

/// Strips without thickness between planes one apart.
fn between_planes(strips: &[[f64; 2]], height: f64, inside: Medium) -> Shape {
    let mut shape = Shape::default();
    sheet(-20.0, 20.0, 0.0, None, inside, &mut shape);
    sheet(-20.0, 20.0, 1.0, None, inside, &mut shape);
    for (i, s) in strips.iter().enumerate() {
        sheet(s[0], s[1], height, Some(i), inside, &mut shape);
    }
    shape
}

#[test]
fn coaxial_line() {
    let (a, b) = (0.5e-3, 1.75e-3);
    let mut shape = Shape::default();
    shape
        .edges
        .extend(ring(a, 120, true, copper(Some(0), medium(2.5, 0.01), None)));
    shape
        .edges
        .extend(ring(b, 120, false, copper(None, medium(2.5, 0.01), None)));
    shape.direct = vec![0.0];
    let line = &solved(&shape, 1.0).tracks[0];
    compare(
        "Coaxial, impedance",
        line.impedance,
        SPACE / TAU / 2.5f64.sqrt() * (b / a).ln(),
        0.05,
    );
    compare("Coaxial, dielectric constant", line.permittivity, 2.5, 0.01);
    let loss = line.at(1e9);
    let ohms = skin_resistance(1e9) / TAU * (1.0 / a + 1.0 / b);
    compare(
        "Coaxial, copper loss at 1 GHz",
        loss.copper_loss,
        8.685_89 * ohms / 2.0 / loss.impedance,
        0.1,
    );
    let decay = PI * 1e9 * loss.delay * 0.01;
    compare(
        "Coaxial, dielectric loss at 1 GHz",
        loss.dielectric_loss,
        8.685_89 * decay,
        0.05,
    );
}

#[test]
fn coaxial_line_with_two_insulations() {
    // Flat panels on a curved face between insulations miss its bend, so this one takes many of
    // them. The faces of a board are flat.
    let (a, m, b) = (0.5e-3, 1.0e-3, 1.75e-3);
    let (inner, outer) = (medium(4.5, 0.02), medium(2.0, 0.001));
    let mut shape = Shape::default();
    shape.edges.extend(ring(a, 120, true, copper(Some(0), inner, None)));
    let between = Face::Insulation {
        left: outer,
        right: inner,
    };
    shape.edges.extend(ring(m, 480, true, between));
    shape.edges.extend(ring(b, 120, false, copper(None, outer, None)));
    shape.direct = vec![0.0];
    let answer = solved(&shape, 1.0);
    let line = &answer.tracks[0];
    let (x, y) = ((m / a).ln() / 4.5, (b / m).ln() / 2.0);
    let constant = (b / a).ln() / (x + y);
    compare(
        "Coaxial in two layers, dielectric constant",
        line.permittivity,
        constant,
        0.1,
    );
    let tangent = (x * 0.02 + y * 0.001) / (x + y);
    let decay = PI * 1e9 * line.at(1e9).delay * tangent;
    compare(
        "Coaxial in two layers, dielectric loss",
        line.at(1e9).dielectric_loss,
        8.685_89 * decay,
        0.6,
    );
}

#[test]
fn square_coaxial_line() {
    // Outside twice the inside: 10.2341 times the electric constant, by conformal mapping.
    let mut shape = Shape::default();
    let square = |h: f64| [[-h, -h], [-h, h], [h, h], [h, -h]];
    let mut add = |ring: [Spot; 4], track: Option<usize>, angle: f64| {
        for i in 0..4 {
            shape.edges.push(Edge {
                from: ring[i],
                to: ring[(i + 1) % 4],
                face: copper(track, Medium::AIR, Some(angle)),
            });
            shape.corners.push(Corner {
                at: ring[i],
                detail: 0.01,
            });
        }
    };
    add(square(1.0), Some(0), FRAC_PI_2);
    let mut outer = square(2.0);
    outer.reverse();
    add(outer, None, 3.0 * FRAC_PI_2);
    shape.direct = vec![0.0];
    for fineness in [0.5, 1.0, 2.0] {
        let line = &solved(&shape, fineness).tracks[0];
        compare("Square coaxial, 2 to 1", line.impedance, SPACE / 10.2341, 0.2);
    }
}

#[test]
fn stripline_of_no_thickness() {
    for width in [0.1, 0.5, 1.0, 3.0] {
        let shape = between_planes(&[[-width / 2.0, width / 2.0]], 0.5, medium(4.0, 0.0));
        let line = &solved(&shape, 1.0).tracks[0];
        let k = 1.0 / (FRAC_PI_2 * width).cosh();
        let truth = SPACE / 4.0 / 2.0 * elliptic_ratio(k);
        compare(
            &format!("Stripline, width {width} of the height"),
            line.impedance,
            truth,
            0.2,
        );
    }
}

#[test]
fn stripline_off_centre() {
    // A thin strip acts as a round wire of half its width, exactly so as the strip gets narrow.
    for height in [0.1, 0.25, 0.5] {
        let shape = between_planes(&[[-0.005, 0.005]], height, medium(4.0, 0.0));
        let line = &solved(&shape, 1.0).tracks[0];
        let truth = SPACE / TAU / 2.0 * (8.0 / (PI * 0.01) * (PI * height).sin()).ln();
        compare(
            &format!("Narrow stripline {height} of the way up"),
            line.impedance,
            truth,
            0.1,
        );
    }
}

#[test]
fn stripline_pairs_of_no_thickness() {
    for (w, s) in [(0.2, 0.1), (0.5, 0.2), (1.0, 0.05), (0.3, 1.0)] {
        let shape = between_planes(
            &[[-w - s / 2.0, -s / 2.0], [s / 2.0, w + s / 2.0]],
            0.5,
            medium(4.0, 0.0),
        );
        let pair = solved(&shape, 1.0).pair.unwrap();
        let (x, y) = ((FRAC_PI_2 * w).tanh(), (FRAC_PI_2 * (w + s)).tanh());
        let truth = |k: f64| SPACE / 4.0 / 2.0 / elliptic_ratio(k);
        compare(
            &format!("Stripline pair {w}, gap {s}, even"),
            pair.even(),
            truth(x * y),
            0.3,
        );
        compare(
            &format!("Stripline pair {w}, gap {s}, odd"),
            pair.odd(),
            truth(x / y),
            0.3,
        );
    }
}

#[test]
fn coplanar_line_without_a_plane() {
    for (w, s) in [(1.0, 0.5), (1.0, 0.1), (0.2, 0.5)] {
        let mut shape = Shape::default();
        sheet(-w / 2.0, w / 2.0, 0.0, Some(0), Medium::AIR, &mut shape);
        let edge = w / 2.0 + s;
        for (left, right, end) in [(-100.0, -edge, -edge), (edge, 100.0, edge)] {
            sheet(left, right, 0.0, None, Medium::AIR, &mut shape);
            shape.corners.push(Corner {
                at: [end, 0.0],
                detail: s * 5e-4,
            });
        }
        let line = &solved(&shape, 1.0).tracks[0];
        let truth = SPACE / 4.0 / elliptic_ratio(w / (w + 2.0 * s));
        compare(&format!("Coplanar, width {w}, gap {s}"), line.impedance, truth, 0.3);
    }
}
