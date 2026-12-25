//! What a body is drawn with.

use ecad_model::*;

/// Something drawn, with its middle line where the sheet has it: millimetres turned to nanometres, y pointing down.
#[derive(Clone, Debug)]
pub(super) struct Stroke {
    pub form: Form,
    /// Zero takes the usual width.
    width: Nm,
}

#[derive(Clone, Debug)]
pub(super) enum Form {
    Path(Vec<Point>),
    /// A line with gaps that joins parts which move together.
    Link(Point, Point),
    Curve(Arc3),
    Ring(Point, Nm),
    /// Two corners, and whether it is filled with the colour of the lines.
    Box(Point, Point, bool),
}

impl Stroke {
    pub(super) fn wide(self, width: f64) -> Self {
        Self {
            width: mm(width),
            ..self
        }
    }

    pub(super) fn moved(self, go: impl Fn(Point) -> Point) -> Self {
        let form = match self.form {
            Form::Path(points) => Form::Path(points.into_iter().map(go).collect()),
            Form::Link(a, b) => Form::Link(go(a), go(b)),
            Form::Curve(arc) => Form::Curve(Arc3 {
                start: go(arc.start),
                mid: go(arc.mid),
                end: go(arc.end),
            }),
            Form::Ring(centre, radius) => Form::Ring(go(centre), radius),
            Form::Box(a, b, filled) => Form::Box(go(a), go(b), filled),
        };
        Self { form, ..self }
    }

    /// What goes on the sheet for it.
    pub(super) fn shape(&self) -> SchShape {
        let kind = match &self.form {
            Form::Path(points) => ShapeKind::Polygon(vec![points.clone()]),
            &Form::Link(start, end) => ShapeKind::Line { start, end },
            &Form::Curve(arc) => ShapeKind::Arc(arc),
            &Form::Ring(centre, radius) => ShapeKind::Circle { centre, radius },
            &Form::Box(a, b, _) => ShapeKind::Rect { a, b, radius: 0 },
        };
        SchShape {
            kind,
            width: self.width,
            style: match self.form {
                Form::Link(..) => LineStyle::Dash,
                _ => LineStyle::Solid,
            },
            fill: match self.form {
                Form::Box(_, _, true) => SchFill::Outline,
                _ => SchFill::None,
            },
            colour: None,
            src: None,
        }
    }
}

fn thin(form: Form) -> Stroke {
    Stroke { form, width: 0 }
}

pub(super) fn path(points: &[(f64, f64)]) -> Stroke {
    thin(Form::Path(points.iter().map(|&(x, y)| Point::mm(x, y)).collect()))
}

pub(super) fn link(y: f64, from: f64, to: f64) -> Stroke {
    thin(Form::Link(Point::mm(from, y), Point::mm(to, y)))
}

/// A bow over `half` to either side of `x`, whose middle is at `top` and whose ends are at `foot`.
pub(super) fn bow(x: f64, top: f64, foot: f64, half: f64) -> Stroke {
    thin(Form::Curve(Arc3 {
        start: Point::mm(x - half, foot),
        mid: Point::mm(x, top),
        end: Point::mm(x + half, foot),
    }))
}

/// The same lying down, open to the left, over `half` above and below the middle.
pub(super) fn side_bow(foot: f64, top: f64, half: f64) -> Stroke {
    thin(Form::Curve(Arc3 {
        start: Point::mm(foot, -half),
        mid: Point::mm(top, 0.0),
        end: Point::mm(foot, half),
    }))
}

pub(super) fn ring(x: f64, y: f64, radius: f64) -> Stroke {
    thin(Form::Ring(Point::mm(x, y), mm(radius)))
}

/// An upright box around `x`.
pub(super) fn upright(x: f64, half: f64, (top, foot): (f64, f64), filled: bool) -> Stroke {
    thin(Form::Box(Point::mm(x - half, top), Point::mm(x + half, foot), filled))
}

/// A zigzag down `x` with evenly spaced corners, the first of them on the right, and a straight end above and below.
pub(super) fn zigzag(x: f64, half: f64, corners: u32, ends: [f64; 4]) -> Stroke {
    let [top, from, to, foot] = ends;
    let step = (to - from) / f64::from(corners);
    let corner = |i: u32| {
        let side = if i.is_multiple_of(2) { half } else { -half };
        (x + side, from + step * (f64::from(i) + 0.5))
    };
    let mut points = vec![(x, top), (x, from)];
    points.extend((0..corners).map(corner));
    points.extend([(x, to), (x, foot)]);
    path(&points)
}
