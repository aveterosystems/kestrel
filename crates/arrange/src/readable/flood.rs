//! The best way for a wire, found by letting it spread over the paper: shortest paths over crossings and directions,
//! nearest to the goal first if there is one (the A* of P. E. Hart, N. J. Nilsson and B. Raphael, 1968), as in M. Wybrow, K. Marriott and P. J. Stuckey, "Orthogonal connector routing" (Graph Drawing 2009).
//!
//! Wires never run through bodies, texts or pins of other nets, never on top of each other, and cross only straight.
//! No more than three ends of one net meet in a place, so that every join can be told from a crossing.

use super::canvas::Canvas;
use super::costs::{BEND, BESIDE, BRANCH, CROSSING, HELD};
use crate::squares::{Area, Cell, Way};

/// Where a wire comes to.
#[derive(Clone, Copy, Debug)]
pub(super) struct Arrival {
    pub cell: Cell,
    /// The way it runs when it gets there.
    pub way: Way,
    pub cost: i32,
    /// Whether it has reached the same net, so that it ends here.
    pub is_end: bool,
}

/// What it costs to get from a net to every place around it. It is used again and again to save memory.
#[derive(Clone, Debug, Default)]
pub(super) struct Flood {
    size: Cell,
    costs: Vec<i32>,
    before: Vec<u32>,
    touched: Vec<u32>,
    /// Where it should come to, if that is known.
    goal: Option<Area>,
    /// Places to go on from, by what they cost at least by the time they get to the goal.
    open: Vec<Vec<u32>>,
    /// Where it begins, which is no end.
    own: Vec<bool>,
}

const FAR: i32 = i32::MAX / 4;

impl Flood {
    fn clear(&mut self, canvas: &Canvas) {
        if self.size != canvas.size {
            let count = (canvas.size.x * canvas.size.y) as usize;
            *self = Self {
                size: canvas.size,
                costs: vec![FAR; count * 4],
                before: vec![0; count * 4],
                own: vec![false; count],
                ..Self::default()
            };
        }
        for state in self.touched.drain(..) {
            self.costs[state as usize] = FAR;
            self.own[state as usize / 4] = false;
        }
        self.open.iter_mut().for_each(Vec::clear);
    }

    fn state(&self, cell: Cell, way: Way) -> u32 {
        ((cell.y * self.size.x + cell.x) * 4) as u32 + way as u32
    }

    fn cell(&self, state: u32) -> (Cell, Way) {
        let place = (state / 4) as i32;
        (
            Cell::new(place % self.size.x, place / self.size.x),
            Way::ALL[state as usize % 4],
        )
    }

    /// Spreads from `from`, cheapest first, no further than `most`, and only where a goal is still in reach. `visit` sees each arrival once and says
    /// whether to go on. Ends are only told of where `from` doesn't reach itself.
    pub fn run(
        &mut self,
        canvas: &Canvas,
        net: usize,
        from: &[Cell],
        most: i32,
        goal: Option<Area>,
        mut visit: impl FnMut(Arrival) -> bool,
    ) {
        self.clear(canvas);
        self.goal = goal;
        self.open.resize(most as usize + 1, Vec::new());
        for &cell in from {
            let index = canvas.index(cell);
            self.own[index] = true;
            self.touched.push(index as u32 * 4);
        }
        for &cell in from {
            for way in Way::ALL.into_iter().filter(|&way| canvas.may_leave(cell, way)) {
                let start = self.state(cell, way);
                self.costs[start as usize] = 0;
                self.before[start as usize] = start;
                self.touched.push(start);
                let branch = if canvas.pin(cell).is_some() { 0 } else { BRANCH };
                self.step(canvas, net, start, way, branch);
            }
        }
        for least in 0..=most {
            let mut n = 0;
            while let Some(&state) = self.open[least as usize].get(n) {
                n += 1;
                let (cell, way) = self.cell(state);
                let cost = self.costs[state as usize];
                // Another way was cheaper, and it has gone on from there already.
                if cost + self.left(cell) != least {
                    continue;
                }
                let is_end = canvas.pin(cell).is_some() || canvas.has(cell, net);
                let arrival = Arrival {
                    cell,
                    way,
                    cost,
                    is_end,
                };
                if !visit(arrival) {
                    return;
                }
                if !is_end {
                    self.spread(canvas, net, state, cost);
                }
            }
        }
    }

    /// How far it is to the goal at least.
    fn left(&self, cell: Cell) -> i32 {
        self.goal.map_or(0, |goal| goal.gap(&Area { min: cell, max: cell }))
    }

    fn spread(&mut self, canvas: &Canvas, net: usize, state: u32, cost: i32) {
        let (cell, way) = self.cell(state);
        // On another wire there is only straight on.
        let crosses = canvas.count(cell) > 0;
        for next in Way::ALL.into_iter().filter(|&next| next != way.back()) {
            if next == way {
                self.step(canvas, net, state, next, cost);
            } else if !crosses {
                self.step(canvas, net, state, next, cost + BEND);
            }
        }
    }

