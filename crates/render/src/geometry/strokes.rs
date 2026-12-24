//! The lines a shape is drawn with, dashed or not.

use ecad_model::*;

use super::{Solid, TOLERANCE, at};

/// Draws along a path with a line of some width and style.
pub(super) fn draw(path: &Path, style: LineStyle, width: Nm, out: &mut Vec<Solid>) {
    let r = width as f64 / 2.0;
    let pattern = dashes(style);
    let len = path.length();
    if pattern.is_empty() || width == 0 || len / width as f64 > 1e6 {
        return path.solids(r, out);
    }
    let mut from = 0.0;
    for (i, dash) in pattern.iter().cycle().enumerate() {
        if from >= len {
            break;
        }
        let step = dash * width as f64;
        if i % 2 == 0 {
            path.part(from, (from + step).min(len)).solids(r, out);
        }
        from += step;
    }
}

pub(super) enum Path {
    Line(Point, Point),
    Arc(Arc3),
}

impl Path {
    fn length(&self) -> f64 {
        match self {
            Path::Line(a, b) => a.distance(*b),
            Path::Arc(a) => a.length(),
        }
    }

    /// The part between two distances from the start.
    fn part(&self, from: f64, to: f64) -> Path {
        let len = self.length().max(1.0);
        match self {
            Path::Line(a, b) => {
                let d = *b - *a;
                let p = |s: f64| at(*a, d.x as f64 * s / len, d.y as f64 * s / len);
                Path::Line(p(from), p(to))
            }
            Path::Arc(arc) => match arc.sweep() {
                Some(s) => {
                    let p = |d: f64| {
                        let a = s.from + s.by * d / len;
                        Point::new(
                            (s.cx + s.radius * a.cos()).round() as Nm,
                            (s.cy + s.radius * a.sin()).round() as Nm,
                        )
                    };
                    Path::Arc(Arc3 {
                        start: p(from),
                        mid: p((from + to) / 2.0),
                        end: p(to),
                    })
                }
                None => Path::Line(arc.start, arc.end),
            },
        }
    }

    fn solids(&self, r: f64, out: &mut Vec<Solid>) {
        match self {
            Path::Line(a, b) => out.push(Solid::Line { a: *a, b: *b, r }),
            Path::Arc(arc) => out.extend(Solid::arc(arc, r)),
        }
    }
}

/// Dash and gap lengths in line widths, from STROKE_PARAMS::Stroke in KiCad's
/// common/stroke_params.cpp and the ratios in common/render_settings.cpp.
/// Copyright The KiCad Developers.
fn dashes(style: LineStyle) -> &'static [f64] {
    match style {
        LineStyle::Solid => &[],
        LineStyle::Dash => &[11.0, 4.0],
        LineStyle::Dot => &[0.2, 4.0],
        LineStyle::DashDot => &[11.0, 4.0, 0.2, 4.0],
        LineStyle::DashDotDot => &[11.0, 4.0, 0.2, 4.0, 0.2, 4.0],
    }
}

/// Points on a cubic curve, close enough to pass for the real thing.
pub(super) fn bezier([a, b, c, d]: &[Point; 4]) -> Vec<Point> {
    let reach = a.distance(*b) + b.distance(*c) + c.distance(*d);
    let n = ((reach / TOLERANCE as f64).sqrt().ceil() as usize).clamp(4, 200);
    let f = |t: f64, a: Nm, b: Nm, c: Nm, d: Nm| {
        let u = 1.0 - t;
        (u * u * u * a as f64 + 3.0 * u * u * t * b as f64 + 3.0 * u * t * t * c as f64 + t * t * t * d as f64).round()
            as Nm
    };
    (0..=n)
        .map(|i| i as f64 / n as f64)
        .map(|t| Point::new(f(t, a.x, b.x, c.x, d.x), f(t, a.y, b.y, c.y, d.y)))
        .collect()
}
