//! What the user chooses for a panel, and where everything in it goes: the copies of the board in rows and columns,
//! and the rails above and below them.

use ecad_model::{Nm, Point, Rect, mm};

/// How a panel is made. [`Layout::default`] gives what most board makers take.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub rows: u32,
    pub columns: u32,
    /// Between the copies, and between them and the rails, where they are held by tabs. V-scored copies touch.
    pub spacing: Nm,
    /// How wide the rails above and below the copies are. None at zero.
    pub rail: Nm,
    /// Three fiducials on the rails, for the placing machine.
    pub fiducials: bool,
    /// A tooling hole in each corner of the rails.
    pub tooling_holes: bool,
    pub joins: Joins,
}

/// How the copies are held in the panel and broken out of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Joins {
    /// Straight grooves on both faces between copies that touch. For boards with straight edges.
    VScore,
    /// Tabs across the gaps, with rows of small holes where they meet a copy.
    #[default]
    MouseBites,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            rows: 2,
            columns: 2,
            spacing: mm(2.0),
            rail: mm(5.0),
            fiducials: true,
            tooling_holes: true,
            joins: Joins::MouseBites,
        }
    }
}

/// Where the copies and rails are, worked out from the board's box.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Grid {
    /// The box around the board's outline.
    pub board: Rect,
    /// From one copy to the next across and down.
    pub pitch: Point,
    pub rows: u32,
    pub columns: u32,
    /// Between copies, and between them and the rails.
    pub gap: Nm,
    pub rail: Nm,
}

impl Grid {
    pub fn new(layout: &Layout, board: Rect) -> Self {
        let gap = match layout.joins {
            Joins::VScore => 0,
            Joins::MouseBites => layout.spacing.max(0),
        };
        let size = board.max - board.min;
        Self {
            board,
            pitch: Point::new(size.x + gap, size.y + gap),
            rows: layout.rows.max(1),
            columns: layout.columns.max(1),
            gap,
            rail: layout.rail.max(0),
        }
    }

    /// How far each copy is moved from the board, row by row. The first stays where the board is.
    pub fn offsets(&self) -> Vec<Point> {
        let one = |row: u32, column: u32| Point::new(self.pitch.x * column as Nm, self.pitch.y * row as Nm);
        (0..self.rows)
            .flat_map(|r| (0..self.columns).map(move |c| one(r, c)))
            .collect()
    }

    /// The box around all copies.
    pub fn copies(&self) -> Rect {
        let last = Point::new(
            self.pitch.x * (self.columns - 1) as Nm,
            self.pitch.y * (self.rows - 1) as Nm,
        );
        Rect {
            min: self.board.min,
            max: self.board.max + last,
        }
    }

    /// The rail above the copies and the one below, if there are rails.
    pub fn rails(&self) -> Option<[Rect; 2]> {
        if self.rail == 0 {
            return None;
        }
        let all = self.copies();
        let above = Rect {
            min: Point::new(all.min.x, all.min.y - self.gap - self.rail),
            max: Point::new(all.max.x, all.min.y - self.gap),
        };
        let below = Rect {
            min: Point::new(all.min.x, all.max.y + self.gap),
            max: Point::new(all.max.x, all.max.y + self.gap + self.rail),
        };
        Some([above, below])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_and_rails_are_spaced_by_the_gap() {
        let board = Rect {
            min: Point::mm(100.0, 50.0),
            max: Point::mm(120.0, 60.0),
        };
        let layout = Layout {
            rows: 2,
            columns: 3,
            ..Layout::default()
        };
        let grid = Grid::new(&layout, board);
        let offsets = grid.offsets();
        assert_eq!(offsets.len(), 6);
        assert_eq!(offsets[5], Point::mm(44.0, 12.0));
        assert_eq!(grid.copies().max, Point::mm(164.0, 72.0));
        let [above, below] = grid.rails().unwrap();
        assert_eq!((above.min.y, above.max.y), (mm(43.0), mm(48.0)));
        assert_eq!((below.min.y, below.max.y), (mm(74.0), mm(79.0)));
        let scored = Grid::new(
            &Layout {
                joins: Joins::VScore,
                ..layout
            },
            board,
        );
        assert_eq!(scored.pitch, Point::mm(20.0, 10.0));
        assert_eq!(scored.rails().unwrap()[0].max.y, mm(50.0));
    }
}
