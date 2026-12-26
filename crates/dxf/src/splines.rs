//! Splines and ellipses, as cubic Bézier curves where that is exact and as lines within [`crate::TOLERANCE`]
//! where it is not.
//!
//! A spline of degree three or less is cut at its knots into Bézier curves, which is exact, as KiCad does with
//! tinyspline. A spline of higher degree, or a rational one, has no exact cubic form, so it becomes lines. An
//! ellipse becomes cubic curves short enough to stay within the tolerance, and a circular one an arc.

use std::f64::consts::{FRAC_PI_2, TAU};

use dxf::entities::{Ellipse, Spline};

use crate::entities::xy;
use crate::pieces::{P, Piece};

/// The pieces of a spline, with `tolerance` in the drawing's units. `None` when its knots and control points do
/// not fit together, or when it has no control points but only fit points.
pub(crate) fn spline(spline: &Spline, tolerance: f64) -> Option<Vec<Piece>> {
    let degree = usize::try_from(spline.degree_of_curve).ok().filter(|&d| d >= 1)?;
    let knots = &spline.knot_values;
    let count = spline.control_points.len();
    let weights = &spline.weight_values;
    let is_rational = weights.len() == count && weights.iter().any(|&w| w != weights[0]);
    let fits = count > degree && knots.len() == count + degree + 1 && knots.windows(2).all(|k| k[0] <= k[1]);
    if !fits || (is_rational && weights.iter().any(|&w| w <= 0.)) {
        return None;
    }
    let weight = |i: usize| if is_rational { weights[i] } else { 1. };
    let control: Vec<[f64; 3]> = (0..count)
        .map(|i| {
            let (p, w) = (xy(&spline.control_points[i]), weight(i));
            [p[0] * w, p[1] * w, w]
        })
        .collect();
    let mut pieces = Vec::new();
    for span in degree..count {
        if knots[span] < knots[span + 1] {
            let bezier = span_bezier(knots, &control, degree, span);
            curve(&bezier, !is_rational, tolerance, &mut pieces);
        }
    }
    Some(pieces)
}

/// The pieces of an ellipse, with `tolerance` in the drawing's units.
pub(crate) fn ellipse(ellipse: &Ellipse, tolerance: f64) -> Vec<Piece> {
    let centre = xy(&ellipse.center);
    let major = [ellipse.major_axis.x, ellipse.major_axis.y];
    let up = if ellipse.normal.z < 0. { -1. } else { 1. };
    let minor = [
        -major[1] * ellipse.minor_axis_ratio * up,
        major[0] * ellipse.minor_axis_ratio * up,
    ];
    let at = |u: f64, v: f64| {
        [
            centre[0] + u * major[0] + v * minor[0],
            centre[1] + u * major[1] + v * minor[1],
        ]
    };
    let start = ellipse.start_parameter;
    let mut sweep = (ellipse.end_parameter - start).rem_euclid(TAU);
    if sweep <= 1e-12 {
        sweep = TAU;
    }
    let radius = major[0].hypot(major[1]);
    if ellipse.minor_axis_ratio == 1. {
        let point = |t: f64| at(t.cos(), t.sin());
        return vec![if sweep == TAU {
            Piece::Circle(centre, radius)
        } else {
            Piece::Arc([point(start), point(start + sweep / 2.), point(start + sweep)])
        }];
    }
    let count = ellipse_pieces(sweep, radius, tolerance);
    let step = sweep / count as f64;
    let k = 4. / 3. * (step / 4.).tan();
    (0..count)
        .map(|i| {
            let (a, b) = (start + step * i as f64, start + step * (i + 1) as f64);
            let (sa, ca, sb, cb) = (a.sin(), a.cos(), b.sin(), b.cos());
            Piece::Bezier([
                at(ca, sa),
                at(ca - k * sa, sa + k * ca),
                at(cb + k * sb, sb - k * cb),
                at(cb, sb),
            ])
        })
        .collect()
}

/// How many cubic curves an ellipse of this major radius needs to stay within `tolerance`. A cubic curve over a
/// quarter of a unit circle strays by at most 5.5e-4, and by the sixth power of a shorter angle.
fn ellipse_pieces(sweep: f64, radius: f64, tolerance: f64) -> usize {
    let mut count = (sweep / FRAC_PI_2).ceil().max(1.) as usize;
    while radius * 5.5e-4 * (sweep / count as f64 / FRAC_PI_2).powi(6) > tolerance && count < 4096 {
        count += 1;
    }
    count
}

/// The Bézier control points of one span of a spline, each a blossom of the span's two knots.
fn span_bezier(knots: &[f64], control: &[[f64; 3]], degree: usize, span: usize) -> Vec<[f64; 3]> {
    let (from, to) = (knots[span], knots[span + 1]);
    (0..=degree)
        .map(|j| {
            let args: Vec<f64> = (0..degree).map(|r| if r < degree - j { from } else { to }).collect();
            blossom(knots, control, degree, span, &args)
        })
        .collect()
}

/// The polar form of the spline in one span, by de Boor's scheme with a different argument at each level.
fn blossom(knots: &[f64], control: &[[f64; 3]], degree: usize, span: usize, args: &[f64]) -> [f64; 3] {
    let mut d: Vec<[f64; 3]> = (0..=degree).map(|j| control[j + span - degree]).collect();
    for r in 1..=degree {
        let u = args[r - 1];
        for j in (r..=degree).rev() {
            let i = j + span - degree;
            let gap = knots[i + degree + 1 - r] - knots[i];
            let alpha = if gap == 0. { 0. } else { (u - knots[i]) / gap };
            d[j] = mix(d[j - 1], d[j], alpha);
        }
    }
    d[degree]
}

