//! A flat outline as triangles, cutting off one corner after another.

/// The triangles of an outline that goes round anticlockwise without crossing itself, by the numbers of its corners. It
/// may have corners that turn in.
pub(super) fn triangles(ring: &[[f64; 2]]) -> Vec<[u32; 3]> {
    let mut left: Vec<usize> = (0..ring.len()).collect();
    let mut all = Vec::with_capacity(ring.len().saturating_sub(2));
    // From the second corner on, so that an outline without corners that turn in is a fan about its first.
    let mut at = 1;
    let mut missed = 0;
    while left.len() > 3 {
        let near = [left.len() - 1, 0, 1].map(|by| left[(at + by) % left.len()]);
        // One that crosses itself has no ears left at some point, and is closed anyhow.
        if is_ear(ring, near, &left) || missed > left.len() {
            all.push(near.map(|i| i as u32));
            left.remove(at % left.len());
            (at, missed) = (at % left.len(), 0);
        } else {
            (at, missed) = ((at + 1) % left.len(), missed + 1);
        }
    }
    if let [a, b, c] = left[..] {
        all.push([a, b, c].map(|i| i as u32));
    }
    all
}

/// Whether the corner in the middle turns out, with no other corner in the triangle it makes.
fn is_ear(ring: &[[f64; 2]], near: [usize; 3], left: &[usize]) -> bool {
    let [a, b, c] = near.map(|i| ring[i]);
    let side = |a: [f64; 2], b: [f64; 2], p: [f64; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    if side(a, b, c) <= 0.0 {
        return false;
    }
    let is_in = |i: &usize| {
        let p = ring[*i];
        !near.contains(i) && side(a, b, p) >= 0.0 && side(b, c, p) >= 0.0 && side(c, a, p) >= 0.0
    };
    !left.iter().any(is_in)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(ring: &[[f64; 2]]) -> f64 {
        let of = |t: [u32; 3]| {
            let [a, b, c] = t.map(|i| ring[i as usize]);
            ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) / 2.0
        };
        let all = triangles(ring);
        assert_eq!(all.len(), ring.len() - 2);
        assert!(all.iter().all(|t| of(*t) >= 0.0), "{all:?}");
        all.into_iter().map(of).sum()
    }

    #[test]
    fn outlines_with_corners_that_turn_in_are_covered_once() {
        let u = [
            [0., 0.],
            [5., 0.],
            [5., 4.],
            [4., 4.],
            [4., 1.],
            [1., 1.],
            [1., 4.],
            [0., 4.],
        ];
        assert!((area(&u) - 11.0).abs() < 1e-9);
        let square = [[0., 0.], [2., 0.], [2., 2.], [0., 2.]];
        assert_eq!(triangles(&square), [[0, 1, 2], [0, 2, 3]]);
    }
}
