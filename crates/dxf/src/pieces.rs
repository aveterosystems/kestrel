//! Lines, arcs, circles and curves in the coordinates of the drawing, with y up, before they are put on a board.

/// A place in the drawing.
pub(crate) type P = [f64; 2];

/// One piece of a drawing.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Piece {
    Line(P, P),
    /// Start, a point on the way, and end.
    Arc([P; 3]),
    Circle(P, f64),
    /// A cubic Bézier curve.
    Bezier([P; 4]),
}

/// A piece with the stroke width the drawing gives it, in millimetres. `None` takes the width the user chose.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Drawn {
    pub piece: Piece,
    pub width: Option<f64>,
}

/// A change of place that keeps straight lines straight: `x' = m·x + t`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Affine {
    m: [[f64; 2]; 2],
    t: P,
}

impl Affine {
    pub(crate) const IDENTITY: Self = Self {
        m: [[1., 0.], [0., 1.]],
        t: [0., 0.],
    };

    /// Scaled along x and y, then turned anticlockwise by `degrees`, then moved by `t`.
    pub(crate) fn new(scale: P, degrees: f64, t: P) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Self {
            m: [[cos * scale[0], -sin * scale[1]], [sin * scale[0], cos * scale[1]]],
            t,
        }
    }

    pub(crate) fn apply(&self, p: P) -> P {
        let m = &self.m;
        [
            m[0][0] * p[0] + m[0][1] * p[1] + self.t[0],
            m[1][0] * p[0] + m[1][1] * p[1] + self.t[1],
        ]
    }

    /// This one after `inner`.
    pub(crate) fn then_after(&self, inner: &Self) -> Self {
        let (a, b) = (&self.m, &inner.m);
        let m = [
            [
                a[0][0] * b[0][0] + a[0][1] * b[1][0],
                a[0][0] * b[0][1] + a[0][1] * b[1][1],
            ],
            [
                a[1][0] * b[0][0] + a[1][1] * b[1][0],
                a[1][0] * b[0][1] + a[1][1] * b[1][1],
            ],
        ];
        Self {
            m,
            t: self.apply(inner.t),
        }
    }

    /// How much it scales every length by, when it scales all of them alike, so that circles stay circles.
    pub(crate) fn even_scale(&self) -> Option<f64> {
        let m = &self.m;
        let (a, b) = (m[0][0].hypot(m[1][0]), m[0][1].hypot(m[1][1]));
        let across = m[0][0] * m[0][1] + m[1][0] * m[1][1];
        let close = |x: f64, y: f64| (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.);
        (close(a, b) && close(across, 0.)).then_some(a)
    }
}

impl Piece {
    /// Moved by `affine`. `None` for an arc or circle that it would stretch into an ellipse.
    pub(crate) fn moved(&self, affine: &Affine) -> Option<Self> {
        let a = |p: &P| affine.apply(*p);
        Some(match self {
            Self::Line(s, e) => Self::Line(a(s), a(e)),
            Self::Bezier(points) => Self::Bezier(points.each_ref().map(a)),
            Self::Arc(points) => {
                affine.even_scale()?;
                Self::Arc(points.each_ref().map(a))
            }
            Self::Circle(c, r) => Self::Circle(a(c), r * affine.even_scale()?),
        })
    }

    /// Every place that says where it is, for its extent. A circle gives two corners of its box.
    pub(crate) fn places(&self) -> Vec<P> {
        match self {
            Self::Line(s, e) => vec![*s, *e],
            Self::Arc(points) => points.to_vec(),
            Self::Bezier(points) => points.to_vec(),
            Self::Circle(c, r) => vec![[c[0] - r, c[1] - r], [c[0] + r, c[1] + r]],
        }
    }
}
