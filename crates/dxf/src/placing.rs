//! The pieces of a drawing put on a board: y turned to point down, as KiCad does, then scaled and moved.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use ecad_model::{Arc3, Fill, LayerId, LineStyle, MM, NetId, Nm, Point, Shape, ShapeKind};

use crate::blocks::Walk;
use crate::pieces::{P, Piece};
use crate::units::{self, Unit};

/// How far a curve that becomes lines strays from them at most, on the board: one micrometre.
pub const TOLERANCE: Nm = 1000;

/// KiCad keeps places in 32 bits, a little short of the full range.
const FARTHEST: f64 = (i32::MAX - 10) as f64;

/// A DXF drawing, read once and placed as often as the choices change.
pub struct Dxf {
    drawing: dxf::Drawing,
}

/// How a drawing is put on a board.
#[derive(Clone, Debug, PartialEq)]
pub struct Placing {
    /// `None` takes the one the file names, or millimetres when it names none.
    pub unit: Option<Unit>,
    pub scale: f64,
    /// Where the drawing's origin goes.
    pub offset: Point,
    /// For lines whose drawing gives them no width.
    pub width: Nm,
    pub layer: LayerId,
}

impl Default for Placing {
    fn default() -> Self {
        Self {
            unit: None,
            scale: 1.,
            offset: Point::ZERO,
            // KiCad's, from `dxf_import_plugin.cpp`.
            width: MM / 5,
            layer: LayerId(0),
        }
    }
}

/// What a drawing gives a board.
#[derive(Clone, Debug, PartialEq)]
pub struct Imported {
    pub shapes: Vec<Shape>,
    pub left_out: LeftOut,
    /// How far it was moved besides the offset, to fit on a board, as KiCad moves one that would not.
    pub moved: Option<Point>,
}

/// What a drawing has that a board drawing does not take, by kind, in the plural.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LeftOut(pub BTreeMap<&'static str, usize>);

/// Why a drawing cannot be placed.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// The file could not be read as a DXF drawing, with what the reader said.
    Unreadable(String),
    /// Even moved, it is larger than a board can be.
    TooLarge,
    /// Scale is zero, below zero or not a number.
    BadScale,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(why) => write!(f, "This is not a DXF drawing that can be read: {why}"),
            Self::TooLarge => f.write_str("The drawing is larger than a board can be. Choose a smaller scale."),
            Self::BadScale => f.write_str("The scale has to be above zero."),
        }
    }
}

impl std::error::Error for Error {}

impl Dxf {
    pub fn read(path: &Path) -> Result<Self, Error> {
        let drawing = dxf::Drawing::load_file(path).map_err(|e| Error::Unreadable(e.to_string()))?;
        Ok(Self { drawing })
    }

    /// The same from the text or bytes of a file.
    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let drawing = dxf::Drawing::load(&mut &bytes[..]).map_err(|e| Error::Unreadable(e.to_string()))?;
        Ok(Self { drawing })
    }

    /// The unit the file says it is drawn in.
    pub fn unit(&self) -> Option<Unit> {
        units::from_insunits(self.drawing.header.default_drawing_units as i32)
    }

    /// Its shapes on a board, placed as asked.
    pub fn place(&self, placing: &Placing) -> Result<Imported, Error> {
        if !(placing.scale > 0. && placing.scale.is_finite()) {
            return Err(Error::BadScale);
        }
        let unit = placing.unit.or_else(|| self.unit()).map_or(1., |u| u.mm);
        let nm_per_unit = unit * placing.scale * MM as f64;
        let walk = Walk::drawing(&self.drawing, TOLERANCE as f64 / nm_per_unit);
        let map = Map {
            k: nm_per_unit,
            offset: [placing.offset.x as f64, placing.offset.y as f64],
        };
        let moved = map.fit(walk.drawn.iter().map(|d| &d.piece))?;
        let map = Map {
            offset: [map.offset[0] + moved[0], map.offset[1] + moved[1]],
            ..map
        };
        let mut left_out = LeftOut(walk.left_out);
        let mut shapes = Vec::with_capacity(walk.drawn.len());
        for drawn in &walk.drawn {
            let Some(kind) = map.shape(&drawn.piece) else {
                *left_out.0.entry("pieces too small for a board").or_default() += 1;
                continue;
            };
            shapes.push(Shape {
                kind,
                width: drawn.width.map_or(placing.width, ecad_model::mm),
                style: LineStyle::Solid,
                fill: Fill::None,
                layer: placing.layer,
                net: NetId::NONE,
                src: None,
            });
        }
        let moved = (moved != [0., 0.]).then(|| Point::new(moved[0].round() as Nm, moved[1].round() as Nm));
        Ok(Imported {
            shapes,
            left_out,
            moved,
        })
    }
}

