//! Pairing up two lists that need not have the same order.

use ecad_model::Point;

/// Whether everything in one list has its own like in the other, and nothing is left over.
pub(super) fn pair_up<T>(own: &[T], library: &[T], is_alike: impl Fn(&T, &T) -> bool) -> bool {
    let mut is_free = vec![true; library.len()];
    // Most lists do have the same order, so the search goes on from the last pair.
    let mut next = 0;
    own.len() == library.len()
        && own.iter().all(|one| {
            let mut places = (next..library.len()).chain(0..next);
            let found = places.find(|&at| is_free[at] && is_alike(one, &library[at]));
            found.inspect(|&at| (is_free[at], next) = (false, at + 1)).is_some()
        })
}

/// Turning a footprint and back moves its points by a few nanometres.
const CLOSE: i64 = 10;

pub(super) fn are_close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() <= CLOSE && (a.y - b.y).abs() <= CLOSE
}

/// Whether two outlines go round the same corners, wherever they start. Corners on a straight side do not
/// count, but both must have as many of them.
pub(super) fn is_same_outline(own: &[Point], library: &[Point]) -> bool {
    own.len() == library.len() && pair_up(&corners(own), &corners(library), |a, b| are_close(*a, *b))
}

fn corners(outline: &[Point]) -> Vec<Point> {
    let count = outline.len();
    let is_corner = |n: &usize| {
        let (before, at, after) = (outline[(n + count - 1) % count], outline[*n], outline[(n + 1) % count]);
        let (a, b) = (at - before, after - at);
        let cross = i128::from(a.x) * i128::from(b.y) - i128::from(a.y) * i128::from(b.x);
        let along = i128::from(a.x) * i128::from(b.x) + i128::from(a.y) * i128::from(b.y);
        cross != 0 || along < 0
    };
    (0..count).filter(is_corner).map(|n| outline[n]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_needs_a_like_of_its_own() {
        let same = |a: &[i32], b: &[i32]| pair_up(a, b, |a, b| a == b);
        assert!(same(&[1, 2, 2, 3], &[2, 3, 1, 2]));
        assert!(!same(&[1, 2, 2], &[2, 1, 1]));
        assert!(!same(&[1], &[1, 1]));
        assert!(same(&[], &[]));
    }

    #[test]
    fn outlines_may_start_anywhere_and_be_a_few_nanometres_off() {
        let outline = |corners: &[(i64, i64)]| corners.iter().map(|&(x, y)| Point::new(x, y)).collect::<Vec<_>>();
        let square = outline(&[(0, 0), (500, 0), (1000, 0), (1000, 1000), (0, 1000)]);
        let started_later = outline(&[(1000, 1000), (0, 1000), (0, 0), (510, 0), (1000, 0)]);
        assert!(is_same_outline(&square, &started_later));
        assert!(!is_same_outline(
            &square,
            &outline(&[(0, 0), (1000, 0), (1000, 1000), (0, 1000)])
        ));
        let moved = outline(&[(0, 0), (500, 0), (1011, 0), (1000, 1000), (0, 1000)]);
        assert!(!is_same_outline(&square, &moved));
    }
}
