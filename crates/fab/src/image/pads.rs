//! What a pad looks like on each layer.
//!
//! Margins follow PlotStandardLayer in KiCad's pcbnew/plot_board_layers.cpp, and
//! PAD::GetSolderMaskExpansion and PAD::GetSolderPasteMargin in pcbnew/pad.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::f64::consts::PI;

use ecad_model::{Board, LayerKind, Limits, Nm, Pad, PadKind, PadShape, Placement, Point, Polygon, Shape};

use super::aperture::{self, Aperture, Disc};
use super::{Ink, areas, shapes};

pub(crate) fn centre(pad: &Pad, place: &Placement) -> Point {
    place.apply(pad.at) + pad.offset.rotated(pad.angle)
}

pub(crate) fn is_on_copper(pad: &Pad, board: &Board) -> bool {
    board.copper().any(|l| pad.layers.contains(l))
}

/// Whether the hole takes away all of the pad's copper.
pub(crate) fn is_bare_hole(pad: &Pad) -> bool {
    pad.kind == PadKind::Unplated
        && matches!(pad.shape, PadShape::Circle | PadShape::Oval)
        && pad.drill.is_some_and(|(w, h)| w >= pad.size.0 && h >= pad.size.1)
}

/// How much larger than the copper a pad is on this kind of layer, on each side in x and y.
pub(crate) fn margin(pad: &Pad, kind: LayerKind, board: &Board) -> (Nm, Nm) {
    let copper = is_on_copper(pad, board);
    match kind {
        // The board lists no copper for a bare hole, where its file does.
        LayerKind::Mask if copper || is_bare_hole(pad) => {
            let by = mask_margin(pad, &board.limits);
            (by, by)
        }
        LayerKind::Paste if copper => paste_margin(pad, &board.limits),
        _ => (0, 0),
    }
}

/// How far the mask stays away from a pad. Below zero it lies over the pad's edge.
pub(crate) fn mask_margin(pad: &Pad, limits: &Limits) -> Nm {
    let by = pad.mask_margin.unwrap_or(limits.mask_margin);
    by.max(-pad.size.0.min(pad.size.1) / 2)
}

fn paste_margin(pad: &Pad, limits: &Limits) -> (Nm, Nm) {
    let by = pad.paste_margin.unwrap_or(limits.paste_margin);
    let ratio = pad.paste_ratio.unwrap_or(limits.paste_ratio);
    let side = |size: Nm| {
        let grow = by + (size as f64 * ratio).round() as Nm;
        // A custom pad's size is only that of its anchor.
        match pad.shape {
            PadShape::Custom { .. } => grow,
            _ => grow.max(-size / 2),
        }
    };
    (side(pad.size.0), side(pad.size.1))
}

/// The pad's shape, turned as on the board and `by` larger on each side. `None` when nothing is left.
pub(crate) fn aperture(pad: &Pad, by: (Nm, Nm)) -> Option<Aperture> {
    let size = (pad.size.0 + 2 * by.0, pad.size.1 + 2 * by.1);
    if let PadShape::Custom { rect, parts } = &pad.shape {
        return custom(pad, *rect, parts, by.0);
    }
    if size.0 <= 0 || size.1 <= 0 {
        return None;
    }
    let discs = match &pad.shape {
        PadShape::Circle => return Some(Aperture::circle(size.0)),
        PadShape::Oval => rounded(size, size.0.min(size.1) / 2),
        PadShape::Rect => rounded(size, by.0.max(0)),
        PadShape::RoundRect { ratio } if by.0 == by.1 => rounded(size, corner(pad.size, *ratio) + by.0),
        PadShape::RoundRect { ratio } => rounded(size, corner(size, *ratio)),
        PadShape::Trapezoid { delta } => return slanted(pad, *delta, by.0),
        PadShape::Chamfered { ratio, round, corners } => {
            return chamfered(pad, size, by, (*ratio, *round), corners);
        }
        PadShape::Custom { .. } => return None,
    };
    Some(Aperture::hull(discs, pad.angle))
}

