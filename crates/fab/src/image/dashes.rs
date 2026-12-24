//! Lines made of dashes and dots.
//!
//! Lengths are from STROKE_PARAMS::Stroke in KiCad's common/stroke_params.cpp and the ratios in
//! common/render_settings.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::{Arc3, LineStyle, Nm, Point, Sweep};

use super::Ink;

/// The most dashes one line is cut into. Past this nobody could see them.
const MOST: f64 = 100_000.0;

/// What a pen follows.
pub(super) enum Path {
    Line(Point, Point),
    Arc(Arc3),
}

/// Dash and gap lengths in line widths.
fn pattern(style: LineStyle) -> &'static [f64] {
    match style {
        LineStyle::Solid => &[],
        LineStyle::Dash => &[11.0, 4.0],
        LineStyle::Dot => &[0.2, 4.0],
        LineStyle::DashDot => &[11.0, 4.0, 0.2, 4.0],
        LineStyle::DashDotDot => &[11.0, 4.0, 0.2, 4.0, 0.2, 4.0],
    }
}

impl Path {
    /// Draws along the path with a pen of this width.
    pub(super) fn draw(&self, width: Nm, style: LineStyle, out: &mut Vec<Ink>) {
        let (long, wide) = (self.length(), width as f64);
        let steps = pattern(style);
        if steps.is_empty() || width <= 0 || long / wide > MOST {
            return out.push(self.ink(width));
        }
        let mut from = 0.0;
        for (i, step) in steps.iter().cycle().enumerate() {
            if from >= long {
                break;
            }
            let to = from + step * wide;
            if i % 2 == 0 {
                out.push(self.part(from, to.min(long)).ink(width));
            }
            from = to;
        }
    }

    fn ink(&self, width: Nm) -> Ink {
        match *self {
            Path::Line(start, end) => Ink::Line { start, end, width },
            Path::Arc(arc) => Ink::Arc { arc, width },
        }
    }

    fn length(&self) -> f64 {
        match self {
            Path::Line(a, b) => a.distance(*b),
            Path::Arc(a) => a.length(),
        }
    }

    /// The part between two distances from the start.
    fn part(&self, from: f64, to: f64) -> Path {
        let long = self.length().max(1.0);
        let on_line = |a: Point, b: Point| {
            let d = b - a;
            let at = |s: f64| a + round(d.x as f64 * s / long, d.y as f64 * s / long);
            Path::Line(at(from), at(to))
        };
        match self {
            Path::Line(a, b) => on_line(*a, *b),
            Path::Arc(arc) => match arc.sweep() {
                Some(sweep) => {
                    let at = |s: f64| on_circle(&sweep, sweep.from + sweep.by * s / long);
                    Path::Arc(Arc3 {
                        start: at(from),
                        mid: at((from + to) / 2.0),
                        end: at(to),
                    })
                }
                None => on_line(arc.start, arc.end),
            },
        }
    }
}

fn round(x: f64, y: f64) -> Point {
    Point::new(x.round() as Nm, y.round() as Nm)
}

pub(crate) fn on_circle(sweep: &Sweep, angle: f64) -> Point {
    let (s, c) = angle.sin_cos();
    round(sweep.cx + sweep.radius * c, sweep.cy + sweep.radius * s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashes_leave_gaps() {
        let line = Path::Line(Point::ZERO, Point::mm(15.0, 0.0));
        let mut out = vec![];
        line.draw(100_000, LineStyle::Dash, &mut out);
        assert_eq!(out.len(), 10);
        let Ink::Line { start, end, .. } = out[1] else {
            unreachable!()
        };
        assert_eq!((start, end), (Point::mm(1.5, 0.0), Point::mm(2.6, 0.0)));
        out.clear();
        line.draw(100_000, LineStyle::Solid, &mut out);
        assert_eq!(out.len(), 1);
    }
}
