//! A sheet of square cells, each in or out, and the ways to grow, shrink and straighten what is in.

use ecad_model::{MM, Nm, Point, Rect};

/// The side of a cell. The edges of the areas lie on this grid.
pub(super) const CELL: Nm = MM / 2;

/// Where the cells of a board lie.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Sheet {
    /// The corner of the first cell, on the grid of whole cells.
    pub from: Point,
    pub width: i32,
    pub height: i32,
}

/// A place on the sheet, across and down.
pub(super) type Cell = (i32, i32);

impl Sheet {
    pub fn over(room: Rect) -> Self {
        let from = Point::new(room.min.x.div_euclid(CELL) * CELL, room.min.y.div_euclid(CELL) * CELL);
        let cells = |length: Nm| (length.max(0) / CELL + 1) as i32;
        Self {
            from,
            width: cells(room.max.x - from.x),
            height: cells(room.max.y - from.y),
        }
    }

    pub fn len(&self) -> usize {
        self.width as usize * self.height as usize
    }

    pub fn has(&self, (x, y): Cell) -> bool {
        (0..self.width).contains(&x) && (0..self.height).contains(&y)
    }

    pub fn place(&self, (x, y): Cell) -> usize {
        y as usize * self.width as usize + x as usize
    }

    pub fn cell(&self, place: usize) -> Cell {
        let width = self.width as usize;
        ((place % width) as i32, (place / width) as i32)
    }

    /// The upper left corner of a cell.
    pub fn corner(&self, (x, y): Cell) -> Point {
        self.from + Point::new(Nm::from(x) * CELL, Nm::from(y) * CELL)
    }

    pub fn middle(&self, cell: Cell) -> Point {
        self.corner(cell) + Point::new(CELL / 2, CELL / 2)
    }

    /// The cells that a straight line goes over, each once.
    pub fn along(&self, from: Point, to: Point) -> Vec<Cell> {
        let steps = 2 * (to - from).x.abs().max((to - from).y.abs()) / CELL + 1;
        let at = |n: Nm| from + Point::new((to - from).x * n / steps, (to - from).y * n / steps) - self.from;
        let cells = (0..=steps).map(|n| (at(n).x.div_euclid(CELL) as i32, at(n).y.div_euclid(CELL) as i32));
        let mut cells: Vec<Cell> = cells.filter(|&cell| self.has(cell)).collect();
        cells.dedup();
        cells
    }

    /// The cells that a box covers some of.
    pub fn under(&self, area: Rect) -> impl Iterator<Item = Cell> + use<> {
        // An empty box has its least corner past its greatest, and gives no cells.
        let within = |at: Nm, most: i32| at.clamp(-1, Nm::from(most)) as i32;
        let first = |at: Nm, from: Nm, most: i32| within(at.saturating_sub(from).div_euclid(CELL), most).max(0);
        let last =
            |at: Nm, from: Nm, most: i32| within((at.saturating_sub(from) - 1).div_euclid(CELL), most).min(most - 1);
        let across = first(area.min.x, self.from.x, self.width)..=last(area.max.x, self.from.x, self.width);
        let down = first(area.min.y, self.from.y, self.height)..=last(area.max.y, self.from.y, self.height);
        down.flat_map(move |y| across.clone().map(move |x| (x, y)))
    }
}

/// The box of cells that a pad lies in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spot {
    from: Cell,
    to: Cell,
}

impl Spot {
    /// `None` for one that is off the sheet.
    pub fn new(sheet: &Sheet, area: Rect) -> Option<Self> {
        let mut cells = sheet.under(area);
        let from = cells.next()?;
        let to = cells.last().unwrap_or(from);
        Some(Self { from, to })
    }

    /// Its cells, and those that are no more than `by` away across and down.
    pub fn grown(&self, by: i32) -> impl Iterator<Item = Cell> + use<> {
        let across = self.from.0 - by..=self.to.0 + by;
        let down = self.from.1 - by..=self.to.1 + by;
        down.flat_map(move |y| across.clone().map(move |x| (x, y)))
    }

