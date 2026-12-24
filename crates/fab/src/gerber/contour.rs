//! Areas with holes as one line around, which is all a Gerber region can hold.
//!
//! The standard allows a cut from the outside to a hole when its two sides lie exactly on each other,
//! run level, and end inside the edges they join.

use std::collections::HashSet;

use super::frame::Spot;

type Ring = Vec<Spot>;

/// One contour around an area. The first ring is the outside and the rest are holes.
/// `None` when nothing is left of the outside.
pub(super) fn single(rings: Vec<Ring>) -> Option<Ring> {
    let mut rings = rings.into_iter().map(tidy);
    let mut outside = rings.next().filter(|r| r.len() > 2)?;
    turn(&mut outside, true);
    let mut open = vec![outside];
    let holes = rings.filter(|r| r.len() > 2).map(|mut r| {
        turn(&mut r, false);
        r
    });
    open.extend(holes);
    let mut taken: HashSet<i64> = open.iter().flatten().map(|p| p.1).collect();
    while open.len() > 1 {
        let Some(hole) = open.pop() else { break };
        if let Some(cut) = find_cut(&hole, &open, &mut taken) {
            join(&hole, &cut, &mut open[cut.ring]);
        }
    }
    open.pop()
}

/// Without points that repeat the one before them.
fn tidy(mut ring: Ring) -> Ring {
    ring.dedup();
    while ring.len() > 1 && ring.first() == ring.last() {
        ring.pop();
    }
    ring
}

fn turn(ring: &mut Ring, left: bool) {
    let next = ring.iter().cycle().skip(1);
    let area: i128 = ring
        .iter()
        .zip(next)
        .map(|(a, b)| i128::from(a.0) * i128::from(b.1) - i128::from(b.0) * i128::from(a.1))
        .sum();
    if (area > 0) != left {
        ring.reverse();
    }
}

/// A level line from the left side of a hole to the edge beside it.
struct Cut {
    y: i64,
    /// The edge of the hole it leaves, and where.
    from: (usize, i64),
    ring: usize,
    to: (usize, i64),
}

fn find_cut(hole: &Ring, others: &[Ring], taken: &mut HashSet<i64>) -> Option<Cut> {
    let low = hole.iter().map(|p| p.1).min()?;
    let high = hole.iter().map(|p| p.1).max()?;
    let middle = low + (high - low) / 2;
    // At a height no corner has, the cut meets edges between their ends and no other cut.
    let y = (0..=high - low)
        .flat_map(|d| [middle - d, middle + d])
        .find(|y| *y > low && *y < high && !taken.contains(y))?;
    let from = crossings(hole, y).min_by_key(|c| c.1)?;
    let beside = others.iter().enumerate().flat_map(|(i, ring)| {
        let left = crossings(ring, y).filter(|c| c.1 <= from.1);
        left.map(move |c| (i, c))
    });
    let (ring, to) = beside.max_by_key(|(_, c)| c.1)?;
    taken.insert(y);
    Some(Cut { y, from, ring, to })
}

/// Which edges of a ring cross a height that none of its corners has, and where.
fn crossings(ring: &Ring, y: i64) -> impl Iterator<Item = (usize, i64)> + '_ {
    (0..ring.len()).filter_map(move |i| {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a.1 < y) == (b.1 < y) {
            return None;
        }
        let along = (y - a.1) as f64 / (b.1 - a.1) as f64;
        Some((i, a.0 + (along * (b.0 - a.0) as f64).round() as i64))
    })
}

/// Goes in along the cut, around the hole and back out.
fn join(hole: &Ring, cut: &Cut, ring: &mut Ring) {
    let (edge, x) = cut.from;
    let (inner, outer) = ((x, cut.y), (cut.to.1, cut.y));
    let around = (1..=hole.len()).map(|i| hole[(edge + i) % hole.len()]);
    let way: Ring = [outer, inner].into_iter().chain(around).chain([inner, outer]).collect();
    let at = cut.to.0 + 1;
    ring.splice(at..at, way);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: i64, y: i64, half: i64) -> Ring {
        vec![
            (x - half, y - half),
            (x + half, y - half),
            (x + half, y + half),
            (x - half, y + half),
        ]
    }

    fn area(ring: &Ring) -> i64 {
        let next = ring.iter().cycle().skip(1);
        ring.iter().zip(next).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum::<i64>() / 2
    }

    #[test]
    fn holes_in_a_row_are_cut_free_without_touching_a_corner() {
        let holes = [square(20, 50, 10), square(50, 50, 10), square(80, 50, 10)];
        let rings = [vec![square(50, 50, 50)], holes.to_vec()].concat();
        let corners: HashSet<Spot> = rings.iter().flatten().copied().collect();
        let one = single(rings).unwrap();
        assert_eq!(area(&one), 10_000 - 3 * 400);
        assert_eq!(one.len(), 16 + 3 * 4);
        // Both sides of each cut are level, and no place has more than the two ends of a cut.
        let mut ends = 0;
        for (i, p) in one.iter().enumerate() {
            let count = one.iter().filter(|q| *q == p).count();
            assert!(count <= 2);
            if !corners.contains(p) {
                ends += 1;
                assert_eq!(count, 2);
                let (before, after) = (one[(i + one.len() - 1) % one.len()], one[(i + 1) % one.len()]);
                assert!(before.1 == p.1 || after.1 == p.1);
            }
        }
        assert_eq!(ends, 12);
    }

    #[test]
    fn nothing_is_left_of_a_line() {
        assert_eq!(single(vec![vec![(0, 0), (5, 5), (5, 5)]]), None);
        assert_eq!(single(vec![]), None);
    }
}