impl LeftOut {
    /// In words, such as "3 texts and 1 point", or `None` when nothing was left out.
    pub fn words(&self) -> Option<String> {
        let parts: Vec<String> = self.0.iter().map(|(kind, n)| format!("{n} {kind}")).collect();
        match parts.as_slice() {
            [] => None,
            [one] => Some(one.clone()),
            [rest @ .., last] => Some(format!("{} and {last}", rest.join(", "))),
        }
    }
}

/// From the drawing to the board, in nanometres.
#[derive(Clone, Copy)]
struct Map {
    k: f64,
    offset: P,
}

impl Map {
    fn at(&self, p: P) -> P {
        [self.offset[0] + p[0] * self.k, self.offset[1] - p[1] * self.k]
    }

    fn point(&self, p: P) -> Point {
        let [x, y] = self.at(p);
        Point::new(x.round() as Nm, y.round() as Nm)
    }

    /// How far to move what would reach beyond a board: its top left corner to the origin, as KiCad does when no
    /// offset was given. Nothing when it fits.
    fn fit<'a>(&self, pieces: impl Iterator<Item = &'a Piece>) -> Result<P, Error> {
        let (mut low, mut high) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in pieces.flat_map(Piece::places).map(|p| self.at(p)) {
            for i in 0..2 {
                low[i] = low[i].min(p[i]);
                high[i] = high[i].max(p[i]);
            }
        }
        let fits = |v: f64| (-FARTHEST..=FARTHEST).contains(&v);
        if low[0] > high[0] || (0..2).all(|i| fits(low[i]) && fits(high[i])) {
            return Ok([0., 0.]);
        }
        let is_given = self.offset != [0., 0.];
        if is_given || (0..2).any(|i| high[i] - low[i] > FARTHEST) {
            return Err(Error::TooLarge);
        }
        Ok([-low[0], -low[1]])
    }

    /// `None` for a piece that shrinks to a point on the board.
    fn shape(&self, piece: &Piece) -> Option<ShapeKind> {
        let kind = match piece {
            Piece::Line(s, e) => ShapeKind::Line {
                start: self.point(*s),
                end: self.point(*e),
            },
            Piece::Arc([s, m, e]) => ShapeKind::Arc(Arc3 {
                start: self.point(*s),
                mid: self.point(*m),
                end: self.point(*e),
            }),
            Piece::Circle(c, r) => ShapeKind::Circle {
                centre: self.point(*c),
                radius: (r * self.k).round() as Nm,
            },
            Piece::Bezier(points) => ShapeKind::Bezier(points.map(|p| self.point(p))),
        };
        let is_point = match &kind {
            ShapeKind::Line { start, end } => start == end,
            ShapeKind::Arc(a) => a.start == a.end || a.start == a.mid,
            ShapeKind::Circle { radius, .. } => *radius <= 0,
            ShapeKind::Bezier(p) => p.iter().all(|q| *q == p[0]),
            _ => false,
        };
        (!is_point).then_some(kind)
    }
}
