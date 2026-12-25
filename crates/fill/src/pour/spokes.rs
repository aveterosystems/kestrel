//! The spokes that join a pad to the copper round it.
//!
//! Ported from `buildThermalSpokes` in KiCad's `pcbnew/zone_filler.cpp`.
//! Copyright (C) 2014-2017 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use ecad_model::{Nm, Pad, PadShape, Point, PourStyle, Rect};
use ecad_rules::Item;
use rstar::primitives::GeomWithData;
use rstar::{AABB, RTree};

use super::Site;
use super::joins::{Joins, OVERLAP, Spoked};
use crate::items::{pad_middle, upright_outline};
use crate::outline::{Ring, TOLERANCE, point};
use crate::region::{Corner, Locator, Region, turned_out};

/// A bridge out of a pad. It only stays if there is copper at its end.
struct Spoke {
    /// The middle of its pad.
    from: Point,
    ring: Ring,
    end: Point,
}

/// The copper with every spoke that leads somewhere.
pub(super) fn with_spokes(site: &Site, copper: Region, joins: &Joins, holes: &Region) -> Region {
    let spokes: Vec<Spoke> = joins.spoked.iter().flat_map(|s| spokes_of(site, s)).collect();
    if spokes.is_empty() {
        return copper;
    }
    let mut left = copper.without(&holes.rings);
    if let Some(half) = site.half_width() {
        left = left
            .grown(-half, Corner::Cut, TOLERANCE)
            .grown(half, Corner::Cut, TOLERANCE);
    }
    let left = Locator::new(&left.rings);
    let ends = RTree::bulk_load(
        spokes
            .iter()
            .enumerate()
            .map(|(n, s)| GeomWithData::new([s.end.x as f64, s.end.y as f64], n))
            .collect(),
    );
    let inside = |spoke: &Spoke, p: Point| Locator::new(std::slice::from_ref(&spoke.ring)).touches(p, 1.0);
    // Two spokes that end in each other make a bridge between two pads.
    let meets_another = |spoke: &Spoke| {
        let bounds = Rect::around(spoke.ring.iter().copied()).grown(1);
        let corner = |p: Point| [p.x as f64, p.y as f64];
        let near = ends.locate_in_envelope(AABB::from_corners(corner(bounds.min), corner(bounds.max)));
        // Two pads in the same place are no bridge.
        near.map(|end| end.data)
            .filter(|&other| spokes[other].from != spoke.from)
            .any(|other| inside(spoke, spokes[other].end) && inside(&spokes[other], spoke.end))
    };
    let kept = spokes.iter().filter(|s| left.touches(s.end, 1.0) || meets_another(s));
    let kept = turned_out(kept.map(|s| s.ring.clone()));
    copper.with(&Region { rings: kept })
}

/// Four spokes, a quarter of a turn apart.
fn spokes_of(site: &Site, spoked: &Spoked) -> Vec<Spoke> {
    let zone = site.area.zone;
    if spoked.width < zone.min_width {
        return Vec::new();
    }
    let web = match &site.area.zone.pour.style {
        PourStyle::Hatched(hatch) => hatch.width,
        PourStyle::Solid => zone.min_width,
    };
    // Half a web further, because that much is taken off when thin copper is removed.
    let past = spoked.gap + OVERLAP + web / 2;
    let (half, round, angle, turn, middle) = match spoked.entry.item {
        Item::Pad(footprint, pad) => {
            let pad = pad.on(site.layer);
            let angle = spoked.angle.unwrap_or_else(|| usual_angle(&pad));
            let (half, shift) = box_round(&pad);
            let middle = pad_middle(footprint, &pad) + shift.rotated(pad.angle);
            (half, is_round(&pad), angle, pad.angle, middle)
        }
        Item::Via(via) => {
            let half = via.size_on(site.layer) / 2;
            ((half, half), true, 0.0, 0.0, via.at)
        }
        _ => return Vec::new(),
    };
    let half = ((half.0 + past) as f64, (half.1 + past) as f64);
    let quarters = [0.0, 90.0, 180.0, 270.0].into_iter();
    // The box round a disc is too large for slanting spokes, so they are made straight and turned.
    let (built, turned) = if round { (0.0, angle) } else { (angle, 0.0) };
    quarters
        .map(|quarter| spoke(half, built + quarter, spoked.width / 2))
        .map(|s| {
            let place = |p: Point| p.rotated(turned).rotated(turn) + middle;
            Spoke {
                from: middle,
                end: place(s.end),
                ring: s.ring.into_iter().map(place).collect(),
            }
        })
        .collect()
}

pub(super) fn is_round(pad: &Pad) -> bool {
    match pad.shape {
        PadShape::Circle => true,
        PadShape::Oval => pad.size.0 == pad.size.1,
        _ => false,
    }
}

/// Corner to corner in round pads, so that spokes do not run into the tracks between them.
fn usual_angle(pad: &Pad) -> f64 {
    match pad.shape {
        PadShape::Circle | PadShape::Custom { rect: false, .. } => 45.0,
        _ => 90.0,
    }
}

/// Half the width and height of the box round a pad that is not turned, and the middle of that box,
/// which in a custom pad may be far from the pad's own.
fn box_round(pad: &Pad) -> ((Nm, Nm), Point) {
    match pad.shape {
        PadShape::Custom { .. } | PadShape::Trapezoid { .. } => {
            let Rect { min, max } = Rect::around(upright_outline(pad, 0).into_iter().flatten());
            let middle = Point::new((min.x + max.x) / 2, (min.y + max.y) / 2);
            (((max.x - min.x) / 2, (max.y - min.y) / 2), middle)
        }
        _ => ((pad.size.0 / 2, pad.size.1 / 2), Point::ZERO),
    }
}

/// From the middle of a box to its edge at an angle, `width` wide on each side.
fn spoke(half: (f64, f64), angle: f64, width: Nm) -> Spoke {
    let width = width as f64;
    let (dx, dy) = match angle.rem_euclid(360.0) {
        0.0 => (1.0, 0.0),
        90.0 => (0.0, 1.0),
        180.0 => (-1.0, 0.0),
        270.0 => (0.0, -1.0),
        a => (a.to_radians().cos(), a.to_radians().sin()),
    };
    // It ends on whichever side it meets first, cut along that side.
    let (to_x, to_y) = (half.0 / f64::abs(dx), half.1 / f64::abs(dy));
    let (side, length) = if to_x < to_y {
        (point(0.0, width / dx), to_x)
    } else {
        (point(width / dy, 0.0), to_y)
    };
    let end = point(dx * length, dy * length);
    Spoke {
        from: Point::ZERO,
        ring: vec![side, -side, end - side, end, end + side],
        end,
    }
}
