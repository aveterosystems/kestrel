//! Lines, arcs, circles, boxes and outlines drawn by clicks on any layer, as KiCad's drawing tools make them
//! (`pcbnew/tools/drawing_tool.cpp`). The same clicks make the drawings of a footprint.

use ecad_model::{Arc3, Point, ShapeKind};

use super::drawing::{Drawing, Leg};

/// What a drawing tool makes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShapeTool {
    /// Lines one after another, each its own drawing, until the tool lets go.
    #[default]
    Line,
    /// Through its start, a point on it, and its end.
    Arc,
    /// Its centre, then a point on it.
    Circle,
    /// Two opposite corners.
    Rectangle,
    /// Corners round a closed outline.
    Polygon,
}

impl ShapeTool {
    pub const ALL: [Self; 5] = [Self::Line, Self::Arc, Self::Circle, Self::Rectangle, Self::Polygon];

    /// How many clicks make one, or `None` when it is clicked corner by corner as a [`Drawing`].
    pub fn clicks(self) -> Option<usize> {
        match self {
            Self::Arc => Some(3),
            Self::Circle | Self::Rectangle => Some(2),
            Self::Line | Self::Polygon => None,
        }
    }

    /// The shape of the clicks so far and the pointer, or why there is none. `points` holds every click and then
    /// the pointer, so it is as long as [`Self::clicks`] once the shape can be made.
    pub fn shape(self, points: &[Point]) -> Result<ShapeKind, &'static str> {
        match (self, points) {
            (Self::Circle, &[centre, edge]) => {
                let radius = centre.distance(edge).round() as i64;
                if radius == 0 {
                    return Err("A circle needs a size above zero.");
                }
                Ok(ShapeKind::Circle { centre, radius })
            }
            (Self::Rectangle, &[a, b]) if a.x == b.x || a.y == b.y => {
                Err("A rectangle needs two corners that are apart both ways.")
            }
            (Self::Rectangle, &[a, b]) => Ok(ShapeKind::Rect { a, b, radius: 0 }),
            (Self::Arc, &[start, mid, end]) => {
                let arc = Arc3 { start, mid, end };
                match arc.sweep() {
                    Some(_) if start != end => Ok(ShapeKind::Arc(arc)),
                    _ => Err("An arc needs three points that are not on one line."),
                }
            }
            _ => Err("Click more points."),
        }
    }

    /// The drawings of a polyline or outline clicked corner by corner: a line or arc for each piece, or one closed
    /// outline.
    pub fn shapes_of(self, drawing: &Drawing) -> Result<Vec<ShapeKind>, &'static str> {
        if self == Self::Polygon {
            return Ok(vec![ShapeKind::Polygon(vec![drawing.ring()?])]);
        }
        if drawing.legs().is_empty() {
            return Err("A line needs two points.");
        }
        Ok(drawing.legs().iter().map(leg_shape).collect())
    }
}

/// A piece of an outline as a drawing of its own.
pub fn leg_shape(leg: &Leg) -> ShapeKind {
    match *leg {
        Leg::Line(start, end) => ShapeKind::Line { start, end },
        Leg::Arc(arc) => ShapeKind::Arc(arc),
    }
}

#[cfg(test)]
mod tests {
    use super::super::Bend;
    use super::*;

    const fn p(x: i64, y: i64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn a_circle_is_its_centre_and_a_point_on_it() {
        let circle = ShapeTool::Circle.shape(&[p(0, 0), p(300, 400)]);
        assert_eq!(
            circle,
            Ok(ShapeKind::Circle {
                centre: p(0, 0),
                radius: 500
            })
        );
        assert!(ShapeTool::Circle.shape(&[p(5, 5), p(5, 5)]).is_err());
    }

    #[test]
    fn a_rectangle_and_an_arc_need_room() {
        assert!(ShapeTool::Rectangle.shape(&[p(0, 0), p(0, 9)]).is_err());
        assert!(ShapeTool::Rectangle.shape(&[p(0, 0), p(4, 9)]).is_ok());
        assert!(ShapeTool::Arc.shape(&[p(0, 0), p(5, 0), p(9, 0)]).is_err());
        assert!(ShapeTool::Arc.shape(&[p(0, 0), p(5, 5), p(10, 0)]).is_ok());
        assert_eq!(ShapeTool::Arc.shape(&[p(0, 0), p(5, 5)]), Err("Click more points."));
    }

    #[test]
    fn a_polyline_is_a_line_for_each_piece_and_a_polygon_one_outline() {
        let mut drawing = Drawing::new(p(0, 0), Bend::Free);
        assert!(ShapeTool::Line.shapes_of(&drawing).is_err());
        drawing.add(p(10, 0));
        drawing.add(p(10, 10));
        let lines = ShapeTool::Line.shapes_of(&drawing).unwrap();
        assert_eq!(lines.len(), 2);
        let outline = ShapeTool::Polygon.shapes_of(&drawing).unwrap();
        assert_eq!(outline, [ShapeKind::Polygon(vec![vec![p(0, 0), p(10, 0), p(10, 10)]])]);
    }
}
