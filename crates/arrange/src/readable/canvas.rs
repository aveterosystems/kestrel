//! Squared paper with what is drawn on it so far.

use crate::squares::{Area, Cell, Way};

/// One crossing of the grid. Nets are by their places, from one on, and zero is none.
#[derive(Clone, Copy, Debug, Default)]
struct Square {
    /// The nets of the wires that leave here, in the order of [`Way::ALL`]. A wire is noted at both its ends.
    wires: [u16; 4],
    /// The net of the pin that ends here.
    pin: u16,
    /// Which way a wire leaves that pin.
    way: Option<Way>,
    /// Whether a body or a text is here.
    is_covered: bool,
    /// The net whose pin wants to leave across here.
    held: u16,
}

#[derive(Clone, Debug)]
pub(super) struct Canvas {
    pub size: Cell,
    squares: Vec<Square>,
}

impl Canvas {
    pub fn new(size: Cell) -> Self {
        Self {
            size,
            squares: vec![Square::default(); (size.x * size.y) as usize],
        }
    }

    pub fn index(&self, cell: Cell) -> usize {
        (cell.y * self.size.x + cell.x) as usize
    }

    /// Everything but a margin at the edge, so that the neighbours of what is inside are always there.
    pub fn is_inside(&self, cell: Cell) -> bool {
        cell.x > 1 && cell.y > 1 && cell.x < self.size.x - 2 && cell.y < self.size.y - 2
    }

    fn at(&self, cell: Cell) -> &Square {
        &self.squares[self.index(cell)]
    }

    fn at_mut(&mut self, cell: Cell) -> Option<&mut Square> {
        let index = self.index(cell);
        if self.is_inside(cell) {
            self.squares.get_mut(index)
        } else {
            None
        }
    }

    pub fn cover(&mut self, area: Area) {
        for cell in area.cells() {
            if let Some(square) = self.at_mut(cell) {
                square.is_covered = true;
            }
        }
    }

    pub fn put_pin(&mut self, cell: Cell, way: Way, net: Option<usize>) {
        if let Some(square) = self.at_mut(cell) {
            square.is_covered = true;
            square.pin = net.map_or(0, number);
            square.way = Some(way);
        }
    }

    /// Keeps the way out of a pin free for its net.
    pub fn hold(&mut self, cell: Cell, way: Way, net: usize) {
        for n in 1..=4 {
            if let Some(square) = self.at_mut(cell.step(way, n))
                && square.held == 0
            {
                square.held = number(net);
            }
        }
    }

    /// Draws a wire along its corners.
    pub fn draw(&mut self, path: &[Cell], net: usize) {
        for (cell, way) in steps(path) {
            for (end, way) in [(cell, way), (cell.step(way, 1), way.back())] {
                if let Some(square) = self.at_mut(end) {
                    square.wires[way as usize] = number(net);
                }
            }
        }
    }

    /// The net of the wire that leaves a crossing one way.
    pub fn wire(&self, cell: Cell, way: Way) -> Option<usize> {
        place(self.at(cell).wires[way as usize])
    }

    /// Whether a net has a wire here.
    pub fn has(&self, cell: Cell, net: usize) -> bool {
        self.at(cell).wires.contains(&number(net))
    }

    /// Whether wires run past here on either side.
    pub fn beside(&self, cell: Cell, way: Way, net: usize) -> i32 {
        let sides = if way.is_level() {
            [Way::Up, Way::Down]
        } else {
            [Way::Left, Way::Right]
        };
        let other = |side: &&Way| {
            let wire = self.at(cell.step(**side, 1)).wires[way as usize];
            wire != 0 && wire != number(net)
        };
        sides.iter().filter(other).count() as i32
    }

    /// How many wires meet at a crossing.
    pub fn count(&self, cell: Cell) -> usize {
        self.at(cell).wires.iter().filter(|&&net| net != 0).count()
    }

    pub fn is_covered(&self, cell: Cell) -> bool {
        self.at(cell).is_covered
    }

    /// The net of the pin that ends here and the way out of it.
    pub fn pin(&self, cell: Cell) -> Option<(usize, Way)> {
        let square = self.at(cell);
        Some((place(square.pin)?, square.way?))
    }

    /// Whether nothing at all is here.
    pub fn is_free(&self, cell: Cell) -> bool {
        self.is_inside(cell) && !self.is_covered(cell) && self.count(cell) == 0
    }

    /// Whether another net wants to leave its pin across here.
    pub fn is_held(&self, cell: Cell, net: usize) -> bool {
        let held = self.at(cell).held;
        held != 0 && held != number(net)
    }

