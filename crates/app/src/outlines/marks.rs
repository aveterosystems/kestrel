//! What is drawn over the board while something is drawn: its pieces so far, the way to the pointer, the line that
//! would close it, and the shape or hole that a click would make.

use ecad_edit::outline::Leg;
use ecad_model::{Arc3, Point, Rect, ShapeKind};
use ecad_render::{Mark, Tone};
use gpui::App;

use crate::{sheet_shapes::SHEET_SHAPE, workspace::Workspace};

/// How large the ring round the start is, in pixels.
const CLOSES: f64 = 7.;

impl Workspace {
    pub(crate) fn outline_marks(&self, cx: &App) -> Vec<Mark> {
        let mut marks = self.lasso_marks();
        if !self.draws_outline() {
            marks.extend(self.grip_marks(cx));
            return marks;
        }
        let Some(at) = self.pointer_on_board().map(|at| self.outline_landing(at, cx)) else {
            return marks;
        };
        marks.extend(self.marks_so_far(at, self.pixels_on_board(CLOSES, cx), cx));
        marks
    }

    /// The same over a sheet, for its lines and shapes.
    pub(crate) fn sheet_shape_marks(&self, cx: &App) -> Vec<Mark> {
        if !self.draws_sheet_shape() {
            return self.sheet_grip_marks(cx);
        }
        let at = self.pointer_on_sheet().map(|at| self.outline_landing(at, cx));
        at.map_or(vec![], |at| self.marks_so_far(at, self.on_sheet(CLOSES, cx), cx))
    }

    /// What there is so far with the pointer at a place. `closes` is how large the ring is that says a click there
    /// closes it.
    fn marks_so_far(&self, at: Point, closes: f64, cx: &App) -> Vec<Mark> {
        if self.draws_box() {
            return self.click_marks(at, cx);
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
        let mut marks = gold(legs.iter().flat_map(Leg::pieces));
        let open = self.draws_shape() && self.draws_lines();
        if at == drawing.start() && drawing.closes_at(at) {
            marks.push(Mark::Ring(at, closes as i64, Tone::Gold));
        } else if at != drawing.start() && !open {
            marks.push(Mark::Line(at, drawing.start(), Tone::Ink));
        }
        marks.push(Mark::Dot(at, Tone::Gold));
        marks
    }

    /// What a click at a place would make with a tool that makes what it makes from a fixed number of clicks.
    fn click_marks(&self, at: Point, cx: &App) -> Vec<Mark> {
        let mut points = self.outlines.points.clone();
        points.push(at);
        let mut marks = match (self.tool, &points[..]) {
            ("outline" | "partroom", &[a, b]) => gold(pieces(&ShapeKind::Rect { a, b, radius: 0 })),
            ("hole", _) => {
                let hole = self.settings.outlines.hole();
                let pad = if hole.kind == ecad_edit::HoleKind::PlatedWithRing {
                    hole.drill
                } else {
                    hole.drill / 2
                };
                vec![
                    Mark::Ring(at, hole.drill / 2, Tone::Gold),
                    Mark::Ring(at, pad, Tone::Gold),
                ]
            }
            ("gridorigin" | "drillorigin", _) => return vec![Mark::Origin(at)],
            ("dim", points) => self.dimension_marks(points, cx),
            ("shape" | SHEET_SHAPE, _) => match self.settings.outlines.shape_of(self.tool).shape(&points) {
                Ok(kind) => gold(pieces(&kind)),
                // Of an arc there is only the way to its middle so far.
                Err(_) => gold(points.windows(2).map(|p| (p[0], p[1]))),
            },
            _ => vec![],
        };
        marks.push(Mark::Dot(at, Tone::Gold));
        marks
    }

    /// How far a number of pixels reaches on the board, whatever the zoom.
    pub(crate) fn pixels_on_board(&self, pixels: f64, cx: &App) -> f64 {
        let eye = &self.board_canvas.read(cx).drawer().eye;
        eye.place([pixels, 0.]).distance(eye.place([0., 0.]))
    }
}

pub(crate) fn gold(pieces: impl IntoIterator<Item = (Point, Point)>) -> Vec<Mark> {
    pieces.into_iter().map(|(a, b)| Mark::Line(a, b, Tone::Gold)).collect()
}

/// The straight pieces a drawing is drawn by.
pub(crate) fn pieces(kind: &ShapeKind) -> Vec<(Point, Point)> {
    let ring = |corners: &[Point]| {
        (0..corners.len())
            .map(|i| (corners[i], corners[(i + 1) % corners.len()]))
            .collect()
    };
    let along = |points: Vec<Point>| points.windows(2).map(|p| (p[0], p[1])).collect();
    let step = ecad_model::MM / 200;
    match kind {
        ShapeKind::Line { start, end } => vec![(*start, *end)],
        ShapeKind::Arc(arc) => along(arc.flatten(step)),
        ShapeKind::Circle { centre, radius } => {
            let edge = *centre + Point::new(*radius, 0);
            let round = Arc3 {
                start: edge,
                mid: *centre - Point::new(*radius, 0),
                end: edge,
            };
            along(round.flatten(step))
        }
        ShapeKind::Rect { a, b, .. } => {
            let r = Rect::around([*a, *b]);
            ring(&[r.min, Point::new(r.max.x, r.min.y), r.max, Point::new(r.min.x, r.max.y)])
        }
        ShapeKind::Polygon(rings) => rings.iter().flat_map(|r| ring(r)).collect::<Vec<_>>(),
        ShapeKind::Bezier(points) => along(points.to_vec()),
    }
}
