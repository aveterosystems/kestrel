//! Drawn shapes, on the sheet itself and in symbols.
//!
//! Ported from the Plot functions in KiCad's eeschema/sch_shape.cpp.
//! Copyright (C) Jean-Pierre Charras, jp.charras at wanadoo.fr
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::*;

use crate::{
    geometry::{self, Solid},
    schematic::painter::{LINE, Level, PEN, Painter, Shade, own},
};

/// Draws a shape after `go` has moved its points, and gives what of it can be clicked.
pub fn shape(p: &mut Painter, s: &SchShape, go: impl Fn(Point) -> Point, line: u32, faded: u32) -> Vec<Solid> {
    let kind = moved(&s.kind, go);
    let colour = s.colour.map_or(line, |c| own(c, false)) | faded;
    let width = if s.width == 0 { PEN } else { s.width };
    let filled = match s.fill {
        SchFill::None => None,
        SchFill::Outline => Some((Level::Line, colour, Fill::Solid)),
        SchFill::Background => Some((Level::Fill, Shade::Body as u32 | faded, Fill::Solid)),
        SchFill::Colour(c) => Some((Level::Fill, own(c, true) | faded, Fill::Solid)),
        SchFill::Pattern(f) => Some((Level::Line, colour, f)),
    };
    let mut hits = vec![];
    if let Some((level, colour, fill)) = filled {
        let area = inside(&kind, width, fill);
        p.add(level, LINE, colour, 0, &area);
        hits.extend(area);
    }
    if s.width >= 0 {
        let lines = outline(kind, width, s.style);
        p.add(Level::Line, LINE, colour, 0, &lines);
        hits.extend(lines);
    }
    hits
}

fn moved(kind: &ShapeKind, go: impl Fn(Point) -> Point) -> ShapeKind {
    match kind {
        ShapeKind::Line { start, end } => ShapeKind::Line {
            start: go(*start),
            end: go(*end),
        },
        ShapeKind::Arc(a) => ShapeKind::Arc(Arc3 {
            start: go(a.start),
            mid: go(a.mid),
            end: go(a.end),
        }),
        ShapeKind::Circle { centre, radius } => ShapeKind::Circle {
            centre: go(*centre),
            radius: *radius,
        },
        ShapeKind::Rect { a, b, radius } => ShapeKind::Rect {
            a: go(*a),
            b: go(*b),
            radius: *radius,
        },
        ShapeKind::Polygon(rings) => {
            let ring = |r: &Vec<Point>| r.iter().map(|&p| go(p)).collect();
            ShapeKind::Polygon(rings.iter().map(ring).collect())
        }
        ShapeKind::Bezier(points) => ShapeKind::Bezier(points.map(&go)),
    }
}

/// The same shape as a board would have it.
fn drawn(kind: ShapeKind, width: Nm, style: LineStyle, fill: Fill) -> Vec<Solid> {
    let shape = Shape {
        kind,
        width,
        style,
        fill,
        layer: LayerId(0),
        net: NetId::NONE,
        src: None,
    };
    let mut out = vec![];
    geometry::shape(&shape, &Placement::default(), &mut out);
    out
}

/// What fills a shape, without its outline.
fn inside(kind: &ShapeKind, width: Nm, fill: Fill) -> Vec<Solid> {
    let area = match kind {
        // KiCad fills an arc as a slice of cake.
        ShapeKind::Arc(a) => {
            let mut ring = a.flatten(geometry::TOLERANCE);
            ring.extend(a.sweep().map(|s| Point::new(s.cx.round() as Nm, s.cy.round() as Nm)));
            ShapeKind::Polygon(vec![ring])
        }
        ShapeKind::Bezier(_) => {
            let lines = drawn(kind.clone(), 1, LineStyle::Solid, Fill::None).into_iter();
            let ring = lines.filter_map(|s| if let Solid::Line { a, .. } = s { Some(a) } else { None });
            ShapeKind::Polygon(vec![ring.collect()])
        }
        kind => kind.clone(),
    };
    let solid = fill == Fill::Solid;
    let mut out = drawn(area, if solid { 0 } else { width }, LineStyle::Solid, fill);
    out.retain(|s| !solid || !matches!(s, Solid::Line { a, b, .. } if a != b));
    out
}

fn outline(kind: ShapeKind, width: Nm, style: LineStyle) -> Vec<Solid> {
    let ShapeKind::Polygon(rings) = kind else {
        return drawn(kind, width, style, Fill::None);
    };
    // A filled outline does not close itself, just as in KiCad.
    let lines = rings.iter().flat_map(|r| r.windows(2));
    let lines = lines.map(|w| ShapeKind::Line { start: w[0], end: w[1] });
    lines.flat_map(|line| drawn(line, width, style, Fill::None)).collect()
}