    /// Whether a wire of a net may begin here and lead one way, so that no more than three meet.
    pub fn may_leave(&self, cell: Cell, way: Way) -> bool {
        match self.pin(cell) {
            Some((_, out)) => way == out && self.count(cell) == 0,
            None => !self.is_covered(cell) && self.wire(cell, way).is_none() && self.count(cell) < 3,
        }
    }

    /// All that the wires of a net reach from a place.
    pub fn joined(&self, from: Cell, net: usize) -> Vec<Cell> {
        let mut all = vec![from];
        let mut n = 0;
        while let Some(&cell) = all.get(n) {
            n += 1;
            for way in Way::ALL {
                let next = cell.step(way, 1);
                if self.wire(cell, way) == Some(net) && !all.contains(&next) {
                    all.push(next);
                }
            }
        }
        all
    }

    /// Two sums over all crossings above and to the left: of what is taken, and of what is held for a pin.
    pub fn sums(&self) -> [Sums; 2] {
        let taken = |cell| i32::from(!self.is_free(cell));
        let held = |cell| i32::from(self.at(cell).held != 0);
        [Sums::of(self.size, taken), Sums::of(self.size, held)]
    }
}

fn number(net: usize) -> u16 {
    net as u16 + 1
}

fn place(number: u16) -> Option<usize> {
    (number as usize).checked_sub(1)
}

/// Each step along the corners of a path, by where it begins.
pub(super) fn steps(path: &[Cell]) -> impl Iterator<Item = (Cell, Way)> {
    path.windows(2).flat_map(|pair| {
        let (from, to) = (pair[0], pair[1]);
        let way = way_to(from, to);
        (0..from.steps_to(to)).map(move |n| (from.step(way, n), way))
    })
}

/// The way from one crossing to another in the same row or column.
pub(super) fn way_to(from: Cell, to: Cell) -> Way {
    match (to.x - from.x, to.y - from.y) {
        (x, 0) if x < 0 => Way::Left,
        (_, 0) => Way::Right,
        (_, y) if y < 0 => Way::Up,
        _ => Way::Down,
    }
}

/// A table that tells how much there is in any area in one step.
pub(super) struct Sums {
    size: Cell,
    sums: Vec<i32>,
}

impl Sums {
    fn of(size: Cell, value: impl Fn(Cell) -> i32) -> Self {
        let wide = size.x as usize + 1;
        let mut sums = vec![0; wide * (size.y as usize + 1)];
        for y in 0..size.y as usize {
            let mut row = 0;
            for x in 0..size.x as usize {
                let cell = Cell::new(x as i32, y as i32);
                row += if cell.x > 1 && cell.y > 1 && cell.x < size.x - 2 && cell.y < size.y - 2 {
                    value(cell)
                } else {
                    0
                };
                sums[(y + 1) * wide + x + 1] = sums[y * wide + x + 1] + row;
            }
        }
        Self { size, sums }
    }

    /// Whether an area is on the paper, with a little room around it.
    pub fn holds(&self, area: Area) -> bool {
        let last = self.size - Cell::new(4, 4);
        area.min.x > 3 && area.min.y > 3 && area.max.x < last.x && area.max.y < last.y
    }

    /// The sum over an area. What sticks out over the edge is left out.
    pub fn over(&self, area: Area) -> i32 {
        let clip = |v: i32, most: i32| v.clamp(0, most) as usize;
        let (left, right) = (clip(area.min.x, self.size.x), clip(area.max.x + 1, self.size.x));
        let (top, bottom) = (clip(area.min.y, self.size.y), clip(area.max.y + 1, self.size.y));
        let wide = self.size.x as usize + 1;
        let at = |x: usize, y: usize| self.sums[y * wide + x];
        at(right, bottom) + at(left, top) - at(left, bottom) - at(right, top)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wires_are_there_from_both_ends() {
        let mut canvas = Canvas::new(Cell::new(20, 20));
        let path = [Cell::new(5, 5), Cell::new(8, 5), Cell::new(8, 3)];
        canvas.draw(&path, 0);
        assert_eq!(canvas.wire(Cell::new(8, 5), Way::Up), Some(0));
        assert_eq!(canvas.wire(Cell::new(8, 5), Way::Left), Some(0));
        assert_eq!((canvas.count(path[0]), canvas.count(path[1])), (1, 2));
        assert_eq!(canvas.joined(path[2], 0).len(), 6);
        assert_eq!(canvas.sums()[0].over(Area::around(path)), 6);
    }
}
