//! The part being fanned out, in its own coordinates: where its middle is, whether its pads stand in a grid as a
//! BGA's do, how far apart they are, and which side of it a place is nearest to.

use ecad_model::{Footprint, Nm, Pad, PadKind, Point, Rect};

/// The pads of a part as a field, in the part's own coordinates.
pub(super) struct Field {
    /// Round the middles of all pads with copper.
    pub bounds: Rect,
    /// The least distance between the middles of two pads. `None` with fewer than two.
    pub pitch: Option<Nm>,
    /// Whether pads stand inside the field as well as round its edge, as in a BGA.
    pub is_grid: bool,
}

/// How many pads have to stand inside the field to make it a grid. One alone may be the pad under a QFN.
const INNER_FOR_A_GRID: usize = 4;

impl Field {
    pub fn of(footprint: &Footprint) -> Self {
        let places: Vec<Point> = footprint.pads.iter().filter(|p| has_copper(p)).map(|p| p.at).collect();
        let bounds = Rect::around(places.iter().copied());
        let pitch = least_apart(&places);
        let slack = pitch.unwrap_or(0) / 4;
        let is_inside = |p: &&Point| {
            p.x > bounds.min.x + slack
                && p.x < bounds.max.x - slack
                && p.y > bounds.min.y + slack
                && p.y < bounds.max.y - slack
        };
        Self {
            bounds,
            pitch,
            is_grid: places.iter().filter(is_inside).count() >= INNER_FOR_A_GRID,
        }
    }

    pub fn middle(&self) -> Point {
        Point::new(
            (self.bounds.min.x + self.bounds.max.x) / 2,
            (self.bounds.min.y + self.bounds.max.y) / 2,
        )
    }

    /// The signs of the quarter of the field a place is in, from its middle. A place on a middle line counts as
    /// on the side of larger numbers.
    pub fn quarter(&self, at: Point) -> (Nm, Nm) {
        let middle = self.middle();
        let sign = |d: Nm| if d < 0 { -1 } else { 1 };
        (sign(at.x - middle.x), sign(at.y - middle.y))
    }

    /// The way out of the field from a place across its nearest side, as a unit step along one axis.
    pub fn nearest_side(&self, at: Point) -> (Nm, Nm) {
        let sides = [
            (at.x - self.bounds.min.x, (-1, 0)),
            (self.bounds.max.x - at.x, (1, 0)),
            (at.y - self.bounds.min.y, (0, -1)),
            (self.bounds.max.y - at.y, (0, 1)),
        ];
        sides
            .into_iter()
            .min_by_key(|side| side.0)
            .map_or((1, 0), |side| side.1)
    }

    /// How far a place is from the nearest side of the field.
    pub fn depth(&self, at: Point) -> Nm {
        let x = (at.x - self.bounds.min.x).min(self.bounds.max.x - at.x);
        let y = (at.y - self.bounds.min.y).min(self.bounds.max.y - at.y);
        x.min(y).max(0)
    }
}

pub(super) fn has_copper(pad: &Pad) -> bool {
    !matches!(pad.kind, PadKind::Unplated) && pad.size.0 > 0 && pad.size.1 > 0
}

fn least_apart(places: &[Point]) -> Option<Nm> {
    let mut least: Option<f64> = None;
    for (n, a) in places.iter().enumerate() {
        for b in &places[n + 1..] {
            let apart = a.distance(*b);
            if apart > 0.0 && least.is_none_or(|least| apart < least) {
                least = Some(apart);
            }
        }
    }
    least.map(|least| least.round() as Nm)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_model::mm;

    fn pads(places: &[(f64, f64)]) -> Footprint {
        let pad = |&(x, y): &(f64, f64)| Pad {
            at: Point::mm(x, y),
            size: (mm(0.4), mm(0.4)),
            ..Pad::default()
        };
        Footprint {
            pads: places.iter().map(pad).collect(),
            ..Footprint::default()
        }
    }

    #[test]
    fn a_ball_grid_is_a_grid_and_a_row_is_not() {
        let mut grid = Vec::new();
        for i in 0..4 {
            for j in 0..4 {
                grid.push((i as f64 * 0.8, j as f64 * 0.8));
            }
        }
        let field = Field::of(&pads(&grid));
        assert!(field.is_grid);
        assert_eq!(field.pitch, Some(mm(0.8)));
        let row = Field::of(&pads(&[(0.0, 0.0), (1.27, 0.0), (2.54, 0.0), (0.0, 5.0), (1.27, 5.0)]));
        assert!(!row.is_grid);
        assert_eq!(row.pitch, Some(mm(1.27)));
    }

    #[test]
    fn quarters_and_sides_are_seen_from_the_middle() {
        let field = Field::of(&pads(&[(0.0, 0.0), (4.0, 0.0), (0.0, 2.0), (4.0, 2.0)]));
        assert_eq!(field.quarter(Point::mm(0.0, 0.0)), (-1, -1));
        assert_eq!(field.quarter(Point::mm(2.0, 1.0)), (1, 1));
        assert_eq!(field.nearest_side(Point::mm(3.8, 1.0)), (1, 0));
        assert_eq!(field.nearest_side(Point::mm(2.0, 0.2)), (0, -1));
        assert_eq!(field.depth(Point::mm(2.0, 0.5)), mm(0.5));
    }
}
