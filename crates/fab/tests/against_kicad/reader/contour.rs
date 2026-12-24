//! The rules for the edge of a region, from sections 4.10.3 and 4.10.4 of the Gerber specification:
//! it may not touch or cross itself, but for level or upright cuts whose two sides lie exactly on each
//! other.

use std::collections::{HashMap, HashSet};

pub type Whole = (i64, i64);

/// What is wrong with a closed contour. Its last point repeats the first.
pub fn faults(points: &[Whole]) -> Vec<String> {
    let mut out = vec![];
    if points.len() < 4 {
        return vec![format!("a contour of {} points", points.len())];
    }
    if points.first() != points.last() {
        return vec!["a contour is not closed".into()];
    }
    let segments: Vec<(Whole, Whole)> = points.windows(2).map(|w| (w[0], w[1])).collect();
    let mut sides: HashMap<(Whole, Whole), usize> = HashMap::new();
    for &(a, b) in &segments {
        if a == b {
            out.push(format!("a segment without length at {a:?}"));
        }
        *sides.entry((a.min(b), a.max(b))).or_default() += 1;
    }
    let is_cut: Vec<bool> = segments
        .iter()
        .map(|s| sides[&(s.0.min(s.1), s.0.max(s.1))] == 2)
        .collect();
    let cuts: Vec<_> = segments
        .iter()
        .zip(&is_cut)
        .filter(|(_, cut)| **cut)
        .map(|(s, _)| *s)
        .collect();
    if !cuts.iter().all(|(a, b)| a.0 == b.0) && !cuts.iter().all(|(a, b)| a.1 == b.1) {
        out.push("cuts that are not all level or all upright".into());
    }
    if let Some(at) = first_touch(&segments, &is_cut, &cuts) {
        out.push(format!("a contour touches itself at {at:?}"));
    }
    out
}

/// Where two segments meet that should not.
fn first_touch(segments: &[(Whole, Whole)], is_cut: &[bool], cuts: &[(Whole, Whole)]) -> Option<Whole> {
    let at_cut: HashSet<Whole> = cuts.iter().flat_map(|c| [c.0, c.1]).collect();
    let mut order: Vec<usize> = (0..segments.len()).collect();
    let low = |i: usize| segments[i].0.0.min(segments[i].1.0);
    let high = |i: usize| segments[i].0.0.max(segments[i].1.0);
    order.sort_by_key(|&i| low(i));
    let mut open: Vec<usize> = vec![];
    let count = segments.len();
    for i in order {
        open.retain(|&j| high(j) >= low(i));
        for &j in &open {
            let next = i.abs_diff(j) == 1 || i.abs_diff(j) == count - 1;
            let (s, t) = (segments[i], segments[j]);
            // Where a cut ends, its own two sides and the edge around it come together.
            if next || is_cut[i] || is_cut[j] || !meet(s, t) {
                continue;
            }
            let shared = [s.0, s.1].into_iter().find(|p| *p == t.0 || *p == t.1);
            if !shared.is_some_and(|p| at_cut.contains(&p)) {
                return Some(shared.unwrap_or(s.0));
            }
        }
        open.push(i);
    }
    None
}

fn meet((a, b): (Whole, Whole), (c, d): (Whole, Whole)) -> bool {
    let side = |o: Whole, p: Whole, q: Whole| {
        let (ux, uy) = (i128::from(p.0 - o.0), i128::from(p.1 - o.1));
        let (vx, vy) = (i128::from(q.0 - o.0), i128::from(q.1 - o.1));
        (ux * vy - uy * vx).signum()
    };
    let apart = |f: fn(Whole) -> i64| f(a).max(f(b)) < f(c).min(f(d)) || f(c).max(f(d)) < f(a).min(f(b));
    if apart(|p| p.0) || apart(|p| p.1) {
        return false;
    }
    side(a, b, c) * side(a, b, d) <= 0 && side(c, d, a) * side(c, d, b) <= 0
}

#[test]
fn a_bow_tie_is_a_fault_and_a_level_cut_is_not() {
    assert!(faults(&[(0, 0), (10, 10), (10, 0), (0, 10), (0, 0)])[0].contains("touches"));
    let cut = [
        (0, 0),
        (30, 0),
        (30, 30),
        (0, 30),
        (0, 15),
        (10, 15),
        (10, 20),
        (20, 20),
        (20, 10),
        (10, 10),
        (10, 15),
        (0, 15),
        (0, 0),
    ];
    assert_eq!(faults(&cut), Vec::<String>::new());
}
