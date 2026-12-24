//! Finding squares by place, and by the outlines that cover them.

use ecad_model::Point;

use super::key::DEPTH;
#[cfg(test)]
use super::moments::{FULL, Moments, moments};
use super::splitting::{Look, look};
use super::{Cell, Clip, Key, Sheet, Xy};

impl Sheet {
    /// The piece of copper at a place.
    pub(crate) fn find(&self, p: Xy) -> Option<usize> {
        self.last_in(p, |c| c.clip.as_ref().is_none_or(|c| c.contains(p)))
    }

    /// Some piece of copper in the same square as a place, even if the place itself is bare.
    pub(crate) fn beneath(&self, p: Xy) -> Option<usize> {
        self.last_in(p, |_| true)
    }

    /// The piece of copper at a place, or else one in the same square, or else in the nearest.
    pub(crate) fn near(&self, p: Xy) -> Option<usize> {
        let here = self.find(p).or_else(|| self.beneath(p));
        // Only a few places lie just outside every square, so looking around them is cheap enough.
        here.or_else(|| {
            let steps = (0..8).map(|i| 3f64.powi(i) * 1e3);
            let around = |r: f64| {
                (0..8)
                    .map(move |k| (k as f64 * std::f64::consts::FRAC_PI_4).sin_cos())
                    .map(move |d| [p[0] + r * d.1, p[1] + r * d.0])
            };
            steps.flat_map(around).find_map(|q| self.beneath(q))
        })
    }

    fn last_in(&self, p: Xy, good: impl Fn(&Cell) -> bool) -> Option<usize> {
        let l = self.root?.local(p);
        if !l.iter().all(|v| (0.0..1.0).contains(v)) {
            return None;
        }
        let n = (1u64 << DEPTH) as f64;
        let key = Key {
            level: DEPTH,
            x: (l[0] * n) as u32,
            y: (l[1] * n) as u32,
        };
        let mut i = self.codes.partition_point(|&c| c <= key.code());
        while i > 0 {
            i -= 1;
            let cell = &self.cells[i];
            let shift = DEPTH - cell.key.level;
            if (key.x >> shift, key.y >> shift) != (cell.key.x, cell.key.y) {
                return None;
            }
            if good(cell) {
                return Some(i);
            }
        }
        None
    }

    /// Calls `each` for every square that some outlines touch, with what they cover there. `None`
    /// is all of it.
    pub(crate) fn overlay(&self, rings: &[Vec<Point>], mut each: impl FnMut(usize, Option<&Clip>)) {
        if let Some(root) = self.root {
            let mut clip = Clip::new(rings);
            for axis in 0..2 {
                clip = clip
                    .half(axis, root.min[axis], true)
                    .half(axis, root.min[axis] + root.side, false);
            }
            self.descend(Key::ROOT, clip, 0..self.cells.len(), &mut each);
        }
    }

    fn descend(
        &self,
        key: Key,
        clip: Clip,
        cells: std::ops::Range<usize>,
        each: &mut impl FnMut(usize, Option<&Clip>),
    ) {
        if cells.is_empty() || clip.points.is_empty() {
            return;
        }
        let s = self.square_of(key);
        match look(&clip, s) {
            Look::Empty => {}
            Look::Full => cells.for_each(|i| each(i, None)),
            _ if self.cells[cells.start].key == key => cells.for_each(|i| each(i, Some(&clip))),
            _ => {
                let mut from = cells.start;
                for (i, part) in clip.quarters(s.mid()).into_iter().enumerate() {
                    let next = key.child(i as u32);
                    let end = next.code() + (1u64 << (2 * (DEPTH - next.level)));
                    let to = from + self.codes[from..cells.end].partition_point(|&c| c < end);
                    self.descend(next, part, from..to, each);
                    from = to;
                }
            }
        }
    }

    /// The share of each square that some outlines cover.
    #[cfg(test)]
    pub(super) fn coverage(&self, rings: &[Vec<Point>]) -> Vec<Moments> {
        let mut out = vec![[0.0; 5]; self.cells.len()];
        self.overlay(rings, |i, clip| {
            out[i] = clip.map_or(FULL, |c| moments(c, self.square(&self.cells[i])));
        });
        out
    }
}
