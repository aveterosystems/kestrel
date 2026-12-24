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
    let mut all = vec![outside];
    let holes = rings.filter(|r| r.len() > 2).map(|mut r| {
        turn(&mut r, false);
        r
    });
    all.extend(holes);
    if all.len() == 1 {
        return all.pop();
    }
    let cuts = find_cuts(&all);
    Some(walk(&all, &cuts))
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

/// A place where a cut meets a ring.
#[derive(Clone, Copy)]
struct End {
    ring: usize,
    /// The corner before it.
    edge: usize,
    x: i64,
}

/// A level line from the left side of a hole to the edge beside it.
struct Cut {
    y: i64,
    ends: [End; 2],
}

/// One cut for each hole, which together join all rings. Holes are joined from the last to the first,
/// each with the holes that were joined to it before.
fn find_cuts(rings: &[Ring]) -> Vec<Cut> {
    let rows = Rows::new(rings);
    let mut taken: HashSet<i64> = rings.iter().flatten().map(|p| p.1).collect();
    // The ring that each one was joined to, whose number is always lower.
    let mut joined: Vec<usize> = (0..rings.len()).collect();
    let mut cuts = vec![];
    for hole in (1..rings.len()).rev() {
        let Some(y) = free_height(&rings[hole], &mut taken) else {
            // It is flatter than the file's steps, so there is nothing to leave open.
            continue;
        };
        let crossings: Vec<(End, bool)> = rows
            .crossings(rings, y)
            .map(|end| (end, first(&mut joined, end.ring) == hole))
            .collect();
        let own = crossings.iter().filter(|(_, own)| *own).map(|(end, _)| *end);
        let Some(from) = own.min_by_key(|end| end.x) else {
            continue;
        };
        let beside = crossings.iter().filter(|(end, own)| !own && end.x <= from.x);
        if let Some((to, _)) = beside.max_by_key(|(end, _)| end.x) {
            joined[hole] = first(&mut joined, to.ring);
            cuts.push(Cut { y, ends: [from, *to] });
        }
    }
    cuts
}

/// The lowest ring that this one is joined to.
fn first(joined: &mut [usize], mut ring: usize) -> usize {
    while joined[ring] != ring {
        joined[ring] = joined[joined[ring]];
        ring = joined[ring];
    }
    ring
}

/// A height near the middle of a hole that no corner and no other cut has, so the cut meets edges
/// between their ends.
fn free_height(hole: &Ring, taken: &mut HashSet<i64>) -> Option<i64> {
    let low = hole.iter().map(|p| p.1).min()?;
    let high = hole.iter().map(|p| p.1).max()?;
    let middle = low + (high - low) / 2;
    let y = (0..=high - low)
        .flat_map(|d| [middle - d, middle + d])
        .find(|y| *y > low && *y < high && !taken.contains(y))?;
    taken.insert(y);
    Some(y)
}

/// The edges by height, as a plane can have thousands of holes.
struct Rows {
    low: i64,
    height: i64,
    /// Rings and the corners before their edges.
    edges: Vec<Vec<(usize, usize)>>,
}

impl Rows {
    fn new(rings: &[Ring]) -> Self {
        let heights = || rings.iter().flatten().map(|p| p.1);
        let (low, high) = (heights().min().unwrap_or(0), heights().max().unwrap_or(0));
        let count = (rings.len() * 4).min(1 << 14) as i64;
        let height = (high - low) / count + 1;
        let mut edges = vec![vec![]; count as usize];
        for (i, ring) in rings.iter().enumerate() {
            for edge in 0..ring.len() {
                let (a, b) = (ring[edge].1, ring[(edge + 1) % ring.len()].1);
                for row in (a.min(b) - low) / height..=(a.max(b) - low) / height {
                    edges[row as usize].push((i, edge));
                }
            }
        }
        Self { low, height, edges }
    }

    /// Where edges cross a height that none of the corners has.
    fn crossings(&self, rings: &[Ring], y: i64) -> impl Iterator<Item = End> {
        let row = &self.edges[((y - self.low) / self.height) as usize];
        row.iter().filter_map(move |&(ring, edge)| {
            let corners = &rings[ring];
            let (a, b) = (corners[edge], corners[(edge + 1) % corners.len()]);
            if (a.1 < y) == (b.1 < y) {
                return None;
            }
            let along = (y - a.1) as f64 / (b.1 - a.1) as f64;
            let x = a.0 + (along * (b.0 - a.0) as f64).round() as i64;
            Some(End { ring, edge, x })
        })
    }
}

/// A corner, or the end of the cut with this number.
enum Stop {
    Corner(Spot),
    Cut(usize),
}

/// Goes around the outside, and at every cut in, around the hole and back out.
fn walk(rings: &[Ring], cuts: &[Cut]) -> Ring {
    let stops = stops(rings, cuts);
    // Where each cut is on the ring at its other end.
    let mut places = vec![[0; 2]; cuts.len()];
    for (i, ring) in stops.iter().enumerate() {
        for (at, stop) in ring.iter().enumerate() {
            if let Stop::Cut(cut) = stop {
                places[*cut][usize::from(cuts[*cut].ends[1].ring == i)] = at;
            }
        }
    }
    let mut out: Ring = vec![];
    // Rings on the way: how many stops are done, where it began, and the cut that led there.
    let mut way = vec![(0, 0, 0, None)];
    while let Some((ring, begin, done, led)) = way.pop() {
        let around: &Vec<Stop> = &stops[ring];
        let passed = usize::from(led.is_some());
        if done + passed == around.len() {
            if let Some((cut, side)) = led {
                let cut: &Cut = &cuts[cut];
                out.extend([side, 1 - side].map(|s: usize| (cut.ends[s].x, cut.y)));
            }
            continue;
        }
        way.push((ring, begin, done + 1, led));
        match around[(begin + passed + done) % around.len()] {
            Stop::Corner(spot) => out.push(spot),
            Stop::Cut(number) => {
                let cut = &cuts[number];
                let side = usize::from(cut.ends[0].ring == ring);
                out.extend([1 - side, side].map(|s| (cut.ends[s].x, cut.y)));
                way.push((cut.ends[side].ring, places[number][side], 0, Some((number, side))));
            }
        }
    }
    out.dedup();
    out
}

/// The corners of each ring with the ends of cuts between them.
fn stops(rings: &[Ring], cuts: &[Cut]) -> Vec<Vec<Stop>> {
    let mut on: Vec<Vec<(usize, usize)>> = vec![vec![]; rings.len()];
    for (number, cut) in cuts.iter().enumerate() {
        cut.ends.iter().for_each(|end| on[end.ring].push((end.edge, number)));
    }
    let of_ring = |(ring, mut on): (&Ring, Vec<(usize, usize)>)| {
        let rises = |edge: usize| ring[(edge + 1) % ring.len()].1 > ring[edge].1;
        on.sort_by_key(|&(edge, cut)| (edge, if rises(edge) { cuts[cut].y } else { -cuts[cut].y }));
        let mut on = on.into_iter().peekable();
        let mut out = vec![];
        for (edge, &corner) in ring.iter().enumerate() {
            out.push(Stop::Corner(corner));
            while let Some((_, cut)) = on.next_if(|o| o.0 == edge) {
                out.push(Stop::Cut(cut));
            }
        }
        out
    };
    rings.iter().zip(on).map(of_ring).collect()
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
