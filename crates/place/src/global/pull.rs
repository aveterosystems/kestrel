//! What pulls bodies together: wires, and lines that would rather not cross. Both are smooth, so each gives a push for
//! every pin.

/// A place on the board, in millimetres.
pub(super) type Place = [f64; 2];

/// Adds the pull of a net on its pins along one axis.
///
/// The length is the weighted average of M.-K. Hsu, V. Balabanov and Y.-W. Chang, "TSV-aware analytical placement for
/// 3-D IC designs based on a novel weighted-average wirelength model", IEEE Transactions on CAD 32(4), 2013, which is
/// closer to the exact one than the log-sum-exp of Naylor et al. for the same smoothness.
pub(super) fn wire(pins: &[f64], smooth: f64, weight: f64, mut add: impl FnMut(usize, f64)) {
    let (low, high) = pins
        .iter()
        .fold((f64::MAX, f64::MIN), |(l, h), &v| (l.min(v), h.max(v)));
    for sign in [1.0, -1.0] {
        // From the outermost pin, so that no power gets too large.
        let end = if sign > 0.0 { high } else { low };
        let far = |v: f64| sign * (v - end) / smooth;
        let (sum, sum_far) = pins.iter().fold((0.0, 0.0), |(sum, sum_far), &v| {
            let power = far(v).exp();
            (sum + power, sum_far + power * far(v))
        });
        let mean = sum_far / sum;
        for (n, &v) in pins.iter().enumerate() {
            add(n, sign * weight * far(v).exp() / sum * (1.0 + far(v) - mean));
        }
    }
}

/// The bell of equation 5 in the paper on Cypress (N. Zhang et al., ISPD 2025), and its slope.
fn bell(x: f64) -> (f64, f64) {
    match x.abs() {
        a if a <= 0.5 => (1.0 - 2.0 * x * x, -4.0 * x),
        a if a <= 1.0 => (2.0 * (1.0 - a) * (1.0 - a), -4.0 * (1.0 - a) * x.signum()),
        _ => (0.0, 0.0),
    }
}

/// How much two lines cross, by equations 2 to 4 of the same paper, and the slope of that for each of the four ends.
pub(super) fn crossing([a, b, c, d]: [Place; 4]) -> Option<(f64, [Place; 4])> {
    let (ab, cd, ac) = (
        [a[0] - b[0], a[1] - b[1]],
        [c[0] - d[0], c[1] - d[1]],
        [a[0] - c[0], a[1] - c[1]],
    );
    let across = ab[0] * cd[1] - ab[1] * cd[0];
    if across.abs() < 1e-6 {
        return None;
    }
    let t = (ac[0] * cd[1] - ac[1] * cd[0]) / across;
    let u = (ab[1] * ac[0] - ab[0] * ac[1]) / across;
    let ((first, first_slope), (second, second_slope)) = (bell(t - 0.5), bell(u - 0.5));
    if first * second == 0.0 {
        return None;
    }
    // By ab, cd and ac first, which the ends follow from.
    let (along_t, along_u) = (first_slope * second / across, first * second_slope / across);
    let by_ab = [
        -along_t * t * cd[1] - along_u * (ac[1] + u * cd[1]),
        along_t * t * cd[0] + along_u * (ac[0] + u * cd[0]),
    ];
    let by_cd = [
        -along_t * (ac[1] - t * ab[1]) + along_u * u * ab[1],
        along_t * (ac[0] - t * ab[0]) - along_u * u * ab[0],
    ];
    let by_ac = [along_t * cd[1] + along_u * ab[1], -along_t * cd[0] - along_u * ab[0]];
    let sum = |x: Place, y: Place, sign: f64| [sign * x[0] + y[0], sign * x[1] + y[1]];
    Some((
        first * second,
        [
            sum(by_ab, by_ac, 1.0),
            sum(by_ab, [0.0; 2], -1.0),
            sum(by_ac, by_cd, -1.0),
            sum(by_cd, [0.0; 2], -1.0),
        ],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wire_pulls_its_outermost_pins_together() {
        let mut pull = [0.0; 3];
        wire(&[0.0, 5.0, 10.0], 0.1, 2.0, |n, by| pull[n] += by);
        assert!((pull[0] + 2.0).abs() < 1e-6 && pull[1].abs() < 1e-6 && (pull[2] - 2.0).abs() < 1e-6);
    }

    #[test]
    fn the_slope_of_a_crossing_is_that_of_small_steps() {
        let ends = [[0.0, 0.0], [10.0, 1.0], [4.0, -3.0], [5.0, 6.0]];
        let (value, slopes) = crossing(ends).unwrap();
        assert!(value > 0.5);
        for n in 0..4 {
            for axis in 0..2 {
                let step = |by: f64| {
                    let mut moved = ends;
                    moved[n][axis] += by;
                    crossing(moved).unwrap().0
                };
                let slope = (step(1e-5) - step(-1e-5)) / 2e-5;
                assert!(
                    (slope - slopes[n][axis]).abs() < 1e-6,
                    "{n} {axis}: {slope} and {}",
                    slopes[n][axis]
                );
            }
        }
        assert!(
            crossing([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]]).is_none(),
            "side by side"
        );
    }
}
