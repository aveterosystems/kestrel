//! What current in one small piece of copper induces in another: their partial inductance.
//!
//! The pieces lie on a grid. Those of flat copper are squares with an even current, and their sum over both areas is
//! exact (C. Hoer and C. Love, "Exact inductance equations for rectangular conductors", J. Res. NBS 69C, 1965). Those
//! that stand upright count as thin tubes (E. B. Rosa, "The self and mutual inductances of linear conductors", Bulletin
//! of the Bureau of Standards 4, 1908).

use std::f64::consts::PI;

/// Henries per metre.
const MU_0: f64 = 4e-7 * PI;

/// From so many squares away, the first two terms of a series are right to a millionth.
const FAR: f64 = 20.0;

/// How far on average two places in a square of side one are apart, by the mean of the logarithm (J. C. Maxwell,
/// "Treatise on Electricity and Magnetism", § 692).
pub(super) const MEAN_DISTANCE: f64 = 0.447_05;

/// Henries between two flat squares of a side in metres, both with their current the same way. The gap between them is
/// in sides.
pub(super) fn squares(gap: [f64; 3], side: f64) -> f64 {
    let [x, y, z] = gap;
    let far = x.hypot(y).hypot(z);
    let mean = if far > FAR {
        1.0 / far + (far * far - 3.0 * z * z) / (12.0 * far.powi(5))
    } else {
        second_differences(gap, [1.0, 1.0])
    };
    MU_0 / (4.0 * PI) * side * mean
}

/// Henries of a flat strip by itself, by its length along the current and its width in metres.
pub(super) fn strip(length: f64, width: f64) -> f64 {
    let across = width / length;
    MU_0 / (4.0 * PI) * length * second_differences([0.0; 3], [1.0, across]) / (across * across)
}

/// Henries between two upright tubes, by the heights of their ends and how far apart they stand, all in metres. For one
/// by itself the distance is its radius.
pub(super) fn tubes(one: [f64; 2], other: [f64; 2], apart: f64) -> f64 {
    let part = |height: f64| height * (height / apart).asinh() - height.hypot(apart);
    let sum = part(one[1] - other[0]) - part(one[1] - other[1]) - part(one[0] - other[0]) + part(one[0] - other[1]);
    MU_0 / (4.0 * PI) * sum
}

/// The sum of one over the distance, over two rectangles of the same sizes.
fn second_differences([x, y, z]: [f64; 3], [length, width]: [f64; 2]) -> f64 {
    let mut sum = 0.0;
    for (i, along) in [(-1.0, 1.0), (0.0, -2.0), (1.0, 1.0)] {
        for (j, across) in [(-1.0, 1.0), (0.0, -2.0), (1.0, 1.0)] {
            sum += along * across * four_times_summed(x + i * length, y + j * width, z);
        }
    }
    sum
}

/// One over the distance, integrated twice along and twice across.
fn four_times_summed(x: f64, y: f64, z: f64) -> f64 {
    let r = x.hypot(y).hypot(z);
    let growth = |along: f64, side: f64| {
        let off = side.hypot(z);
        if off == 0.0 {
            return 0.0;
        }
        (side * side - z * z) / 2.0 * along * (along / off).asinh()
    };
    let turn = if z == 0.0 {
        0.0
    } else {
        x * y * z * (x * y / (z * r)).atan()
    };
    growth(x, y) + growth(y, x) - (x * x + y * y - 2.0 * z * z) * r / 6.0 - turn
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Adds up both areas in small steps, which only works for squares that are apart.
    fn by_steps(gap: [f64; 3]) -> f64 {
        let n = 12;
        let at = |i: usize| (i as f64 + 0.5) / n as f64 - 0.5;
        let mut sum = 0.0;
        for i in 0..n * n {
            for j in 0..n * n {
                let x = gap[0] + at(i % n) - at(j % n);
                let y = gap[1] + at(i / n) - at(j / n);
                sum += 1.0 / x.hypot(y).hypot(gap[2]);
            }
        }
        MU_0 / (4.0 * PI) * sum / (n as f64).powi(4)
    }

    #[test]
    fn squares_apart_agree_with_adding_them_up() {
        for gap in [
            [2.0, 0.0, 0.0],
            [1.0, 3.0, 0.7],
            [0.0, 0.0, 1.5],
            [4.0, -5.0, 2.0],
            [0.3, 0.2, 0.9],
        ] {
            let (exact, summed) = (squares(gap, 1.0), by_steps(gap));
            assert!((exact / summed - 1.0).abs() < 2e-3, "{gap:?}: {exact} {summed}");
        }
        // Where the series takes over, both agree.
        for z in [0.0, 1.0, 15.0] {
            let gap = [16.0, 14.0, z];
            let exact = MU_0 / (4.0 * PI) * second_differences(gap, [1.0, 1.0]);
            assert!((squares(gap, 1.0) / exact - 1.0).abs() < 1e-6, "{z}");
        }
    }

    /// Hoer and Love give the inductance of a thin tape by itself in one line.
    #[test]
    fn a_strip_by_itself_has_the_published_figure() {
        for (length, width) in [(1.0f64, 1.0f64), (1.0, 0.1), (3.0, 0.2), (1.0, 4.0)] {
            let u = length / width;
            let published = MU_0 / (6.0 * PI)
                * length
                * (3.0 * (u + (u * u + 1.0).sqrt()).ln()
                    + u * u
                    + 1.0 / u
                    + 3.0 * u * (1.0 / u + (1.0 / (u * u) + 1.0).sqrt()).ln()
                    - (u.powf(4.0 / 3.0) + u.powf(-2.0 / 3.0)).powf(1.5));
            let ours = strip(length, width);
            assert!(
                (ours / published - 1.0).abs() < 1e-9,
                "{length} {width}: {ours} {published}"
            );
        }
        assert!((strip(0.2, 0.2) / squares([0.0; 3], 0.2) - 1.0).abs() < 1e-12);
    }

    /// Rosa's formula for a wire of 0.2 mm across and 1.6 mm long whose current is in its skin.
    #[test]
    fn a_tube_by_itself_has_the_published_figure() {
        let (l, r) = (1.6e-3f64, 1e-4f64);
        let published = MU_0 / (2.0 * PI) * (l * ((l + l.hypot(r)) / r).ln() - l.hypot(r) + r);
        assert!((tubes([0.0, l], [0.0, l], r) / published - 1.0).abs() < 1e-12);
        // Two halves of a tube and what they do to each other make the whole.
        let halves = [[0.0, l / 2.0], [l / 2.0, l]];
        let sum: f64 = halves.iter().flat_map(|a| halves.map(|b| tubes(*a, b, r))).sum();
        assert!((sum / published - 1.0).abs() < 1e-12);
    }
}
