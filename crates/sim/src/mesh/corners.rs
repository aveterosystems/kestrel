//! Which squares share the values at their corners.

use super::key::{Codes, DEPTH};
use super::pieces::Openings;
use super::{Cell, Key, Sheet, corner_weights};
use crate::sets::Sets;

/// Where a corner's value comes from.
#[derive(Clone, Copy)]
enum Rule {
    /// It is one of the unknowns.
    Free,
    /// Halfway between two others.
    Between(u32, u32),
    /// Carried on from the four corners of another square.
    Beyond([u32; 4], [f64; 4]),
}

/// The two corners on each side: left, right, top, bottom.
const SIDE: [[usize; 2]; 4] = [[0, 2], [1, 3], [0, 1], [2, 3]];

/// The corners that copper joins across the sides of squares. A corner is numbered by its cell and
/// its place there, so that cell 5 has corners 20 to 23.
struct Joints<'a> {
    cells: &'a [Cell],
    codes: &'a [u64],
    open: &'a [Openings],
    /// The first cell in the square of each code.
    first: Codes<u32>,
    sets: Sets,
    /// Corners halfway along a larger square's side, with the two ends of that side.
    halfway: Vec<(u32, u32, u32)>,
    /// Cells whose copper meets.
    links: Vec<(u32, u32)>,
}

impl<'a> Joints<'a> {
    fn new(cells: &'a [Cell], codes: &'a [u64], open: &'a [Openings]) -> Self {
        let mut first: Codes<u32> = Codes::default();
        for (i, &code) in codes.iter().enumerate() {
            first.entry(code).or_insert(i as u32);
        }
        let mut joints = Self {
            cells,
            codes,
            open,
            first,
            sets: Sets::new(cells.len() * 4),
            halfway: Vec::new(),
            links: Vec::new(),
        };
        for i in 0..cells.len() {
            (0..4).for_each(|side| joints.join_side(i, side));
        }
        joints
    }

    /// Joins the corners along one side of a cell to every cell that its copper meets there.
    fn join_side(&mut self, i: usize, side: usize) {
        if self.open[i][side].is_empty() {
            return;
        }
        let Some((start, larger)) = self.beside(i, side) else {
            return;
        };
        let key = self.cells[i].key;
        let half = (if side < 2 { key.y } else { key.x } & 1) as usize;
        let onto = |t: f64| if larger { (t + half as f64) / 2.0 } else { t };
        let code = self.codes[start as usize];
        for j in (start..).take_while(|&j| self.codes.get(j as usize) == Some(&code)) {
            let theirs = &self.open[j as usize][side ^ 1];
            let meets = |&(a, b): &(f64, f64)| theirs.iter().any(|&(c, d)| onto(b).min(d) - onto(a).max(c) > 1e-9);
            if !self.open[i][side].iter().any(meets) {
                continue;
            }
            self.links.push((i as u32, j));
            let mine = SIDE[side].map(|c| i as u32 * 4 + c as u32);
            let ends = SIDE[side ^ 1].map(|c| j * 4 + c as u32);
            if larger {
                // One corner is shared and the other is halfway along the larger side.
                self.sets.join(mine[half], ends[half]);
                self.halfway.push((mine[1 - half], ends[0], ends[1]));
            } else {
                self.sets.join(mine[0], ends[0]);
                self.sets.join(mine[1], ends[1]);
            }
        }
    }

    /// The first cell in the square next door, and whether that square is larger.
    fn beside(&self, i: usize, side: usize) -> Option<(u32, bool)> {
        let next = self.cells[i].key.beside(side)?;
        let at = |key: Key| {
            self.first
                .get(&key.code())
                .filter(|&&j| self.cells[j as usize].key == key)
        };
        let larger = (next.level > 0).then(|| next.parent()).and_then(at);
        // Two of one size meet twice; once is enough.
        match (at(next), larger) {
            (Some(&j), _) if side % 2 == 1 => Some((j, false)),
            (None, Some(&j)) => Some((j, true)),
            _ => None,
        }
    }
}

impl Sheet {
    /// Gives neighbouring corners the same value wherever copper crosses the side between them.
    pub(super) fn connect(&mut self, open: &[Openings]) {
        let Joints {
            mut sets,
            halfway,
            links,
            ..
        } = Joints::new(&self.cells, &self.codes, open);
        let corners = self.cells.len() * 4;
        let mut rules = vec![Rule::Free; corners];
        for (corner, a, b) in halfway {
            let (corner, a, b) = (sets.find(corner), sets.find(a), sets.find(b));
            if corner != a && corner != b {
                rules[corner as usize] = Rule::Between(a, b);
            }
        }
        self.steady(&mut sets, &links, &mut rules);
        let mut number = vec![u32::MAX; corners];
        let mut free = vec![u32::MAX; corners];
        self.starts.push(0);
        for corner in 0..corners as u32 {
            let set = sets.find(corner);
            if number[set as usize] == u32::MAX {
                number[set as usize] = self.starts.len() as u32 - 1;
                let start = self.parts.len();
                self.follow(set, 1.0, &rules, &mut free, 0);
                self.merge_parts(start);
                self.starts.push(self.parts.len() as u32);
            }
            self.cells[corner as usize / 4].nodes[corner as usize % 4] = number[set as usize];
        }
    }

