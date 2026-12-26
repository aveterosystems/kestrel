//! What each kind of entity becomes. Polylines become their lines and arcs, one piece for each segment, as KiCad
//! makes them.

use dxf::entities::{EntityType, Insert};
use dxf::{Point, Vector};

use crate::pieces::{P, Piece};
use crate::splines;

/// What an entity is made into.
pub(crate) enum Made<'a> {
    Pieces(Vec<Piece>),
    /// A block used again, which the walk over the drawing places.
    Insert(&'a Insert),
    /// Something a board drawing does not take, by the name of its kind in the plural.
    LeftOut(&'static str),
}

/// Bulges smaller than this are straight, as in KiCad.
const MIN_BULGE: f64 = 0.0001;

/// What an entity is made into, with `tolerance` in the drawing's units for curves that become lines.
pub(crate) fn made(entity: &EntityType, tolerance: f64) -> Made<'_> {
    use EntityType as E;
    let pieces = match entity {
        E::Line(line) => vec![Piece::Line(xy(&line.p1), xy(&line.p2))],
        E::Circle(c) => {
            let flat = Flat::new(&c.normal);
            vec![Piece::Circle(flat.place(&c.center), c.radius)]
        }
        E::Arc(a) => vec![arc(
            Flat::new(&a.normal),
            &a.center,
            a.radius,
            a.start_angle,
            a.end_angle,
        )],
        E::LwPolyline(p) => {
            let flat = Flat::new(&p.extrusion_direction);
            let corners = p
                .vertices
                .iter()
                .map(|v| (flat.flip([v.x, v.y]), v.bulge * flat.turn()));
            polyline(corners.collect(), p.is_closed())
        }
        E::Polyline(p) if p.is_3d_polygon_mesh() || p.is_polyface_mesh() => return Made::LeftOut("3D meshes"),
        E::Polyline(p) => {
            let flat = Flat::new(&p.normal);
            let corners = p.vertices().map(|v| (flat.place(&v.location), v.bulge * flat.turn()));
            polyline(corners.collect(), p.is_closed())
        }
        E::Spline(s) => match splines::spline(s, tolerance) {
            Some(pieces) => pieces,
            None => return Made::LeftOut("splines that could not be read"),
        },
        E::Ellipse(e) => splines::ellipse(e, tolerance),
        E::Insert(insert) => return Made::Insert(insert),
        E::Text(_) | E::MText(_) | E::Attribute(_) | E::AttributeDefinition(_) => return Made::LeftOut("texts"),
        E::ModelPoint(_) => return Made::LeftOut("points"),
        E::RotatedDimension(_)
        | E::RadialDimension(_)
        | E::DiameterDimension(_)
        | E::AngularThreePointDimension(_)
        | E::OrdinateDimension(_) => return Made::LeftOut("dimensions"),
        _ => return Made::LeftOut("other entities"),
    };
    Made::Pieces(pieces)
}

/// The plane an entity is drawn in, by the direction it faces.
///
/// shortcut: only drawings that face up or down are taken, as 2D drawings do; a tilted plane would need KiCad's
/// whole arbitrary axis algorithm and arcs that become ellipses.
#[derive(Clone, Copy)]
struct Flat {
    /// Facing down, so that x runs the other way.
    down: bool,
}

impl Flat {
    fn new(normal: &Vector) -> Self {
        Self { down: normal.z < 0. }
    }

    fn place(self, p: &Point) -> P {
        self.flip([p.x, p.y])
    }

    fn flip(self, p: P) -> P {
        if self.down { [-p[0], p[1]] } else { p }
    }

    /// What anticlockwise in the plane is, seen from above.
    fn turn(self) -> f64 {
        if self.down { -1. } else { 1. }
    }
}

pub(crate) fn xy(p: &Point) -> P {
    [p.x, p.y]
}

/// An arc anticlockwise from one angle to the other, in degrees. The same two angles are a whole circle.
fn arc(flat: Flat, centre: &Point, radius: f64, from: f64, to: f64) -> Piece {
    let sweep = (to - from).rem_euclid(360.);
    let c = flat.place(centre);
    if sweep == 0. {
        return Piece::Circle(c, radius);
    }
    let at = |degrees: f64| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        flat.flip([centre.x + radius * cos, centre.y + radius * sin])
    };
    Piece::Arc([at(from), at(from + sweep / 2.), at(from + sweep)])
}

/// The segments between corners, each a line or, with a bulge, an arc. The bulge of a corner bends the segment
/// that leaves it. Corners in the same place give nothing.
fn polyline(corners: Vec<(P, f64)>, closed: bool) -> Vec<Piece> {
    let mut pieces = Vec::with_capacity(corners.len());
    let closing = closed.then(|| corners.first().map(|&(p, _)| (p, 0.))).flatten();
    for (&(start, bulge), &(end, _)) in corners.iter().zip(corners.iter().skip(1).chain(closing.iter())) {
        if start != end {
            pieces.push(segment(start, end, bulge));
        }
    }
    pieces
}

/// A line, or an arc bent by `bulge`: the tangent of a quarter of its angle, above zero for anticlockwise.
pub(crate) fn segment(start: P, end: P, bulge: f64) -> Piece {
    if bulge.abs() < MIN_BULGE {
        return Piece::Line(start, end);
    }
    // As KiCad does, a bulge stays short of a whole circle.
    let bulge = bulge.clamp(-2000., 2000.);
    // The middle of the arc is the bulge times half the chord to the right of the way from start to end.
    let mid = [
        (start[0] + end[0]) / 2. + bulge / 2. * (end[1] - start[1]),
        (start[1] + end[1]) / 2. - bulge / 2. * (end[0] - start[0]),
    ];
    Piece::Arc([start, mid, end])
}
