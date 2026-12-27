//! Squared paper: everything stands on KiCad's grid of 1.27 mm (50 mil).

use std::ops::{Add, Sub};

use ecad_model::{Nm, Point, Rect};

/// The distance between two lines of the grid.
pub const STEP: Nm = 1_270_000;

/// How far texts and bodies keep from wires, which run on the grid.
const GAP: Nm = 250_000;

/// A crossing of two lines of the grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Cell {
    pub x: i32,
    pub y: i32,
}

impl Cell {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// The crossing nearest to a place.
    pub fn near(p: Point) -> Self {
        let round = |v: Nm| (v + STEP / 2).div_euclid(STEP) as i32;
        Self::new(round(p.x), round(p.y))
    }

    /// The crossing at a place, if there is one.
    pub fn at(p: Point) -> Option<Self> {
        Some(Self::near(p)).filter(|cell| cell.point() == p)
    }

    pub fn point(self) -> Point {
        Point::new(Nm::from(self.x) * STEP, Nm::from(self.y) * STEP)
    }

    pub fn step(self, way: Way, by: i32) -> Self {
        let (x, y) = way.unit();
        Self::new(self.x + x * by, self.y + y * by)
    }

    /// How many steps it is to another one along the grid.
    pub fn steps_to(self, other: Self) -> i32 {
        (self.x - other.x).abs() + (self.y - other.y).abs()
    }
}

impl Add for Cell {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y)
    }
}

impl Sub for Cell {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y)
    }
}

/// One of the four ways along the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Way {
    Right,
    Down,
    Left,
    Up,
}

impl Way {
    pub const ALL: [Self; 4] = [Self::Right, Self::Down, Self::Left, Self::Up];

    pub fn unit(self) -> (i32, i32) {
        match self {
            Self::Right => (1, 0),
            Self::Down => (0, 1),
            Self::Left => (-1, 0),
            Self::Up => (0, -1),
        }
    }

    pub fn back(self) -> Self {
        Self::ALL[(self as usize + 2) % 4]
    }

    pub fn is_level(self) -> bool {
        matches!(self, Self::Right | Self::Left)
    }

    /// The way that a line from the origin to a place mostly runs.
    pub fn towards(p: Point) -> Self {
        match (p.x.abs() >= p.y.abs(), p.x >= 0, p.y >= 0) {
            (true, true, _) => Self::Right,
            (true, false, _) => Self::Left,
            (false, _, true) => Self::Down,
            (false, _, false) => Self::Up,
        }
    }
}

/// The crossings from one corner to another, both included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub min: Cell,
    pub max: Cell,
}

impl Area {
    pub const EMPTY: Self = Self {
        min: Cell::new(i32::MAX, i32::MAX),
        max: Cell::new(i32::MIN, i32::MIN),
    };

    /// The crossings that something as large as this covers or comes too close to.
    pub fn under(r: Rect) -> Self {
        let r = r.grown(GAP);
        let up = |v: Nm| v.div_euclid(STEP) as i32 + i32::from(v.rem_euclid(STEP) != 0);
        let down = |v: Nm| v.div_euclid(STEP) as i32;
        Self {
            min: Cell::new(up(r.min.x), up(r.min.y)),
            max: Cell::new(down(r.max.x), down(r.max.y)),
        }
    }

    pub fn around(cells: impl IntoIterator<Item = Cell>) -> Self {
        cells.into_iter().fold(Self::EMPTY, |area, cell| area.with(cell))
    }

    pub fn is_empty(&self) -> bool {
        self.min.x > self.max.x || self.min.y > self.max.y
    }

    pub fn with(self, cell: Cell) -> Self {
        Self {
            min: Cell::new(self.min.x.min(cell.x), self.min.y.min(cell.y)),
            max: Cell::new(self.max.x.max(cell.x), self.max.y.max(cell.y)),
        }
    }

    pub fn union(self, o: Self) -> Self {
        if o.is_empty() {
            self
        } else {
            self.with(o.min).with(o.max)
        }
    }

    pub fn moved(self, by: Cell) -> Self {
        if self.is_empty() {
            return self;
        }
        Self {
            min: self.min + by,
            max: self.max + by,
        }
    }

    pub fn grown(self, by: i32) -> Self {
        Self {
            min: self.min - Cell::new(by, by),
            max: self.max + Cell::new(by, by),
        }
    }

    pub fn meets(&self, o: &Self) -> bool {
        self.min.x <= o.max.x && o.min.x <= self.max.x && self.min.y <= o.max.y && o.min.y <= self.max.y
    }

    /// Whether all of another area lies in this one.
    pub fn holds(&self, o: &Self) -> bool {
        self.min.x <= o.min.x && self.min.y <= o.min.y && self.max.x >= o.max.x && self.max.y >= o.max.y
    }

    /// How many steps it is from one to the other.
    pub fn gap(&self, o: &Self) -> i32 {
        let level = (o.min.x - self.max.x).max(self.min.x - o.max.x).max(0);
        level + (o.min.y - self.max.y).max(self.min.y - o.max.y).max(0)
    }

    /// How many crossings it is wide and high.
    pub fn size(&self) -> Cell {
        if self.is_empty() {
            return Cell::default();
        }
        self.max - self.min + Cell::new(1, 1)
    }

    pub fn cells(self) -> impl Iterator<Item = Cell> {
        (self.min.y..=self.max.y).flat_map(move |y| (self.min.x..=self.max.x).map(move |x| Cell::new(x, y)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_area_holds_what_is_covered_or_too_close() {
        let text = Rect::around([Point::mm(1.0, -0.6), Point::mm(4.0, 0.6)]);
        assert_eq!(
            Area::under(text),
            Area {
                min: Cell::new(1, 0),
                max: Cell::new(3, 0)
            }
        );
        // A line of text is never so low that it slips between two rows.
        let between = Rect::around([Point::mm(0.0, 0.1), Point::mm(1.0, 1.2)]);
        assert!(!Area::under(between).is_empty());
        assert_eq!(Area::EMPTY.size(), Cell::default());
        assert_eq!(Cell::near(Point::mm(-1.0, 2.0)), Cell::new(-1, 2));
        assert_eq!(Cell::at(Point::mm(-1.0, 2.54)), None);
    }

    #[test]
    fn ways_turn_and_point() {
        assert_eq!(Way::Up.back(), Way::Down);
        assert_eq!(Way::towards(Point::mm(-3.0, 1.0)), Way::Left);
        assert_eq!(Cell::new(2, 2).step(Way::Up, 3), Cell::new(2, -1));
    }
}
