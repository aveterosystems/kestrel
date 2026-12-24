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
    let turn = |a: &Arc3| Arc3 {
        start: go(a.start),
        mid: go(a.mid),
        end: go(a.end),
    };
    let kind = match &s.kind {
        ShapeKind::Line { start, end } => ShapeKind::Line {
            start: go(*start),
            end: go(*end),
        },
        ShapeKind::Arc(a) => ShapeKind::Arc(turn(a)),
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
            ShapeKind::Polygon(rings.iter().map(|r| r.iter().map(|&p| go(p)).collect()).collect())
        }
        ShapeKind::Bezier(points) => ShapeKind::Bezier(points.map(&go)),
    };
    let colour = s.colour.map_or(line, |c| own(c, false)) | faded;
    let drawn = |kind: ShapeKind, width: Nm, style: LineStyle, fill: Fill| {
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
    };
    let width = if s.width == 0 { PEN } else { s.width };
    let mut hits = vec![];
    let filled = match s.fill {
        SchFill::None => None,
        SchFill::Outline => Some((Level::Line, colour, Fill::Solid)),
        SchFill::Background => Some((Level::Fill, Shade::Body as u32 | faded, Fill::Solid)),
        SchFill::Colour(c) => Some((Level::Fill, own(c, true) | faded, Fill::Solid)),
        SchFill::Pattern(f) => Some((Level::Line, colour, f)),
    };
    if let Some((level, colour, fill)) = filled {
        let area = match &kind {
            // KiCad fills an arc as a slice of cake.
            ShapeKind::Arc(a) => {
                let mut ring = a.flatten(geometry::TOLERANCE);
                ring.extend(a.sweep().map(|s| Point::new(s.cx.round() as Nm, s.cy.round() as Nm)));
                ShapeKind::Polygon(vec![ring])
            }
            ShapeKind::Bezier(_) => {
                let ends = drawn(kind.clone(), 1, LineStyle::Solid, Fill::None).into_iter();
                let ring = ends.filter_map(|s| if let Solid::Line { a, .. } = s { Some(a) } else { None });
                ShapeKind::Polygon(vec![ring.collect()])
            }
            k => k.clone(),
        };
        let mut area = drawn(
            area,
            if fill == Fill::Solid { 0 } else { width },
            LineStyle::Solid,
            fill,
        );
        // Only the hatching itself. The outline comes below.
        area.retain(|s| fill != Fill::Solid || !matches!(s, Solid::Line { a, b, .. } if a != b));
        p.add(level, LINE, colour, 0, &area);
        hits.extend(area);
    }
    if s.width >= 0 {
        // A filled outline does not close itself, just as in KiCad.
        let lines = match kind {
            ShapeKind::Polygon(rings) => rings
                .iter()
                .flat_map(|r| r.windows(2))
                .map(|w| ShapeKind::Line { start: w[0], end: w[1] })
                .flat_map(|k| drawn(k, width, s.style, Fill::None))
                .collect(),
            k => drawn(k, width, s.style, Fill::None),
        };
        p.add(Level::Line, LINE, colour, 0, &lines);
        hits.extend(lines);
    }
    hits
}
