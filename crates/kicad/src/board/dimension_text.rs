//! Where the text of a dimension is, so that its lines stop there.
//!
//! Ported from `segPolyIntersection`, `segCircleIntersection` and `CollectKnockedOutSegments` in KiCad's
//! `pcbnew/pcb_dimension.cpp`.
//! Copyright (C) 2011 Wayne Stambaugh. Copyright (C) 2020 CERN.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Nm, Point, Rect, Text};

use super::dimensions::Line;

/// What lines keep out of.
pub(super) struct TextFrame {
    pub centre: Point,
    pub outline: Outline,
}

pub(super) enum Outline {
    /// As its corners lie before it is turned, round its centre.
    Box {
        corners: Rect,
        angle: f64,
    },
    Circle {
        radius: f64,
    },
}

impl TextFrame {
    /// The box round a text, with this much more above and below it.
    pub fn around(text: &Text, more: Nm) -> Self {
        let bounds = ecad_text::bounds(&ecad_text::unescape(&text.text), &text.style);
        let Rect { min, max } = bounds;
        let middle = Point::new((min.x + max.x) / 2, (min.y + max.y) / 2);
        let half = Point::new((max.x - min.x + text.style.size.0) / 2, (max.y - min.y) / 2 + more);
        let corners = Rect { min: -half, max: half };
        Self {
            centre: text.at + middle,
            outline: Outline::Box {
                corners,
                angle: text.angle,
            },
        }
    }

    /// The circle that is drawn round the text instead.
    pub fn rounded(self, pen: Nm) -> Self {
        let Outline::Box { corners, .. } = self.outline else {
            return self;
        };
        let outline = Outline::Circle {
            radius: (corners.max.x - corners.min.x - pen) as f64 / 2.0,
        };
        Self { outline, ..self }
    }

    /// The corners of the box where they are on the board. None for a circle.
    pub fn corners(&self) -> Vec<Point> {
        let Outline::Box { corners: r, angle } = &self.outline else {
            return Vec::new();
        };
        let all = [r.min, Point::new(r.max.x, r.min.y), r.max, Point::new(r.min.x, r.max.y)];
        all.map(|p| p.rotated(*angle) + self.centre).to_vec()
    }

    /// What is left of a line outside.
    pub fn outside(&self, line: Line) -> Vec<Line> {
        let Some((from, to)) = self.within(line) else {
            return vec![line];
        };
        let before = (from > 0.0).then(|| (line.0, along(line, from)));
        let after = (to < 1.0).then(|| (along(line, to), line.1));
        before.into_iter().chain(after).collect()
    }

    /// Where a line from outside gets to. `None` when it starts inside.
    pub fn reached(&self, line: Line) -> Option<Point> {
        match self.within(line) {
            None => Some(line.1),
            Some((from, _)) => (from > 0.0).then(|| along(line, from)),
        }
    }

    /// The part of a line that is inside, as shares of its length.
    fn within(&self, (start, end): Line) -> Option<(f64, f64)> {
        let (from, to) = match &self.outline {
            Outline::Box { corners, angle } => {
                let own = |p: Point| (p - self.centre).rotated(-angle);
                within_box(own(start), own(end), corners)
            }
            Outline::Circle { radius } => within_circle(start - self.centre, end - start, *radius),
        }?;
        let (from, to) = (from.max(0.0), to.min(1.0));
        (from < to).then_some((from, to))
    }
}

fn along((start, end): Line, share: f64) -> Point {
    let step = |from: Nm, to: Nm| from + ((to - from) as f64 * share).round() as Nm;
    Point::new(step(start.x, end.x), step(start.y, end.y))
}

fn within_box(start: Point, end: Point, r: &Rect) -> Option<(f64, f64)> {
    let mut inside = (f64::MIN, f64::MAX);
    for (from, to, least, most) in [(start.x, end.x, r.min.x, r.max.x), (start.y, end.y, r.min.y, r.max.y)] {
        if from == to {
            if from < least || from > most {
                return None;
            }
            continue;
        }
        let share = |at: Nm| (at - from) as f64 / (to - from) as f64;
        let (a, b) = (share(least), share(most));
        inside = (inside.0.max(a.min(b)), inside.1.min(a.max(b)));
    }
    Some(inside)
}

/// The circle is round the origin.
fn within_circle(start: Point, way: Point, radius: f64) -> Option<(f64, f64)> {
    let dot = |a: Point, b: Point| a.x as f64 * b.x as f64 + a.y as f64 * b.y as f64;
    let (square, half) = (dot(way, way), dot(start, way));
    let under_root = half * half - square * (dot(start, start) - radius * radius);
    if square == 0.0 || under_root <= 0.0 {
        return None;
    }
    let root = under_root.sqrt();
    Some(((-half - root) / square, (-half + root) / square))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(angle: f64) -> TextFrame {
        let half = Point::new(10, 4);
        TextFrame {
            centre: Point::new(100, 0),
            outline: Outline::Box {
                corners: Rect { min: -half, max: half },
                angle,
            },
        }
    }

    #[test]
    fn lines_stop_at_the_box() {
        let p = Point::new;
        let line = (p(0, 0), p(200, 0));
        assert_eq!(frame(0.0).outside(line), [(p(0, 0), p(90, 0)), (p(110, 0), p(200, 0))]);
        assert_eq!(frame(90.0).outside(line), [(p(0, 0), p(96, 0)), (p(104, 0), p(200, 0))]);
        let past = (p(0, 5), p(200, 5));
        assert_eq!(frame(0.0).outside(past), [past]);
        // From inside only the way out is left, and all of what stays inside is gone.
        assert_eq!(frame(0.0).outside((p(95, 0), p(200, 0))), [(p(110, 0), p(200, 0))]);
        assert_eq!(frame(0.0).outside((p(95, 0), p(98, 1))), []);
        assert_eq!(frame(0.0).reached((p(95, 0), p(200, 0))), None);
        assert_eq!(frame(0.0).reached((p(0, 0), p(80, 0))), Some(p(80, 0)));
    }

    #[test]
    fn lines_stop_at_the_circle() {
        let p = Point::new;
        let round = frame(0.0).rounded(2);
        assert_eq!(
            round.outside((p(0, 0), p(200, 0))),
            [(p(0, 0), p(91, 0)), (p(109, 0), p(200, 0))]
        );
        assert_eq!(round.reached((p(100, 50), p(100, 0))), Some(p(100, 9)));
        assert_eq!(round.outside((p(0, 9), p(200, 9))).len(), 1);
    }
}
