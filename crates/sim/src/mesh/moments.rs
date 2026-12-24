//! Sums over the copper in a square: how much there is, where it lies and how well it conducts.

use super::{Clip, Square, Xy};

/// Integrals over the copper in a square, in units of the square: 1, x, y, x², y².
pub(crate) type Moments = [f64; 5];

pub(crate) const FULL: Moments = [1.0, 0.5, 0.5, 1.0 / 3.0, 1.0 / 3.0];

/// Points and weights that integrate anything up to the fourth power exactly over the copper in a
/// square, in units of the square. Triangles from the middle to each edge add up, signs and all.
pub(crate) fn quadrature(clip: &Clip, square: Square) -> Vec<(Xy, f64)> {
    const A: (f64, f64) = (0.445_948_490_915_965, 0.223_381_589_678_011);
    const B: (f64, f64) = (0.091_576_213_509_771, 0.109_951_743_655_322);
    let mut out = Vec::new();
    let turn = signed_area(clip, square).signum();
    for (p, q) in clip.edges() {
        let (p, q) = (square.local(p), square.local(q));
        let area = turn * ((p[0] - 0.5) * (q[1] - 0.5) - (q[0] - 0.5) * (p[1] - 0.5)) / 2.0;
        if area == 0.0 {
            continue;
        }
        for (a, w) in [A, B] {
            let c = 1.0 - 2.0 * a;
            for [u, v, k] in [[a, a, c], [a, c, a], [c, a, a]] {
                out.push(([u * 0.5 + v * p[0] + k * q[0], u * 0.5 + v * p[1] + k * q[1]], area * w));
            }
        }
    }
    out
}

/// The same for a square that may be covered whole.
pub(crate) fn quadrature_or_full(clip: Option<&Clip>, square: Square) -> Vec<(Xy, f64)> {
    let near = (1.0 - 1.0 / 3.0f64.sqrt()) / 2.0;
    let ends = [near, 1.0 - near];
    let full = || ends.iter().flat_map(|&x| ends.map(|y| ([x, y], 0.25))).collect();
    clip.map_or_else(full, |c| quadrature(c, square))
}

/// The area by the way the outline turns, in units of the square.
pub(super) fn signed_area(clip: &Clip, square: Square) -> f64 {
    let cross = |(p, q): (Xy, Xy)| {
        let (p, q) = (square.local(p), square.local(q));
        (p[0] - 0.5) * (q[1] - 0.5) - (q[0] - 0.5) * (p[1] - 0.5)
    };
    clip.edges().map(cross).sum::<f64>() / 2.0
}

pub(super) fn moments(clip: &Clip, square: Square) -> Moments {
    let mut m = [0.0; 5];
    for (p, q) in clip.edges() {
        // Relative to the middle, where cancelling is mildest.
        let (p, q) = (square.local(p), square.local(q));
        let (px, py, qx, qy) = (p[0] - 0.5, p[1] - 0.5, q[0] - 0.5, q[1] - 0.5);
        let cross = px * qy - qx * py;
        m[0] += cross / 2.0;
        m[1] += cross * (px + qx) / 6.0;
        m[2] += cross * (py + qy) / 6.0;
        m[3] += cross * (px * px + px * qx + qx * qx) / 12.0;
        m[4] += cross * (py * py + py * qy + qy * qy) / 12.0;
    }
    if m[0] < 0.0 {
        m.iter_mut().for_each(|v| *v = -*v);
    }
    let [a, x, y, xx, yy] = m;
    [a, x + a / 2.0, y + a / 2.0, xx + x + a / 4.0, yy + y + a / 4.0]
}

/// A square's conductance matrix for a sheet of one siemens per square.
pub(crate) fn stiffness(m: &Moments) -> [[f64; 4]; 4] {
    let [one, x, y, xx, yy] = *m;
    let (a, b, c) = (one - 2.0 * y + yy, y - yy, yy);
    let (d, e, f) = (one - 2.0 * x + xx, x - xx, xx);
    [
        [a + d, e - a, b - d, -b - e],
        [e - a, a + f, -b - e, b - f],
        [b - d, -b - e, c + d, e - c],
        [-b - e, b - f, e - c, c + f],
    ]
}
