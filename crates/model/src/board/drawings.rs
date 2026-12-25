//! Shapes and texts, on any layer.

use std::sync::Arc;

use crate::{Arc3, LayerId, NetId, Nm, Placement, Point, Source};

/// Closed outlines. The first is the outside and the rest are holes.
pub type Polygon = Vec<Vec<Point>>;

/// The outline of a shape.
#[derive(Clone, Debug, PartialEq)]
pub enum ShapeKind {
    Line {
        start: Point,
        end: Point,
    },
    Arc(Arc3),
    Circle {
        centre: Point,
        radius: Nm,
    },
    /// Two opposite corners, with rounded corners when `radius` is above zero.
    Rect {
        a: Point,
        b: Point,
        radius: Nm,
    },
    Polygon(Polygon),
    Bezier([Point; 4]),
}

impl ShapeKind {
    /// Changes every place that says where the shape is.
    pub fn each_point(&mut self, change: impl FnMut(&mut Point)) {
        match self {
            Self::Line { start, end } => [start, end].into_iter().for_each(change),
            Self::Arc(a) => [&mut a.start, &mut a.mid, &mut a.end].into_iter().for_each(change),
            Self::Circle { centre, .. } => std::iter::once(centre).for_each(change),
            Self::Rect { a, b, .. } => [a, b].into_iter().for_each(change),
            Self::Polygon(rings) => rings.iter_mut().flatten().for_each(change),
            Self::Bezier(points) => points.iter_mut().for_each(change),
        }
    }
}

/// How a line is broken up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineStyle {
    #[default]
    Solid,
    Dash,
    Dot,
    DashDot,
    DashDotDot,
}

/// What the inside of a shape holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fill {
    #[default]
    None,
    Solid,
    Hatch,
    ReverseHatch,
    CrossHatch,
}

/// A drawn shape. On copper it can belong to a net.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub kind: ShapeKind,
    /// Zero means no stroke.
    pub width: Nm,
    pub style: LineStyle,
    pub fill: Fill,
    pub layer: LayerId,
    pub net: NetId,
    pub src: Source,
}

/// Which side of a text stands at its place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HAlign {
    Left,
    #[default]
    Centre,
    Right,
}

/// Which height of a text stands at its place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VAlign {
    Top,
    #[default]
    Middle,
    Bottom,
}

/// How a text looks.
#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    /// Width and height of a letter.
    pub size: (Nm, Nm),
    /// Stroke width. `None` takes the usual one for the size.
    pub thickness: Option<Nm>,
    pub bold: bool,
    pub italic: bool,
    pub mirrored: bool,
    pub h: HAlign,
    pub v: VAlign,
    /// An outline font. `None` is the built-in stroke font.
    pub face: Option<Arc<str>>,
}

/// A drawn text.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    /// As written, so `${REFERENCE}` and the like are still in it.
    pub text: Arc<str>,
    pub at: Point,
    /// On the page, whatever the footprint's own angle.
    pub angle: f64,
    pub style: TextStyle,
    /// How wide its lines can be in a text box or a table. Longer ones are broken between their words.
    pub room: Option<Nm>,
    pub layer: LayerId,
    /// Cut out of a filled box instead of drawn.
    pub knockout: bool,
    /// Outlines the file already worked out for an outline font.
    pub outlines: Option<Arc<Vec<Polygon>>>,
    pub visible: bool,
    pub src: Source,
}

impl Text {
    /// A text of a part at `place`, where it is on the board. Its angle already is the one on the board.
    pub fn on_board(&self, place: &Placement) -> Self {
        let placed = |ring: &Vec<Point>| ring.iter().map(|&p| place.apply(p)).collect();
        let glyph = |glyph: &Polygon| glyph.iter().map(placed).collect();
        let outlines = self
            .outlines
            .as_ref()
            .map(|all| Arc::new(all.iter().map(glyph).collect()));
        Self {
            at: place.apply(self.at),
            outlines,
            ..self.clone()
        }
    }
}