    /// A corner that only touches slivers of copper is hardly held by anything, which would make
    /// the equations very slow to settle. Such corners take the value that the nearest well-filled
    /// square gives when its slope is carried on (Badia, Verdugo and Martín, 2018). An even slope
    /// stays exact.
    fn steady(&self, sets: &mut Sets, links: &[(u32, u32)], rules: &mut [Rule]) {
        let held = self.held(sets, rules);
        let nearest = self.nearest_filled(links);
        for corner in 0..rules.len() as u32 {
            let set = sets.find(corner) as usize;
            let Some(from) = nearest[corner as usize / 4] else {
                continue;
            };
            if held[set] || !matches!(rules[set], Rule::Free) {
                continue;
            }
            let place = self
                .square(&self.cells[corner as usize / 4])
                .corner(corner as usize % 4);
            let weights = corner_weights(self.square(&self.cells[from as usize]).local(place));
            rules[set] = Rule::Beyond([0, 1, 2, 3].map(|c| sets.find(from * 4 + c)), weights);
        }
    }

    fn filled(&self, cell: u32) -> bool {
        const FILLED: f64 = 0.2;
        self.cells[cell as usize].moments[0] >= FILLED
    }

    /// Which sets of corners touch a well-filled square, or have others hanging on them that do.
    fn held(&self, sets: &mut Sets, rules: &[Rule]) -> Vec<bool> {
        let mut held = vec![false; rules.len()];
        for corner in 0..rules.len() as u32 {
            if self.filled(corner / 4) {
                held[sets.find(corner) as usize] = true;
            }
        }
        // What a held corner hangs on is held through it. Without this, two corners could each take
        // their value from the other.
        let mut todo: Vec<u32> = (0..held.len() as u32).filter(|&i| held[i as usize]).collect();
        while let Some(i) = todo.pop() {
            if let Rule::Between(a, b) = rules[i as usize] {
                for c in [a, b] {
                    if !std::mem::replace(&mut held[c as usize], true) {
                        todo.push(c);
                    }
                }
            }
        }
        held
    }

    /// For each cell the well-filled one it hangs on, at most two steps away.
    fn nearest_filled(&self, links: &[(u32, u32)]) -> Vec<Option<u32>> {
        let share = |i: u32| self.cells[i as usize].moments[0];
        let mut nearest: Vec<Option<u32>> = (0..self.cells.len() as u32)
            .map(|i| self.filled(i).then_some(i))
            .collect();
        for _ in 0..2 {
            // The fullest neighbour wins, whatever the order.
            let mut found: Vec<(u32, u32)> = Vec::new();
            for &(i, j) in links {
                for (a, b) in [(i, j), (j, i)] {
                    if let (None, Some(filled)) = (nearest[a as usize], nearest[b as usize]) {
                        found.push((a, filled));
                    }
                }
            }
            found.sort_unstable_by(|a, b| {
                a.0.cmp(&b.0)
                    .then(share(b.1).total_cmp(&share(a.1)))
                    .then(a.1.cmp(&b.1))
            });
            for (a, filled) in found {
                nearest[a as usize].get_or_insert(filled);
            }
        }
        nearest
    }

    fn follow(&mut self, set: u32, share: f64, rules: &[Rule], free: &mut [u32], deep: u8) {
        match rules[set as usize] {
            // Halfway points lead to larger squares, and carried ones only to held corners, so the
            // chain always ends.
            Rule::Between(a, b) if deep < DEPTH => {
                self.follow(a, share / 2.0, rules, free, deep + 1);
                self.follow(b, share / 2.0, rules, free, deep + 1);
            }
            Rule::Beyond(sets, weights) if deep < DEPTH => {
                for (set, w) in sets.into_iter().zip(weights).filter(|(_, w)| *w != 0.0) {
                    self.follow(set, share * w, rules, free, deep + 1);
                }
            }
            _ => {
                let id = &mut free[set as usize];
                if *id == u32::MAX {
                    *id = self.free as u32;
                    self.free += 1;
                }
                self.parts.push((*id, share));
            }
        }
    }

    /// Adds up shares of the same value, which can be reached by more than one way.
    fn merge_parts(&mut self, start: usize) {
        self.parts[start..].sort_unstable_by_key(|p| p.0);
        let mut to = start;
        for i in start + 1..self.parts.len() {
            if self.parts[i].0 == self.parts[to].0 {
                self.parts[to].1 += self.parts[i].1;
            } else {
                to += 1;
                self.parts[to] = self.parts[i];
            }
        }
        self.parts.truncate(to + 1);
    }
}
