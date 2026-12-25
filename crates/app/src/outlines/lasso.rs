//! Selecting by a free shape: a drag with Option held that starts on nothing draws it round things, as KiCad 10's lasso and Altium's lasso
//! select do, beside the box that a plain drag draws.

use ecad_edit::body;
use ecad_model::{Point, Rect};
use ecad_render::{Mark, Tone};
use gpui::Context;

use super::Outlines;
use crate::{
    drawings::DrawingId,
    workspace::{Selection, Workspace},
};

/// How far the pointer goes before the lasso gets another corner, in nanometres on the board.
const STEP: i64 = 50_000;

impl Outlines {
    /// Whether a lasso is being drawn.
    pub(crate) fn is_lassoing(&self) -> bool {
        !self.lasso.is_empty()
    }
}

impl Workspace {
    /// Begins a lasso, or takes the one being drawn on to a place. True while there is one.
    pub(crate) fn lasso_dragged(
        &mut self,
        begins: bool,
        start: Option<Point>,
        at: Point,
        cx: &mut Context<Self>,
    ) -> bool {
        if begins && self.tool == "select" && !self.is_held() {
            self.outlines.lasso = start.into_iter().collect();
        }
        let lasso = &mut self.outlines.lasso;
        if lasso.is_empty() {
            return false;
        }
        if lasso.last().is_none_or(|last| last.distance(at) >= STEP as f64) {
            lasso.push(at);
        }
        cx.notify();
        true
    }

    /// Selects what the lasso goes round. False when there was none.
    pub(crate) fn lasso_released(&mut self, add: bool, cx: &mut Context<Self>) -> bool {
        let lasso = std::mem::take(&mut self.outlines.lasso);
        if lasso.len() < 3 {
            return !lasso.is_empty();
        }
        let area = Rect::around(lasso.iter().copied());
        let board = &self.design.board;
        // shortcut: a thing is inside when the box round it is, so one in a narrow bay of the lasso may be left out;
        // test its outline instead once someone needs that.
        let inside = |item: &ecad_edit::Item| {
            let r = body(board, *item);
            let corners = [r.min, Point::new(r.max.x, r.min.y), r.max, Point::new(r.min.x, r.max.y)];
            corners.iter().all(|&c| is_inside(&lasso, c))
        };
        let found = self.board_box(area, false, cx).things().into_iter().filter(inside);
        let found = Selection::of(found.collect::<Vec<_>>());
        self.select_found(DrawingId::Board, found, lasso[0], add, cx);
        true
    }

    /// The lasso so far, closed back to where it began.
    pub(super) fn lasso_marks(&self) -> Vec<Mark> {
        let lasso = &self.outlines.lasso;
        let n = lasso.len();
        if n < 2 {
            return vec![];
        }
        (0..n)
            .map(|i| Mark::Line(lasso[i], lasso[(i + 1) % n], Tone::Ink))
            .collect()
    }
}

/// Whether a place is inside a closed outline, by how often a ray from it crosses the edges.
fn is_inside(outline: &[Point], at: Point) -> bool {
    let mut inside = false;
    for i in 0..outline.len() {
        let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
        if (a.y > at.y) != (b.y > at.y) {
            let x = a.x as f64 + (at.y - a.y) as f64 * (b.x - a.x) as f64 / (b.y - a.y) as f64;
            inside ^= (at.x as f64) < x;
        }
    }
    inside
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_inside_a_bent_outline_or_not() {
        let p = |x, y| Point::new(x, y);
        // An L, so the corner of its bay is outside.
        let outline = [p(0, 0), p(10, 0), p(10, 4), p(4, 4), p(4, 10), p(0, 10)];
        assert!(is_inside(&outline, p(2, 2)));
        assert!(is_inside(&outline, p(2, 8)));
        assert!(!is_inside(&outline, p(8, 8)));
        assert!(!is_inside(&outline, p(20, 2)));
    }
}