    /// Goes one step on, if there is a way.
    fn step(&mut self, canvas: &Canvas, net: usize, from: u32, way: Way, cost: i32) {
        let cell = self.cell(from).0;
        let next = cell.step(way, 1);
        if !canvas.is_inside(next) || canvas.wire(cell, way).is_some() || self.own[canvas.index(next)] {
            return;
        }
        let Some(extra) = entry(canvas, net, next, way) else {
            return;
        };
        let cost = cost + 1 + extra;
        let state = self.state(next, way);
        let least = (cost + self.left(next)) as usize;
        if cost < self.costs[state as usize] && least < self.open.len() {
            self.costs[state as usize] = cost;
            self.before[state as usize] = from;
            self.touched.push(state);
            self.open[least].push(state);
        }
    }

    /// What it costs to arrive somewhere, once it has spread.
    pub fn cost(&self, cell: Cell, way: Way) -> Option<i32> {
        if cell.x < 0 || cell.y < 0 || cell.x >= self.size.x || cell.y >= self.size.y {
            return None;
        }
        Some(self.costs[self.state(cell, way) as usize]).filter(|&cost| cost < FAR)
    }

    /// The corners of the way to an arrival, from its beginning.
    pub fn path(&self, to: &Arrival) -> Vec<Cell> {
        let mut state = self.state(to.cell, to.way);
        let mut path = vec![to.cell];
        let mut way = to.way;
        loop {
            let before = self.before[state as usize];
            if before == state {
                break;
            }
            let (cell, turned) = self.cell(before);
            // The state before the first step already points along it.
            if turned != way {
                path.push(cell);
                way = turned;
            }
            state = before;
        }
        let first = self.cell(state).0;
        if path.last() != Some(&first) {
            path.push(first);
        }
        path.reverse();
        path
    }
}

/// What it costs more to come to a place, or `None` if no wire of this net may.
fn entry(canvas: &Canvas, net: usize, to: Cell, way: Way) -> Option<i32> {
    if canvas.is_covered(to) {
        let is_own = canvas.pin(to).is_some_and(|(pin, out)| pin == net && out == way.back());
        return is_own.then_some(0);
    }
    let count = canvas.count(to);
    if count == 0 {
        let held = if canvas.is_held(to, net) { HELD } else { 0 };
        return Some(canvas.beside(to, way, net) * BESIDE + held);
    }
    if canvas.has(to, net) {
        return (count < 3).then_some(BRANCH);
    }
    let (one, other) = if way.is_level() {
        (Way::Up, Way::Down)
    } else {
        (Way::Left, Way::Right)
    };
    let across = canvas.wire(to, one);
    let is_straight = count == 2 && across.is_some() && across == canvas.wire(to, other);
    is_straight.then_some(CROSSING)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn way_between(canvas: &Canvas, from: Cell) -> Option<(Vec<Cell>, i32)> {
        let mut flood = Flood::default();
        let mut end = None;
        flood.run(canvas, 0, &[from], 60, None, |arrival| {
            end = arrival.is_end.then_some(arrival);
            end.is_none()
        });
        end.map(|end| (flood.path(&end), end.cost))
    }

    fn two_pins(to: Cell, way: Way) -> Canvas {
        let mut canvas = Canvas::new(Cell::new(40, 40));
        canvas.put_pin(Cell::new(10, 10), Way::Right, Some(0));
        canvas.put_pin(to, way, Some(0));
        canvas
    }

    #[test]
    fn a_wire_goes_around_a_body_with_few_bends() {
        let mut canvas = two_pins(Cell::new(20, 10), Way::Left);
        let straight = way_between(&canvas, Cell::new(10, 10)).unwrap();
        assert_eq!(straight, (vec![Cell::new(10, 10), Cell::new(20, 10)], 10));
        canvas.cover(Area {
            min: Cell::new(14, 9),
            max: Cell::new(16, 14),
        });
        let (path, cost) = way_between(&canvas, Cell::new(10, 10)).unwrap();
        assert_eq!((path.len(), cost), (6, 10 + 2 * 2 + 4 * BEND));
    }

    #[test]
    fn wires_cross_straight_and_never_run_into_a_corner() {
        let mut canvas = two_pins(Cell::new(20, 10), Way::Left);
        canvas.draw(&[Cell::new(15, 2), Cell::new(15, 37)], 1);
        assert_eq!(way_between(&canvas, Cell::new(10, 10)).unwrap().1, 10 + CROSSING);
        // Where the other wire turns, nothing may cross it.
        let mut canvas = two_pins(Cell::new(20, 10), Way::Left);
        canvas.draw(
            &[
                Cell::new(15, 2),
                Cell::new(15, 10),
                Cell::new(18, 10),
                Cell::new(18, 37),
            ],
            1,
        );
        let (path, _) = way_between(&canvas, Cell::new(10, 10)).unwrap();
        assert!(path.len() > 2);
    }

    #[test]
    fn it_branches_off_a_wire_but_not_where_three_meet() {
        let mut canvas = two_pins(Cell::new(30, 30), Way::Left);
        canvas.draw(&[Cell::new(10, 10), Cell::new(20, 10), Cell::new(20, 12)], 0);
        canvas.draw(&[Cell::new(20, 10), Cell::new(22, 10)], 0);
        assert!(!canvas.may_leave(Cell::new(20, 10), Way::Up));
        assert!(canvas.may_leave(Cell::new(22, 10), Way::Right));
        assert!(
            !canvas.may_leave(Cell::new(10, 10), Way::Right),
            "the pin has its wire already"
        );
    }
}
