//! What is drawn over the board while an outline is drawn: its pieces so far, the way to the pointer, and the line
//! that would close it.

use ecad_edit::outline::Leg;
use ecad_model::{Point, Rect};
use ecad_render::{Mark, Tone};
use gpui::App;

use crate::workspace::Workspace;

impl Workspace {
    pub(crate) fn outline_marks(&self, cx: &App) -> Vec<Mark> {
        if !self.draws_outline() {
            return self.grip_marks(cx);
        }
        let Some(at) = self.pointer_on_board().map(|at| self.outline_landing(at, cx)) else {
            return vec![];
        };
        if let Some(first) = self.outlines.corner {
            return boxed(first, at);
        }
        let Some(drawing) = &self.outlines.drawing else {
            return vec![Mark::Dot(at, Tone::Gold)];
        };
        let legs = drawing
            .legs()
            .iter()
            .chain(&drawing.to(at))
            .copied()
            .collect::<Vec<_>>();
        let mut marks: Vec<Mark> = legs
            .iter()
            .flat_map(Leg::pieces)
            .map(|(a, b)| Mark::Line(a, b, Tone::Gold))
            .collect();
        if at == drawing.start() && drawing.closes_at(at) {
            let radius = self.pixels_on_board(7., cx) as i64;
            marks.push(Mark::Ring(at, radius, Tone::Gold));
        } else if at != drawing.start() {
            marks.push(Mark::Line(at, drawing.start(), Tone::Ink));
        }
        marks.push(Mark::Dot(at, Tone::Gold));
        marks
    }

    /// How far a number of pixels reaches on the board, whatever the zoom.
    pub(super) fn pixels_on_board(&self, pixels: f64, cx: &App) -> f64 {
        let eye = &self.board_canvas.read(cx).drawer().eye;
        eye.place([pixels, 0.]).distance(eye.place([0., 0.]))
    }
}

/// The four sides of a box between two corners.
fn boxed(a: Point, b: Point) -> Vec<Mark> {
    let r = Rect::around([a, b]);
    let corners = [r.min, Point::new(r.max.x, r.min.y), r.max, Point::new(r.min.x, r.max.y)];
    let mut marks: Vec<Mark> = (0..4)
        .map(|i| Mark::Line(corners[i], corners[(i + 1) % 4], Tone::Gold))
        .collect();
    marks.push(Mark::Dot(b, Tone::Gold));
    marks
}
