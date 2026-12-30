//! Lines that cross. Two tracks cannot cross on one layer, so each costs a via or a way round.

use ecad_model::{Point, Rect};

use super::boxes::Boxes;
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

    /// Whether it matters if the two cross. Those on two sides of the board do not meet, as in the paper on Cypress,
    /// ISPD 2025.
    pub fn may_cross(&self, other: &Self) -> bool {
        self.wire != other.wire && (self.side == other.side || self.side > 1 || other.side > 1)
    }

    /// Whether the two cross where that matters.
    pub fn crosses(&self, other: &Self) -> bool {
        let apart = |a: i64, b: i64, c: i64, d: i64| a.max(b) <= c.min(d) || c.max(d) <= a.min(b);
        if apart(self.from.x, self.to.x, other.from.x, other.to.x)
            || apart(self.from.y, self.to.y, other.from.y, other.to.y)
            || !self.may_cross(other)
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
    Lines::new(lines.to_vec()).crossings() as usize
}

/// Lines that change one after the other, and how many others each crosses.
#[derive(Default)]
pub(super) struct Lines {
    all: Vec<Line>,
    boxes: Boxes,
    crossed: Vec<i64>,
}

impl Lines {
    pub fn new(all: Vec<Line>) -> Self {
        let boxes = Boxes::new(all.iter().map(Line::around));
        let mut lines = Self {
            all,
            boxes,
            crossed: Vec::new(),
        };
        lines.crossed = lines.all.iter().map(|line| lines.across(line).count() as i64).collect();
        lines
    }

    pub fn crossings(&self) -> i64 {
        self.crossed.iter().sum::<i64>() / 2
    }

    /// How many pairs cross where at least one is among `which`.
    pub fn crossings_of(&self, which: &[u32]) -> i64 {
        let with_others: i64 = which.iter().map(|&n| self.crossed[n as usize]).sum();
        // Those with both among them were counted twice.
        with_others - pairs(which.iter().map(|&n| self.all[n as usize])).len() as i64
    }

    /// Puts `new` in the place of the lines in `which`, which is in order, unless they are then in more than `most`
    /// crossings.
    pub fn change(&mut self, which: &[u32], new: &[Line], most: i64) -> bool {
        let stays = |other: &usize| which.binary_search(&(*other as u32)).is_err();
        let among = pairs(new.iter().copied());
        let mut with_others = Vec::new();
        for (at, line) in new.iter().enumerate() {
            if (among.len() + with_others.len()) as i64 > most {
                return false;
            }
            with_others.extend(self.across(line).filter(stays).map(|other| (at, other)));
        }
        if (among.len() + with_others.len()) as i64 > most {
            return false;
        }
        for &n in which {
            let old: Vec<usize> = self.across(&self.all[n as usize]).filter(stays).collect();
            old.into_iter().for_each(|other| self.crossed[other] -= 1);
            self.crossed[n as usize] = 0;
        }
        for (one, other) in among {
            self.crossed[which[one] as usize] += 1;
            self.crossed[which[other] as usize] += 1;
        }
        for (at, other) in with_others {
            self.crossed[which[at] as usize] += 1;
            self.crossed[other] += 1;
        }
        for (&n, line) in which.iter().zip(new) {
            self.all[n as usize] = *line;
            self.boxes.set(n as usize, &line.around());
        }
        true
    }

    /// The lines that cross one.
    fn across(&self, line: &Line) -> impl Iterator<Item = usize> {
        let mut found = Vec::new();
        self.boxes.at(&line.around(), |other| {
            if line.crosses(&self.all[other]) {
                found.push(other);
            }
        });
        found.into_iter()
    }
}

/// The places of those that cross each other.
fn pairs(lines: impl Iterator<Item = Line>) -> Vec<(usize, usize)> {
    let lines: Vec<Line> = lines.collect();
    let mut found = Vec::new();
    for (n, line) in lines.iter().enumerate() {
        let after = (n + 1..lines.len()).filter(|&m| line.crosses(&lines[m]));
        found.extend(after.map(|m| (n, m)));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::dice::Dice;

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

    #[test]
    fn crossings_stay_right_as_lines_change() {
        let mut dice = Dice::new(3, 0);
        let mut any = |wire| {
            let mut at = || (dice.below(100) as i64 * 1000, dice.below(100) as i64 * 1000);
            line(wire % 20, (wire % 3) as u8, at(), at())
        };
        let mut plain: Vec<Line> = (0..60).map(&mut any).collect();
        let mut lines = Lines::new(plain.clone());
        for n in 0..50 {
            let which = [n, n + 3, n + 9];
            let new = which.map(&mut any);
            let before = crossings(&plain) as i64;
            which.iter().zip(new).for_each(|(&n, line)| plain[n as usize] = line);
            let after = crossings(&plain) as i64;
            let most = lines.crossings_of(&which) + after - before;
            assert!(!lines.change(&which, &new, most - 1) && lines.crossings() == before);
            assert!(lines.change(&which, &new, most));
            assert_eq!(lines.crossings(), after);
        }
    }
}
