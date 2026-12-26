//! Lines that cross. Two tracks cannot cross on one layer, so each costs a via or a way round.

use ecad_model::{Point, Rect};

use super::Anneal;
use crate::scene::{Link, Scene, Spot};

/// A line with what decides whether it can be in the way of another.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Line {
    pub wire: u32,
    /// The side of the board both ends are on, or 2 when a track has to change over anyway or can be on either.
    pub side: u8,
    pub from: Point,
    pub to: Point,
}

impl Line {
    pub fn of(scene: &Scene, link: &Link, spots: &[Spot]) -> Self {
        let side = |(body, pin): (u32, u32)| scene.bodies[body as usize].pins[pin as usize].side;
        Self {
            wire: link.wire,
            side: match (side(link.from), side(link.to)) {
                (Some(a), Some(b)) if a == b => a,
                _ => 2,
            },
            from: scene.pin(link.from, spots),
            to: scene.pin(link.to, spots),
        }
    }

    pub fn around(&self) -> Rect {
        Rect::around([self.from, self.to])
    }

    /// Whether the two cross. Those on two sides of the board do not meet, as in the paper on Cypress, ISPD 2025.
    pub fn crosses(&self, other: &Self) -> bool {
        let apart = |a: i64, b: i64, c: i64, d: i64| a.max(b) <= c.min(d) || c.max(d) <= a.min(b);
        if apart(self.from.x, self.to.x, other.from.x, other.to.x)
            || apart(self.from.y, self.to.y, other.from.y, other.to.y)
            || self.wire == other.wire
            || (self.side < 2 && other.side < 2 && self.side != other.side)
        {
            return false;
        }
        parted(self.from, self.to, other.from, other.to) && parted(other.from, other.to, self.from, self.to)
    }
}

/// Whether two places are on two sides of a line.
fn parted(a: Point, b: Point, p: Point, q: Point) -> bool {
    let way = b - a;
    let side = |p: Point| way.x as f64 * (p.y - a.y) as f64 - way.y as f64 * (p.x - a.x) as f64;
    side(p) * side(q) < 0.0
}

/// How many pairs of lines cross.
pub(crate) fn crossings(lines: &[Line]) -> usize {
    let after = |(n, line): (usize, &Line)| lines[n + 1..].iter().filter(|other| line.crosses(other)).count();
    lines.iter().enumerate().map(after).sum()
}

impl Anneal<'_> {
    /// How many pairs of lines cross where at least one is among `moved`, which is in order.
    pub(super) fn crossings_of(&self, moved: &[u32]) -> i64 {
        let mut count = 0;
        for &n in moved {
            let line = self.lines[n as usize];
            self.line_boxes.at(&line.around(), |other| {
                count += i64::from(line.crosses(&self.lines[other]))
            });
        }
        // Those with both among them were counted twice.
        for (at, &n) in moved.iter().enumerate() {
            let line = self.lines[n as usize];
            count -= moved[at + 1..]
                .iter()
                .filter(|&&m| line.crosses(&self.lines[m as usize]))
                .count() as i64;
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(wire: u32, side: u8, from: (i64, i64), to: (i64, i64)) -> Line {
        Line {
            wire,
            side,
            from: Point::new(from.0, from.1),
            to: Point::new(to.0, to.1),
        }
    }

    #[test]
    fn lines_cross_when_each_parts_the_ends_of_the_other() {
        let level = line(1, 0, (0, 0), (10, 0));
        let through = |wire, side| line(wire, side, (5, -5), (6, 5));
        assert!(level.crosses(&through(2, 0)) && level.crosses(&through(2, 2)));
        assert!(!level.crosses(&through(1, 0)) && !level.crosses(&through(2, 1)));
        assert!(!level.crosses(&line(2, 0, (5, 0), (5, 5))), "only touching");
        assert!(!level.crosses(&line(2, 0, (11, -5), (11, 5))));
        assert_eq!(crossings(&[level, through(2, 0), through(3, 0)]), 2);
    }
}