fn corner(size: (Nm, Nm), ratio: f64) -> Nm {
    (size.0.min(size.1) as f64 * ratio).round() as Nm
}

/// A box around the origin with round corners, from the top left clockwise.
pub(super) fn rounded((w, h): (Nm, Nm), radius: Nm) -> Vec<Disc> {
    let width = (2 * radius).clamp(0, w.min(h));
    let (x, y) = ((w - width) / 2, (h - width) / 2);
    [(-x, -y), (x, -y), (x, y), (-x, y)]
        .map(|(x, y)| Disc {
            at: Point::new(x, y),
            width,
        })
        .to_vec()
}

fn sharp(points: impl IntoIterator<Item = Point>, width: Nm) -> impl Iterator<Item = Disc> {
    points.into_iter().map(move |at| Disc { at, width })
}

fn slanted(pad: &Pad, delta: Point, by: Nm) -> Option<Aperture> {
    let (w, h) = (pad.size.0 / 2, pad.size.1 / 2);
    let (dx, dy) = (delta.x / 2, delta.y / 2);
    let ring = [
        Point::new(-w + dy, -h - dx),
        Point::new(w - dy, -h + dx),
        Point::new(w + dy, h - dx),
        Point::new(-w - dy, h + dx),
    ];
    if by >= 0 {
        return Some(Aperture::hull(sharp(ring, 2 * by), pad.angle));
    }
    let left = areas::offset(&[vec![ring.to_vec()]], by).into_iter().next()?;
    Some(Aperture::hull(sharp(left.into_iter().next()?, 0), pad.angle))
}

fn chamfered(
    pad: &Pad,
    size: (Nm, Nm),
    by: (Nm, Nm),
    (cut, round): (f64, f64),
    corners: &[bool; 4],
) -> Option<Aperture> {
    let swell = if by.0 == by.1 { by.0.max(0) } else { 0 };
    let size = if swell > 0 { pad.size } else { size };
    let short = size.0.min(size.1);
    let (cut, radius) = (corner(size, cut).min(short / 2), corner(size, round).min(short / 2));
    let (mut discs, mut ring) = (vec![], vec![]);
    for (i, disc) in rounded(size, radius).into_iter().enumerate() {
        if corners[i] {
            let pair = cut_corner(i, size, cut);
            ring.extend(pair);
            discs.extend(sharp(pair, 2 * swell));
        } else {
            aperture::fan(&mut ring, &disc, PI + i as f64 * PI / 2.0, PI / 2.0);
            let width = disc.width + 2 * swell;
            discs.push(Disc { width, ..disc });
        }
    }
    // A round corner this wide reaches past the cut one beside it, where a band would be too large.
    let mixed = radius > 0 && corners.contains(&true) && corners.contains(&false);
    if mixed && 2 * radius + cut > short {
        return areas_of(areas::offset(&[vec![ring]], swell), pad.angle);
    }
    Some(Aperture::hull(discs, pad.angle))
}

/// The two ends of a chamfer, clockwise. Corners count from the top left.
fn cut_corner(corner: usize, size: (Nm, Nm), cut: Nm) -> [Point; 2] {
    let (right, below) = (matches!(corner, 1 | 2), corner > 1);
    let (x, y) = (size.0 / 2, size.1 / 2);
    let flip = |v: Nm, far: bool| if far { v } else { -v };
    let side = Point::new(flip(x, right), flip(y - cut, below));
    let end = Point::new(flip(x - cut, right), flip(y, below));
    if corner.is_multiple_of(2) {
        [side, end]
    } else {
        [end, side]
    }
}