/// One Bézier curve of any degree, in weighted coordinates: exact when it can be, else lines.
fn curve(bezier: &[[f64; 3]], is_plain: bool, tolerance: f64, pieces: &mut Vec<Piece>) {
    let flat = |p: &[f64; 3]| [p[0] / p[2], p[1] / p[2]];
    let points: Vec<P> = bezier.iter().map(flat).collect();
    match (is_plain, points.len()) {
        (true, 2) => pieces.push(Piece::Line(points[0], points[1])),
        // Raised to the third degree, which is exact.
        (true, 3) => {
            let towards = |a: P, b: P| [a[0] + 2. / 3. * (b[0] - a[0]), a[1] + 2. / 3. * (b[1] - a[1])];
            pieces.push(Piece::Bezier([
                points[0],
                towards(points[0], points[1]),
                towards(points[2], points[1]),
                points[2],
            ]));
        }
        (true, 4) => pieces.push(Piece::Bezier([points[0], points[1], points[2], points[3]])),
        _ => flatten(bezier, tolerance, 0, pieces),
    }
}

/// Lines along a curve, split in half until the control points lie within `tolerance` of the line between its ends.
/// The curve lies inside its control points, rational or not, so the lines do too.
fn flatten(bezier: &[[f64; 3]], tolerance: f64, depth: u32, pieces: &mut Vec<Piece>) {
    let flat = |p: &[f64; 3]| [p[0] / p[2], p[1] / p[2]];
    let (start, end) = (flat(&bezier[0]), flat(&bezier[bezier.len() - 1]));
    let off = bezier
        .iter()
        .map(|p| distance_to_line(flat(p), start, end))
        .fold(0., f64::max);
    if off <= tolerance || depth >= 20 {
        pieces.push(Piece::Line(start, end));
        return;
    }
    let (first, second) = halves(bezier);
    flatten(&first, tolerance, depth + 1, pieces);
    flatten(&second, tolerance, depth + 1, pieces);
}

/// The two halves of a Bézier curve, by de Casteljau's scheme.
fn halves(bezier: &[[f64; 3]]) -> (Vec<[f64; 3]>, Vec<[f64; 3]>) {
    let mut row = bezier.to_vec();
    let (mut first, mut second) = (vec![row[0]], vec![row[row.len() - 1]]);
    while row.len() > 1 {
        row = row.windows(2).map(|w| mix(w[0], w[1], 0.5)).collect();
        first.push(row[0]);
        second.push(row[row.len() - 1]);
    }
    second.reverse();
    (first, second)
}

fn mix(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn distance_to_line(p: P, a: P, b: P) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx.hypot(dy);
    if length == 0. {
        return (p[0] - a[0]).hypot(p[1] - a[1]);
    }
    ((p[0] - a[0]) * dy - (p[1] - a[1]) * dx).abs() / length
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A clamped cubic spline with one inner knot is two Bézier curves that meet where the spline passes.
    #[test]
    fn a_cubic_spline_is_cut_into_exact_bezier_curves() {
        let knots = [0., 0., 0., 0., 1., 2., 2., 2., 2.];
        let control: Vec<[f64; 3]> = [[0., 0.], [1., 2.], [3., 2.], [4., 0.], [6., 1.]]
            .iter()
            .map(|p| [p[0], p[1], 1.])
            .collect();
        let first = span_bezier(&knots, &control, 3, 3);
        let second = span_bezier(&knots, &control, 3, 4);
        assert_eq!(first[0], [0., 0., 1.]);
        assert_eq!(second[3], [6., 1., 1.]);
        assert_eq!(first[3], second[0]);
        // The spline at its inner knot, by de Boor's scheme worked by hand: the curves meet there.
        let meet = blossom(&knots, &control, 3, 4, &[1., 1., 1.]);
        assert!((first[3][0] - meet[0]).abs() < 1e-12 && (first[3][1] - meet[1]).abs() < 1e-12);
        // Tangents agree across the knot, as a cubic spline with a single knot keeps them.
        let before = [first[3][0] - first[2][0], first[3][1] - first[2][1]];
        let after = [second[1][0] - second[0][0], second[1][1] - second[0][1]];
        assert!((before[0] * after[1] - before[1] * after[0]).abs() < 1e-12);
    }

    /// A rational quadratic with the weight of a quarter circle gives lines that stay on the circle.
    #[test]
    fn a_rational_spline_becomes_lines_within_the_tolerance() {
        let w = std::f64::consts::FRAC_1_SQRT_2;
        let bezier = [[1., 0., 1.], [w, w, w], [0., 1., 1.]];
        let mut pieces = Vec::new();
        curve(&bezier, false, 1e-6, &mut pieces);
        assert!(pieces.len() > 8);
        for piece in &pieces {
            let Piece::Line(a, b) = piece else { panic!("not a line") };
            let middle = [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
            assert!((a[0].hypot(a[1]) - 1.).abs() < 1e-9);
            assert!(1. - middle[0].hypot(middle[1]) <= 1e-6);
        }
    }

    #[test]
    fn longer_ellipses_take_more_pieces() {
        assert_eq!(ellipse_pieces(TAU, 0.001, 1e-3), 4);
        assert!(ellipse_pieces(TAU, 100., 1e-3) > ellipse_pieces(TAU, 10., 1e-3));
        let count = ellipse_pieces(TAU, 100., 1e-3);
        assert!(100. * 5.5e-4 * (TAU / count as f64 / FRAC_PI_2).powi(6) <= 1e-3);
    }
}
