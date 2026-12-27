//! The points of a sheet that KiCad plotted as SVG.

use std::collections::HashSet;

use ecad_model::*;

use crate::common::nm;

/// Every point that a plot has: the corners of its lines and boxes, and the ends and middles of its arcs. Circles
/// come as their centre and radius. In thousandths of a millimetre, as a plot is not exact.
#[derive(Default)]
pub struct Plotted {
    points: HashSet<(i64, i64)>,
    circles: HashSet<(i64, i64, i64)>,
}

fn coarse(p: Point) -> (i64, i64) {
    ((p.x + 500).div_euclid(1000), (p.y + 500).div_euclid(1000))
}

impl Plotted {
    pub fn read(svg: &str) -> Self {
        let mut found = Self::default();
        for tag in svg.split('<').skip(1) {
            let get = |name: &str| {
                let (_, rest) = tag.split_once(&format!(" {name}=\""))?;
                Some(nm(rest.split_once('"')?.0))
            };
            if tag.starts_with("rect") || tag.starts_with("image") {
                let at = Point::new(get("x").unwrap(), get("y").unwrap());
                let size = Point::new(get("width").unwrap(), get("height").unwrap());
                found.points.extend([coarse(at), coarse(at + size)]);
            } else if tag.starts_with("line") {
                for (x, y) in [("x1", "y1"), ("x2", "y2")] {
                    found
                        .points
                        .insert(coarse(Point::new(get(x).unwrap(), get(y).unwrap())));
                }
            } else if tag.starts_with("circle") {
                let (x, y) = coarse(Point::new(get("cx").unwrap(), get("cy").unwrap()));
                found.circles.insert((x, y, (get("r").unwrap() + 500) / 1000));
            } else if let Some((_, path)) = tag.strip_prefix("path").and_then(|p| p.split_once("d=\"")) {
                found.add_path(path.split('"').next().unwrap());
            }
        }
        found
    }

    /// Adds the points of a path, which is either one arc or made of straight lines.
    fn add_path(&mut self, path: &str) {
        let numbers: Vec<&str> = path
            .split(|c: char| c.is_whitespace() || c.is_ascii_alphabetic() || c == ',')
            .filter(|n| !n.is_empty())
            .collect();
        if !path.contains('A') {
            let points = numbers.as_chunks().0.iter();
            let points = points.map(|[x, y]| coarse(Point::new(nm(x), nm(y))));
            self.points.extend(points);
            return;
        }
        let [x, y, r, _, _, large, sweep, ex, ey, ..] = numbers[..] else {
            panic!("{path}")
        };
        let (a, b) = (Point::new(nm(x), nm(y)), Point::new(nm(ex), nm(ey)));
        let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
        let (half, r) = (dx.hypot(dy) / 2.0, nm(r) as f64);
        let up = (r * r - half * half).max(0.0).sqrt();
        let high = if large == "1" { r + up } else { r - up };
        let high = if sweep == "1" { high } else { -high };
        let mid = Point::new(
            ((a.x + b.x) as f64 / 2.0 + dy / half / 2.0 * high) as i64,
            ((a.y + b.y) as f64 / 2.0 - dx / half / 2.0 * high) as i64,
        );
        self.points.extend([a, b, mid].map(coarse));
    }

    fn near(&self, p: Point, by: i64) -> bool {
        let (x, y) = coarse(p);
        (-by..=by).any(|dx| (-by..=by).any(|dy| self.points.contains(&(x + dx, y + dy))))
    }

    /// Whether a shape is there, once `put` has moved it to its place on the sheet.
    pub fn has(&self, kind: &ShapeKind, put: impl Fn(Point) -> Point) -> bool {
        let at = |p: Point| self.near(put(p), 2);
        match kind {
            ShapeKind::Line { start, end } => at(*start) && at(*end),
            // The middle of half a circle suffers most from the rounding of its radius.
            // KiCad finds the ends again from a rounded centre.
            ShapeKind::Arc(a) => self.near(put(a.start), 12) && self.near(put(a.end), 12) && self.near(put(a.mid), 40),
            ShapeKind::Circle { centre, radius } => {
                let (x, y) = coarse(put(*centre));
                let r = radius / 1000;
                let near = |a: i64| a - 2..=a + 2;
                near(x).any(|x| near(y).any(|y| near(r).any(|r| self.circles.contains(&(x, y, r)))))
            }
            ShapeKind::Rect { a, b, .. } => {
                let r = Rect::around([put(*a), put(*b)]);
                self.near(r.min, 2) && self.near(r.max, 2)
            }
            ShapeKind::Polygon(p) => p.iter().flatten().all(|p| at(*p)),
            ShapeKind::Bezier(b) => at(b[0]) && at(b[3]),
        }
    }
}
