//! Where a place on the parts is now.

use ecad_model::{Placement, Point};

/// How parts have moved: by where one of them was and is.
pub(super) struct Frame {
    from: Placement,
    to: Placement,
    /// They are on the other side of the board.
    pub is_over: bool,
}

impl Frame {
    pub fn new(from: Placement, to: Placement, is_over: bool) -> Self {
        Self { from, to, is_over }
    }

    /// Whether they are where they were.
    pub fn is_still(&self) -> bool {
        !self.is_over && self.from == self.to
    }

    /// Where a place on them is now.
    pub fn there(&self, p: Point) -> Point {
        self.carry(p, &self.from, &self.to)
    }

    /// Where a place on them was.
    pub fn back(&self, p: Point) -> Point {
        self.carry(p, &self.to, &self.from)
    }

    fn carry(&self, p: Point, from: &Placement, to: &Placement) -> Point {
        let off = p - from.at;
        if self.is_over {
            // A part is turned over its level line, as KiCad does it.
            let own = off.rotated(-from.angle);
            return to.apply(Point::new(own.x, -own.y));
        }
        off.rotated(to.angle - from.angle) + to.at
    }
}
