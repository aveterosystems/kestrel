//! Solids of a sheet and the lines and areas of a layer as paths of the PDF, in points from the top left corner.

use ecad_fab::Drawn;
use ecad_model::Point;
use ecad_render::Solid;
use krilla::geom::{Path, PathBuilder};

/// Points in a nanometre: a point is a 72nd of an inch.
pub(crate) const POINTS: f64 = 72.0 / 25_400_000.0;

/// Lines that their file gives no width are drawn this wide, which is thin but shows on paper.
const THINNEST: f64 = 100_000.0;

/// How a path is drawn.
pub(crate) enum Shape {
    Fill(Path),
    /// With round ends and corners, this wide in points. `true` fills it as well.
    Stroke(Path, f32, bool),
}

/// Where things go on the page: `scale` then `mirror` around 0, then `shift`, all in nanometres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    pub scale: f64,
    pub mirror: bool,
    pub shift: [f64; 2],
}

impl Place {
    /// Where a sheet has it.
    pub(crate) const SAME: Self = Self {
        scale: 1.0,
        mirror: false,
        shift: [0.0; 2],
    };

    /// A place in points on the page.
    pub(crate) fn at(&self, x: f64, y: f64) -> (f32, f32) {
        let x = if self.mirror { -x } else { x };
        let at = |v: f64, shift: f64| ((v * self.scale + shift) * POINTS) as f32;
        (at(x, self.shift[0]), at(y, self.shift[1]))
    }

    /// A length in points.
    pub(crate) fn length(&self, nm: f64) -> f32 {
        (nm * self.scale * POINTS) as f32
    }
}

/// How a solid of a sheet is drawn.
pub(crate) fn solid(solid: &Solid, place: &Place) -> Option<Shape> {
    let mut path = Pen::new(place);
    match solid {
        Solid::Line { a, b, r } if a == b => {
            path.circle(point(*a), r.max(THINNEST / 2.0));
            return path.fill();
        }
        Solid::Line { a, b, r } => {
            path.lines(&[point(*a), point(*b)]);
            return path.stroke(2.0 * r);
        }
        Solid::Arc {
            c,
            radius,
            mid,
            half,
            r,
            ..
        } => {
            path.arc(point(*c), *radius, mid - half, 2.0 * half, true);
            return path.stroke(2.0 * r);
        }
        Solid::Box { c, half, r, angle } => {
            // A box with round corners is the box inside them, filled and drawn around with a round pen.
            let (w, h) = ((half.0 - r).max(0.0), (half.1 - r).max(0.0));
            let (sin, cos) = angle.to_radians().sin_cos();
            let corner = |x: f64, y: f64| [c.x as f64 + x * cos + y * sin, c.y as f64 - x * sin + y * cos];
            path.lines(&[corner(-w, -h), corner(w, -h), corner(w, h), corner(-w, h)]);
            path.close();
            if *r > 0.0 {
                return path.stroke_filled(2.0 * r);
            }
        }
        Solid::Poly(rings) => rings.iter().for_each(|ring| {
            path.lines(&ring.iter().map(|p| point(*p)).collect::<Vec<_>>());
            path.close();
        }),
    }
    path.fill()
}

/// How a line or area of a layer is drawn.
pub(crate) fn drawn(drawn: &Drawn, place: &Place) -> Option<Shape> {
    let mut path = Pen::new(place);
    match drawn {
        Drawn::Line { start, end, width } if start == end => {
            path.circle(point(*start), *width as f64 / 2.0);
            path.fill()
        }
        Drawn::Line { start, end, width } => {
            path.lines(&[point(*start), point(*end)]);
            path.stroke(*width as f64)
        }
        Drawn::Arc { arc, width } => {
            match arc.sweep() {
                Some(s) => path.arc([s.cx, s.cy], s.radius, s.from, s.by, true),
                None => path.lines(&[arc.start, arc.mid, arc.end].map(point)),
            }
            path.stroke(*width as f64)
        }
        Drawn::Area(rings) => {
            for ring in rings {
                path.lines(&ring.iter().map(|p| point(*p)).collect::<Vec<_>>());
                path.close();
            }
            path.fill()
        }
    }
}

/// A rectangle as a path, for the paper.
pub(crate) fn rectangle(min: Point, max: Point, place: &Place) -> Option<Path> {
    let mut path = Pen::new(place);
    let (a, b) = (point(min), point(max));
    path.lines(&[a, [b[0], a[1]], b, [a[0], b[1]]]);
    path.close();
    path.builder.finish()
}

fn point(p: Point) -> [f64; 2] {
    [p.x as f64, p.y as f64]
}

/// Builds a path from places in nanometres.
struct Pen<'a> {
    builder: PathBuilder,
    place: &'a Place,
}

impl<'a> Pen<'a> {
    fn new(place: &'a Place) -> Self {
        Self {
            builder: PathBuilder::new(),
            place,
        }
    }

    fn lines(&mut self, points: &[[f64; 2]]) {
        for (i, [x, y]) in points.iter().enumerate() {
            let (x, y) = self.place.at(*x, *y);
            if i == 0 {
                self.builder.move_to(x, y);
            } else {
                self.builder.line_to(x, y);
            }
        }
    }

    fn close(&mut self) {
        self.builder.close();
    }

    fn circle(&mut self, c: [f64; 2], radius: f64) {
        self.arc(c, radius, 0.0, std::f64::consts::TAU, true);
        self.close();
    }

    /// From angle `from` on by `by` radians, as curves of a quarter turn at most. `start` begins a new piece.
    fn arc(&mut self, [cx, cy]: [f64; 2], radius: f64, from: f64, by: f64, start: bool) {
        let pieces = (by.abs() / std::f64::consts::FRAC_PI_2).ceil().max(1.0);
        let step = by / pieces;
        // How far the handles of a curve stand out, for a piece of a circle.
        let handle = 4.0 / 3.0 * (step / 4.0).tan() * radius;
        let at = |a: f64| [cx + radius * a.cos(), cy + radius * a.sin()];
        if start {
            self.lines(&[at(from)]);
        }
        for i in 0..pieces as usize {
            let (a, b) = (from + step * i as f64, from + step * (i + 1) as f64);
            let (p, q) = (at(a), at(b));
            let one = [p[0] - handle * a.sin(), p[1] + handle * a.cos()];
            let two = [q[0] + handle * b.sin(), q[1] - handle * b.cos()];
            let [one, two, q] = [one, two, q].map(|[x, y]| self.place.at(x, y));
            self.builder.cubic_to(one.0, one.1, two.0, two.1, q.0, q.1);
        }
    }

    fn fill(self) -> Option<Shape> {
        self.builder.finish().map(Shape::Fill)
    }

    fn stroke(self, width: f64) -> Option<Shape> {
        self.stroke_or_both(width, false)
    }

    fn stroke_filled(self, width: f64) -> Option<Shape> {
        self.stroke_or_both(width, true)
    }

    fn stroke_or_both(self, width: f64, filled: bool) -> Option<Shape> {
        let width = self.place.length(if width > 0.0 { width } else { THINNEST });
        self.builder.finish().map(|path| Shape::Stroke(path, width, filled))
    }
}