fn custom(pad: &Pad, rect: bool, parts: &[Shape], by: Nm) -> Option<Aperture> {
    let anchor = if rect {
        Aperture::hull(rounded(pad.size, 0), 0.0)
    } else {
        Aperture::circle(pad.size.0)
    };
    let mut areas = if pad.size.0 > 0 && pad.size.1 > 0 {
        anchor.outline()
    } else {
        vec![]
    };
    for part in parts {
        areas.extend(shapes::inks(part, &Placement::default()).iter().flat_map(Ink::outline));
    }
    let areas = if by == 0 {
        areas::union(&areas)
    } else {
        areas::offset(&areas, by)
    };
    areas_of(areas, pad.angle)
}

fn areas_of(mut areas: Vec<Polygon>, angle: f64) -> Option<Aperture> {
    let points = areas.iter_mut().flatten().flatten();
    points.for_each(|p| *p = p.rotated(angle));
    (!areas.is_empty()).then_some(Aperture::Areas(areas))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::areas::twice_area;
    use ecad_model::{LayerSet, MM, NetId};

    fn pad(shape: PadShape) -> Pad {
        Pad {
            number: "1".into(),
            kind: PadKind::Smd,
            shape,
            at: Point::ZERO,
            angle: 0.0,
            size: (2_000_000, 1_000_000),
            offset: Point::ZERO,
            drill: None,
            layers: LayerSet::default(),
            net: NetId::NONE,
            function: None,
            mask_margin: None,
            paste_margin: None,
            paste_ratio: None,
            clearance: None,
            joining: Default::default(),
            src: None,
        }
    }

    /// Square millimetres.
    fn size(shape: PadShape, by: Nm) -> f64 {
        let Some(shape) = aperture(&pad(shape), (by, by)) else {
            return 0.0;
        };
        let rings = shape.outline().concat();
        rings.iter().map(|r| twice_area(r)).sum::<i128>() as f64 / 2e12
    }

    #[test]
    fn each_shape_has_its_exact_area_with_and_without_a_margin() {
        // A shape grown by m gains its edge times m and a disc of radius m.
        let grown = |area: f64, edge: f64, m: f64| area + edge * m + PI * m * m;
        let corner = |r: f64| (4.0 - PI) * r * r;
        let cut = |round: f64| PadShape::Chamfered {
            ratio: 0.2,
            round,
            corners: [true, false, false, true],
        };
        let round_rect = 2.0 - corner(0.25);
        let round_edge = 6.0 - 2.0 + PI * 0.5;
        let cut_edge = 6.0 - 0.8 + 0.4 * 2f64.sqrt();
        let wide = 2.0 - 0.04 - corner(0.5) / 2.0;
        let wide_edge = cut_edge - 2.0 + PI * 0.5;
        for (shape, area, edge) in [
            (PadShape::Rect, 2.0, 6.0),
            (PadShape::Oval, 1.0 + PI / 4.0, 2.0 + PI),
            (PadShape::RoundRect { ratio: 0.25 }, round_rect, round_edge),
            (cut(0.0), 1.96, cut_edge),
            (cut(0.5), wide, wide_edge),
        ] {
            for (by, exact) in [(0, area), (100_000, grown(area, edge, 0.1))] {
                let found = size(shape.clone(), by);
                assert!((found - exact).abs() < 3e-3, "{shape:?} {by}: {found} {exact}");
            }
        }
    }

    #[test]
    fn a_margin_below_zero_can_take_everything() {
        assert_eq!(size(PadShape::Rect, -500_000), 0.0);
        let delta = Point::new(0, 500_000);
        let slanted = size(PadShape::Trapezoid { delta }, -100_000);
        assert!(slanted > 1.3 && slanted < 1.45, "{slanted}");
    }

    #[test]
    fn a_bare_hole_has_no_copper() {
        let mut p = pad(PadShape::Circle);
        (p.kind, p.size, p.drill) = (PadKind::Unplated, (MM, MM), Some((MM, MM)));
        assert!(is_bare_hole(&p));
        p.size = (2 * MM, 2 * MM);
        assert!(!is_bare_hole(&p));
    }
}
