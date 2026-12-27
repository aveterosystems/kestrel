//! Squared paper with what is drawn on it so far.

use super::costs::{BESIDE, BRANCH, CROSSING, HELD};
use super::sums::Sums;
use crate::squares::{Area, Cell, Way};

/// One crossing of the grid. Nets are by their places, from one on, and zero is none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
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
    /// Around all that was ever drawn on.
    used: Area,
    /// What was in each square before it was drawn on, so that it can be taken back.
    before: Vec<(u32, Square)>,
}

impl Canvas {
    pub fn new(size: Cell) -> Self {
        let mut squares = vec![Square::default(); (size.x * size.y) as usize];
        // Nothing comes to the margin, so that nobody has to look for the edge on the way.
        let all = Area {
            min: Cell::default(),
            max: size - Cell::new(1, 1),
        };
        for (square, cell) in std::iter::zip(&mut squares, all.cells()) {
            square.is_covered = !is_inside(size, cell);
        }
        Self {
            size,
            squares,
            used: Area::EMPTY,
            before: Vec::new(),
        }
    }

    pub fn index(&self, cell: Cell) -> usize {
        (cell.y * self.size.x + cell.x) as usize
    }

    /// Everything but a margin at the edge, so that the neighbours of what is inside are always there.
    pub fn is_inside(&self, cell: Cell) -> bool {
        is_inside(self.size, cell)
    }

    fn at(&self, cell: Cell) -> &Square {
        &self.squares[self.index(cell)]
    }

    fn at_mut(&mut self, cell: Cell) -> Option<&mut Square> {
        if !self.is_inside(cell) {
            return None;
        }
        let index = self.index(cell);
        let square = self.squares.get_mut(index)?;
        self.before.push((index as u32, *square));
        self.used = self.used.with(cell);
        Some(square)
    }

    /// Now, to come back to by [`back_to`](Self::back_to).
    pub fn now(&self) -> usize {
        self.before.len()
    }

    pub fn back_to(&mut self, then: usize) {
        for (index, square) in self.before.drain(then..).rev() {
            self.squares[index as usize] = square;
        }
    }

    /// Forgets how it was before.
    pub fn settle(&mut self) {
        self.before.clear();
    }

    /// Takes everything off.
    pub fn wipe(&mut self) {
        for cell in self.used.cells() {
            if *self.at(cell) != Square::default()
                && let Some(square) = self.at_mut(cell)
            {
                *square = Square::default();
            }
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

    /// The place next to another one, both as [`index`](Self::index) gives them.
    pub fn next(&self, from: usize, way: Way) -> usize {
        match way {
            Way::Right => from + 1,
            Way::Down => from + self.size.x as usize,
            Way::Left => from - 1,
            Way::Up => from - self.size.x as usize,
        }
    }

    /// Whether any wire comes to a place.
    pub fn has_wires(&self, index: usize) -> bool {
        self.squares[index].wires != [0; 4]
    }

    /// What it costs more to come to the next place one way, or `None` if no wire of this net may.
    pub fn entry(&self, from: usize, way: Way, net: usize) -> Option<i32> {
        if self.squares[from].wires[way as usize] != 0 {
            return None;
        }
        let (to, net) = (self.next(from, way), number(net));
        let square = &self.squares[to];
        if square.is_covered {
            return (square.pin == net && square.way == Some(way.back())).then_some(0);
        }
        let [one, other] = if way.is_level() {
            [Way::Up, Way::Down]
        } else {
            [Way::Left, Way::Right]
        };
        if square.wires == [0; 4] {
            let is_beside = |side: Way| {
                let wire = self.squares[self.next(to, side)].wires[way as usize];
                i32::from(wire != 0 && wire != net)
            };
            let held = i32::from(square.held != 0 && square.held != net);
            return Some((is_beside(one) + is_beside(other)) * BESIDE + held * HELD);
        }
        let count = square.wires.iter().filter(|&&net| net != 0).count();
        if square.wires.contains(&net) {
            return (count < 3).then_some(BRANCH);
        }
        let across = square.wires[one as usize];
        (count == 2 && across != 0 && across == square.wires[other as usize]).then_some(CROSSING)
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

    /// Two sums over a part of the paper: of what is taken, and of what is held for a pin.
    pub fn sums(&self, known: Area) -> [Sums; 2] {
        let taken = |cell| i32::from(!self.is_free(cell));
        let held = |cell| i32::from(self.at(cell).held != 0);
        [Sums::of(self.size, known, taken), Sums::of(self.size, known, held)]
    }
}

fn is_inside(size: Cell, cell: Cell) -> bool {
    cell.x > 1 && cell.y > 1 && cell.x < size.x - 2 && cell.y < size.y - 2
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
        assert_eq!(canvas.sums(Area::around(path).grown(9))[0].over(Area::around(path)), 6);
    }
}
