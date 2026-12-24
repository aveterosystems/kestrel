//! Splitting squares until each follows the copper closely enough.

use std::collections::HashSet;

use super::key::{Codes, DEPTH};
use super::moments::signed_area;
use super::{Clip, Key, Square, Xy};

/// A place that wants small squares: a box, and the largest square allowed in it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hint {
    pub min: Xy,
    pub max: Xy,
    pub side: f64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sizes {
    /// Largest square anywhere, in nanometres.
    pub largest: f64,
    /// Squares are not split below this just to follow the outline.
    pub smallest: f64,
}

impl Sizes {
    pub(crate) fn times(self, by: f64) -> Self {
        Self {
            largest: self.largest * by,
            smallest: self.smallest * by,
        }
    }
}

/// A square that is not split any further, with its outline when copper does not fill it.
pub(super) struct Leaf {
    pub key: Key,
    pub clip: Option<Clip>,
}

pub(super) struct Splitter<'a> {
    pub root: Square,
    pub sizes: Sizes,
    /// Squares to split whatever they hold.
    pub split: &'a HashSet<Key>,
}

/// How a square's outline looks from inside it.
pub(super) enum Look {
    Empty,
    Full,
    /// At most one edge of copper passes through.
    Simple,
    /// More than one edge, or an edge that closes on itself.
    Busy,
}

pub(super) fn look(clip: &Clip, s: Square) -> Look {
    let (lo, hi) = (s.min, [s.min[0] + s.side, s.min[1] + s.side]);
    let on_side = |a: Xy, b: Xy| (0..2).any(|k| a[k] == b[k] && (a[k] == lo[k] || a[k] == hi[k]));
    let (mut chains, mut closed) = (0, false);
    for ring in clip.rings() {
        let n = ring.len();
        let real = |i: usize| !on_side(ring[i % n], ring[(i + 1) % n]);
        let starts = (0..n).filter(|&i| real(i + 1) && !real(i)).count();
        chains += starts;
        closed |= starts == 0 && real(0);
    }
    if closed || chains > 1 {
        Look::Busy
    } else if chains == 1 {
        Look::Simple
    } else if signed_area(clip, s).abs() > 0.5 {
        Look::Full
    } else {
        Look::Empty
    }
}

impl Splitter<'_> {
    fn square(&self, key: Key) -> Square {
        Square::of(self.root, key)
    }

    fn wants_split(&self, key: Key, s: Square, hints: &[Hint], busy: bool) -> bool {
        key.level < DEPTH
            && (s.side > self.sizes.largest
                || self.split.contains(&key)
                || busy && s.side >= 2.0 * self.sizes.smallest
                || hints.iter().any(|h| s.side > h.side))
    }

    /// The squares that hold some copper, in the order of [`Key::code`].
    pub(super) fn leaves(&self, clip: Clip, hints: &[Hint]) -> Vec<Leaf> {
        self.balance(self.grow(Key::ROOT, Some(clip), hints))
    }

    fn grow(&self, key: Key, clip: Option<Clip>, hints: &[Hint]) -> Vec<Leaf> {
        let s = self.square(key);
        let Some((clip, busy)) = covered(clip, s) else {
            return vec![];
        };
        let touches = |h: &&Hint| (0..2).all(|k| h.min[k] < s.min[k] + s.side && h.max[k] > s.min[k]);
        let hints: Vec<Hint> = hints.iter().filter(touches).copied().collect();
        if !self.wants_split(key, s, &hints, busy) {
            return vec![Leaf { key, clip }];
        }
        let big = hints.len() > 200 || clip.as_ref().is_some_and(|c| c.points.len() > 2000);
        let [a, b, c, d] = quarters(clip, s);
        let grow = |i, clip: Option<Option<Clip>>| clip.map_or(vec![], |c| self.grow(key.child(i), c, &hints));
        let mut out;
        if big {
            let ((a, b), (c, d)) = rayon::join(
                || rayon::join(|| grow(0, a), || grow(1, b)),
                || rayon::join(|| grow(2, c), || grow(3, d)),
            );
            out = a;
            out.extend(b);
            out.extend(c);
            out.extend(d);
        } else {
            out = grow(0, a);
            out.extend(grow(1, b));
            out.extend(grow(2, c));
            out.extend(grow(3, d));
        }
        out
    }

    /// Splits squares until no side is shared with one more than twice as large.
    fn balance(&self, leaves: Vec<Leaf>) -> Vec<Leaf> {
        let mut todo: Vec<Key> = leaves.iter().map(|l| l.key).collect();
        let mut all: Codes<Leaf> = leaves.into_iter().map(|l| (l.key.code(), l)).collect();
        while let Some(key) = todo.pop() {
            if key.level < 2 || all.get(&key.code()).is_none_or(|l| l.key != key) {
                continue;
            }
            for next in (0..4).filter_map(|side| key.beside(side)) {
                let Some(large) = holder(&all, next).filter(|k| k.level + 1 < key.level) else {
                    continue;
                };
                let Some(leaf) = all.remove(&large.code()) else {
                    continue;
                };
                for (i, clip) in quarters(leaf.clip, self.square(large)).into_iter().enumerate() {
                    let key = large.child(i as u32);
                    let Some((clip, _)) = clip.and_then(|c| covered(c, self.square(key))) else {
                        continue;
                    };
                    all.insert(key.code(), Leaf { key, clip });
                    todo.push(key);
                }
                // The new squares may still be too large next to this one.
                todo.push(key);
            }
        }
        let mut leaves: Vec<Leaf> = all.into_values().collect();
        leaves.sort_unstable_by_key(|l| l.key.code());
        leaves
    }
}

/// The unsplit square that a square is, or lies in.
fn holder(all: &Codes<Leaf>, mut key: Key) -> Option<Key> {
    // A square and the first of its quarters share a code, so the level tells them apart.
    loop {
        match all.get(&key.code()) {
            Some(l) if l.key.level <= key.level => return Some(l.key),
            _ if key.level == 0 => return None,
            _ => key = key.parent(),
        }
    }
}

/// The outline left in a square, none if copper fills it, and whether it is busy. The outer `None`
/// is a square without copper.
fn covered(clip: Option<Clip>, s: Square) -> Option<(Option<Clip>, bool)> {
    match clip.as_ref().map_or(Look::Full, |c| look(c, s)) {
        Look::Empty => None,
        Look::Full => Some((None, false)),
        Look::Simple => Some((clip, false)),
        Look::Busy => Some((clip, true)),
    }
}

/// The four quarters of a square's copper. The outer `None` is a quarter without any.
fn quarters(clip: Option<Clip>, s: Square) -> [Option<Option<Clip>>; 4] {
    match clip {
        None => [const { Some(None) }; 4],
        Some(c) => c.quarters(s.mid()).map(|q| (!q.points.is_empty()).then_some(Some(q))),
    }
}
