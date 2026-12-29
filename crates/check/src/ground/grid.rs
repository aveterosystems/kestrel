//! The board as squares, and painting copper on them.

use std::ops::Range;

use ecad_model::{Nm, Point, Rect};
use ecad_rules::shape::{Core, Part, Side};

/// The side of a square. Areas are rarely filled with necks or gaps under 0.2 mm, so this keeps both.
///
/// shortcut: copper and gaps narrower than this can be lost, use smaller squares for boards with finer copper.
const FINEST: Nm = 100_000;
/// Squares get larger on boards over 200 cm², so that there are never more than this on a layer.
const MOST: Nm = 2_000_000;

pub(super) struct Grid {
    corner: Point,
    pub step: Nm,
    pub columns: usize,
    pub rows: usize,
}

impl Grid {
    /// Squares over a place, with room for a way round it.
    pub fn over(place: Rect) -> Self {
        let mut step = FINEST;
        let count = |step: Nm| (place.max - place.min).x / step * ((place.max - place.min).y / step);
        while count(step) > MOST {
            step += FINEST / 10;
        }
        let place = place.grown(2 * step);
        let size = place.max - place.min;
        Self {
            corner: place.min,
            step,
            columns: (size.x / step + 1) as usize,
            rows: (size.y / step + 1) as usize,
        }
    }

    pub fn len(&self) -> usize {
        self.columns * self.rows
    }

    /// The square that a place is in.
    pub fn square(&self, at: Point) -> Option<usize> {
        let (column, row) = ((at.x - self.corner.x) / self.step, (at.y - self.corner.y) / self.step);
        let is_on = at.x >= self.corner.x && at.y >= self.corner.y;
        let is_on = is_on && column < self.columns as Nm && row < self.rows as Nm;
        is_on.then(|| row as usize * self.columns + column as usize)
    }

    /// The middle of a square.
    pub fn middle(&self, square: usize) -> Point {
        let (column, row) = (square % self.columns, square / self.columns);
        self.corner + Point::new(along(column, self.step), along(row, self.step))
    }

    /// Marks the squares whose middle is on some copper.
    pub fn paint(&self, part: &Part, on: &mut [bool]) {
        // A track thinner than a square still joins its ends.
        let radius = part.radius.max(self.step as f64 * 0.75);
        match &part.core {
            Core::Point(at) => self.paint_line((*at, *at), radius, on),
            Core::Line(a, b) => self.paint_line((*a, *b), radius, on),
            Core::Arc(arc, _) => {
                let points = arc.flatten(self.step / 10);
                points
                    .windows(2)
                    .for_each(|w| self.paint_line((w[0], w[1]), radius, on));
            }
            Core::Area(area) => {
                self.paint_inside(area.sides(), on);
                if part.radius > 0.0 {
                    area.sides()
                        .iter()
                        .for_each(|&side| self.paint_line(side, part.radius, on));
                }
            }
        }
    }

    /// Marks the squares whose middle is inside closed outlines.
    pub fn paint_inside(&self, sides: &[Side], on: &mut [bool]) {
        let mut crossed: Vec<Vec<f64>> = vec![Vec::new(); self.rows];
        for (a, b) in sides {
            let (a, b) = if a.y <= b.y { (*a, *b) } else { (*b, *a) };
            for row in self.rows_between(a.y as f64, b.y as f64) {
                let y = self.middle(row * self.columns).y;
                // The upper end counts and the lower one doesn't, so that a corner is met once.
                if a.y < y && y <= b.y {
                    let share = (y - a.y) as f64 / (b.y - a.y) as f64;
                    crossed[row].push(a.x as f64 + (b.x - a.x) as f64 * share);
                }
            }
        }
        for (row, mut places) in crossed.into_iter().enumerate() {
            places.sort_by(f64::total_cmp);
            for pair in places.as_chunks::<2>().0 {
                on[self.within(row, pair[0], pair[1])].fill(true);
            }
        }
    }

    /// A line with a round brush. It is convex, so each row has one run of it.
    fn paint_line(&self, (a, b): Side, radius: f64, on: &mut [bool]) {
        let (ax, ay, bx, by) = (a.x as f64, a.y as f64, b.x as f64, b.y as f64);
        let long = a.distance(b).max(1.0);
        let (nx, ny) = ((ay - by) / long * radius, (bx - ax) / long * radius);
        let sides = [
            (ax + nx, ay + ny, bx + nx, by + ny),
            (ax - nx, ay - ny, bx - nx, by - ny),
        ];
        for row in self.rows_between(ay.min(by) - radius, ay.max(by) + radius) {
            let y = self.middle(row * self.columns).y as f64;
            let (mut from, mut to) = (f64::MAX, f64::MIN);
            for (x, off) in [(ax, y - ay), (bx, y - by)] {
                if off.abs() <= radius {
                    let half = (radius * radius - off * off).sqrt();
                    (from, to) = (from.min(x - half), to.max(x + half));
                }
            }
            for (x0, y0, x1, y1) in sides {
                if (y0 - y) * (y1 - y) < 0.0 {
                    let x = x0 + (x1 - x0) * (y - y0) / (y1 - y0);
                    (from, to) = (from.min(x), to.max(x));
                }
            }
            on[self.within(row, from, to)].fill(true);
        }
    }

    /// The rows that a stretch from top to bottom may touch.
    fn rows_between(&self, top: f64, bottom: f64) -> Range<usize> {
        let row = |y: f64| ((y - self.corner.y as f64) / self.step as f64).clamp(0.0, self.rows as f64);
        row(top) as usize..(row(bottom).ceil() as usize).min(self.rows)
    }

    /// The squares of a row with their middles between two places.
    fn within(&self, row: usize, from: f64, to: f64) -> Range<usize> {
        let column = |x: f64| ((x - self.corner.x as f64) / self.step as f64 - 0.5).clamp(-1.0, self.columns as f64);
        let (from, to) = (column(from).ceil().max(0.0) as usize, column(to).floor() + 1.0);
        let start = row * self.columns;
        let to = (to.max(0.0) as usize).min(self.columns);
        start + from.min(to)..start + to
    }
}

fn along(count: usize, step: Nm) -> Nm {
    count as Nm * step + step / 2
}
