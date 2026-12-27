//! When each piece of copper or wire is reached, if all of it grows from where its net begins.

use std::collections::{BTreeMap, HashMap};

use ecad_model::Point;

use super::Span;

/// A track or a wire: its ends, how long it is, and what tells its net from others.
pub(super) struct Piece<N> {
    pub ends: [Point; 2],
    pub long: f64,
    pub net: N,
}

/// When a piece grows, and from which end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Growth {
    pub span: Span,
    /// From its second end to its first.
    pub is_backwards: bool,
}

/// The growth of all pieces, in their order, and when each point is reached.
pub(super) struct Grown {
    pub pieces: Vec<Growth>,
    pub reached: HashMap<Point, f64>,
    pub end: f64,
}

/// One net begins after the other from `from` on, each `beat` later, and takes so long that they overlap.
pub(super) fn grow<N: Ord + Copy>(pieces: &[Piece<N>], from: f64, beat: f64) -> Grown {
    let mut nets: BTreeMap<N, Vec<usize>> = BTreeMap::new();
    for (n, piece) in pieces.iter().enumerate() {
        nets.entry(piece.net).or_default().push(n);
    }
    // The short ones first, as someone would lay them who gets the simple ones out of the way.
    let long = |list: &[usize]| list.iter().map(|&n| pieces[n].long).sum::<f64>();
    let mut nets: Vec<Vec<usize>> = nets.into_values().collect();
    nets.sort_by(|a, b| long(a).total_cmp(&long(b)));
    let none = Growth {
        span: Span { from, takes: 0. },
        is_backwards: false,
    };
    let mut grown = Grown {
        pieces: vec![none; pieces.len()],
        reached: HashMap::new(),
        end: from,
    };
    for (at, net) in nets.iter().enumerate() {
        let begins = from + at as f64 * beat;
        let ways = distances(pieces, net);
        let far = ways.iter().map(|way| way.1 + pieces[way.0].long).fold(1., f64::max);
        let takes = (beat * 4.).clamp(0.45, 0.9);
        for (n, distance, is_backwards) in ways {
            let span = Span {
                from: begins + distance / far * takes,
                takes: pieces[n].long / far * takes,
            };
            let [a, b] = pieces[n].ends;
            let (near, away) = if is_backwards { (b, a) } else { (a, b) };
            grown.reached.entry(near).or_insert(span.from);
            grown.reached.entry(away).or_insert(span.end());
            grown.pieces[n] = Growth { span, is_backwards };
        }
        grown.end = grown.end.max(begins + takes);
    }
    grown
}

/// Each piece of a net with how far its nearer end is from where the net begins, and whether that is its second end.
fn distances<N>(pieces: &[Piece<N>], net: &[usize]) -> Vec<(usize, f64, bool)> {
    let mut at: HashMap<Point, Vec<usize>> = HashMap::new();
    for &n in net {
        pieces[n]
            .ends
            .iter()
            .for_each(|end| at.entry(*end).or_default().push(n));
    }
    let is_loose = |n: &usize| pieces[*n].ends.iter().any(|end| at[end].len() == 1);
    // From a loose end if there is one, as a ring has none.
    let mut starts: Vec<usize> = net.iter().copied().filter(is_loose).collect();
    starts.extend(net);
    let mut done: HashMap<usize, (f64, bool)> = HashMap::new();
    for start in starts {
        if done.contains_key(&start) {
            continue;
        }
        let ends = pieces[start].ends;
        let mut next = vec![(ends[usize::from(at[&ends[0]].len() > 1 && at[&ends[1]].len() == 1)], 0.)];
        while let Some((point, distance)) = next.pop() {
            for &n in &at[&point] {
                if done.contains_key(&n) {
                    continue;
                }
                let is_backwards = pieces[n].ends[0] != point;
                done.insert(n, (distance, is_backwards));
                let away = pieces[n].ends[usize::from(!is_backwards)];
                next.push((away, distance + pieces[n].long));
            }
        }
    }
    net.iter().map(|n| (*n, done[n].0, done[n].1)).collect()
}
