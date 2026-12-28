//! The best way to have panels in rows, by simulated annealing (S. Kirkpatrick, C. D. Gelatt and M. P. Vecchi,
//! "Optimization by simulated annealing", Science 220, 1983), as D. F. Wong and C. L. Liu, "A new algorithm for
//! floorplan design" (Design Automation Conference 1986), do it for slicing floorplans. The numbers it draws are always
//! the same, and so is what comes out.

use rayon::prelude::*;

use super::reading::Wanted;
use super::rows::{After, Room, Rows};
use crate::squares::Area;

/// How many beginnings are tried, and how many changes from each. The amounts are what 20 panels in a tenth of a second
/// allow.
const BEGINNINGS: u64 = 8;
const CHANGES: usize = 5_000;
/// What a change may cost at first and at last to be made nevertheless.
const WARM: f64 = 2.0;
const COLD: f64 = 0.01;
/// What it costs not to fit, by how much.
const UNFIT: f64 = 1_000.0;

/// The frames of the best way found, or `None` if they have no room on this paper.
pub(super) fn best(wanted: &Wanted, room: &Room) -> Option<Vec<Area>> {
    if wanted.least.is_empty() {
        return Some(Vec::new());
    }
    let all: Vec<(f64, Rows)> = (0..BEGINNINGS)
        .into_par_iter()
        .map(|n| anneal(wanted, room, n))
        .collect();
    let best = all.into_iter().min_by(|a, b| a.0.total_cmp(&b.0))?;
    best.1.frames(&wanted.least, room).ok()
}

fn cost(wanted: &Wanted, room: &Room, rows: &Rows) -> f64 {
    match rows.frames(&wanted.least, room) {
        Ok(frames) => wanted.cost(&frames, room),
        Err(over) => UNFIT + f64::from(over),
    }
}

fn anneal(wanted: &Wanted, room: &Room, beginning: u64) -> (f64, Rows) {
    let count = wanted.least.len();
    let mut random = Random(beginning.wrapping_mul(0x9E37_79B9_7F4A_7C15) + 1);
    let kinds = [After::Beside, After::InNewBand, After::Below];
    let first = (0..count).map(|n| (n, kinds[(random.below(3) * usize::from(beginning > 0)) % 3]));
    let mut now = Rows(first.collect());
    let mut at = cost(wanted, room, &now);
    let mut best = (at, now.clone());
    for change in 0..CHANGES {
        let heat = WARM * (COLD / WARM).powf(change as f64 / CHANGES as f64);
        let mut next = now.clone();
        let (a, b) = (random.below(count), random.below(count));
        match random.below(4) {
            0 => (next.0[a].0, next.0[b].0) = (next.0[b].0, next.0[a].0),
            1 => {
                let one = next.0.remove(a);
                next.0.insert(b, one);
            }
            _ => next.0[a].1 = kinds[random.below(3)],
        }
        let then = cost(wanted, room, &next);
        if then <= at || random.part() < ((at - then) / heat).exp() {
            (now, at) = (next, then);
            if at < best.0 {
                best = (at, now.clone());
            }
        }
    }
    best
}

/// Numbers that look like chance (SplitMix64).
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }

    fn part(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Link;
    use crate::squares::Cell;

    #[test]
    fn what_comes_in_stands_first_and_twins_side_by_side() {
        let sizes = [(50, 30), (45, 28), (60, 60), (50, 40), (50, 40)];
        let link = |from, to| Link { from, to, weight: 1.0 };
        let wanted = Wanted {
            least: sizes.map(|(x, y)| Cell::new(x, y)).to_vec(),
            links: vec![link(0, 1), link(1, 2), link(2, 3), link(2, 4)],
            is_input: vec![true, false, false, false, false],
            alike: vec![0, 1, 2, 3, 3],
            was: vec![None; 5],
        };
        let room = Room::on((297_000_000, 210_000_000));
        let frames = best(&wanted, &room).unwrap();
        assert_eq!(frames[0].min, room.inside.min);
        assert!(
            frames[3].min.x == frames[4].min.x || frames[3].min.y == frames[4].min.y,
            "{frames:?}"
        );
        assert!(frames[3].min.x > frames[2].max.x || frames[3].min.y > frames[2].min.y);
        assert_eq!(frames, best(&wanted, &room).unwrap());
    }
}