    /// How many of its four sides have a cell so far beside their middle.
    pub fn sides_on(&self, cells: &Cells, by: i32) -> usize {
        let middle = ((self.from.0 + self.to.0) / 2, (self.from.1 + self.to.1) / 2);
        let beside = [
            (self.from.0 - by, middle.1),
            (self.to.0 + by, middle.1),
            (middle.0, self.from.1 - by),
            (middle.0, self.to.1 + by),
        ];
        beside.into_iter().filter(|cell| cells.has(*cell)).count()
    }

    /// Whether any of these is no more than `by` away.
    pub fn is_near(&self, cells: &Cells, by: i32) -> bool {
        self.grown(by).any(|cell| cells.has(cell))
    }
}

/// Which cells are in.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Cells {
    pub sheet: Sheet,
    is_in: Vec<bool>,
}

impl Cells {
    pub fn none(sheet: Sheet) -> Self {
        Self {
            sheet,
            is_in: vec![false; sheet.len()],
        }
    }

    pub fn has(&self, cell: Cell) -> bool {
        self.sheet.has(cell) && self.is_in[self.sheet.place(cell)]
    }

    pub fn set(&mut self, cell: Cell, is_in: bool) {
        if self.sheet.has(cell) {
            let place = self.sheet.place(cell);
            self.is_in[place] = is_in;
        }
    }

    pub fn put(&mut self, cells: impl IntoIterator<Item = Cell>) {
        cells.into_iter().for_each(|cell| self.set(cell, true));
    }

    pub fn all(&self) -> impl Iterator<Item = Cell> + '_ {
        (0..self.is_in.len())
            .filter(|&n| self.is_in[n])
            .map(|n| self.sheet.cell(n))
    }

    fn with(&self, other: &Self, joined: impl Fn(bool, bool) -> bool) -> Self {
        let both = self.is_in.iter().zip(&other.is_in);
        Self {
            sheet: self.sheet,
            is_in: both.map(|(&one, &other)| joined(one, other)).collect(),
        }
    }

    pub fn and(&self, other: &Self) -> Self {
        self.with(other, |one, other| one && other)
    }

    pub fn or(&self, other: &Self) -> Self {
        self.with(other, |one, other| one || other)
    }

    pub fn without(&self, other: &Self) -> Self {
        self.with(other, |one, other| one && !other)
    }

    /// With every cell that is no more than `by` away across and down.
    pub fn grown(&self, by: i32) -> Self {
        let near = |cells: &Self, step: Cell| {
            let mut out = Self::none(self.sheet);
            for (x, y) in cells.all() {
                out.put((-by..=by).map(|n| (x + n * step.0, y + n * step.1)));
            }
            out
        };
        near(&near(self, (1, 0)), (0, 1))
    }

    /// The steps from each cell to the nearest that is out, across, down or both at once. 0 for one that is out.
    pub fn depths(&self) -> Vec<i32> {
        let Sheet { width, height, .. } = self.sheet;
        let mut deep: Vec<i32> = self
            .is_in
            .iter()
            .map(|&is_in| if is_in { i32::MAX - 1 } else { 0 })
            .collect();
        let ahead = [(-1, -1), (0, -1), (1, -1), (-1, 0)];
        for (cells, way) in [(false, 1), (true, -1)] {
            for n in 0..self.sheet.len() {
                let place = if cells { self.sheet.len() - 1 - n } else { n };
                let (x, y) = self.sheet.cell(place);
                for (dx, dy) in ahead {
                    let next = (x + way * dx, y + way * dy);
                    let beyond = if (0..width).contains(&next.0) && (0..height).contains(&next.1) {
                        deep[self.sheet.place(next)]
                    } else {
                        0
                    };
                    deep[place] = deep[place].min(beyond + 1);
                }
                if !self.is_in[place] {
                    deep[place] = 0;
                }
            }
        }
        deep
    }

    /// What of these can be reached from `from` over sides.
    pub fn joined_to(&self, from: impl IntoIterator<Item = Cell>) -> Self {
        let mut out = Self::none(self.sheet);
        let mut open: Vec<Cell> = from.into_iter().filter(|&cell| self.has(cell)).collect();
        while let Some(cell) = open.pop() {
            if out.has(cell) {
                continue;
            }
            out.set(cell, true);
            let (x, y) = cell;
            let next = [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)];
            open.extend(next.into_iter().filter(|&cell| self.has(cell) && !out.has(cell)));
        }
        out
    }
}
