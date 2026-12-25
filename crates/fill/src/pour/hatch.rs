//! A grid in place of solid copper.
//!
//! Ported from `addHatchFillTypeOnZone` and `buildHatchZoneThermalRings` in KiCad's
//! `pcbnew/zone_filler.cpp`.
//! Copyright (C) 2014-2017 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use ecad_model::{MM, Nm, Point, Rect};

use super::joins::Joins;
use super::{SLACK, Site};
use ecad_rules::Item;

use crate::items::{pad_middle, pad_outline};
use crate::outline::{Ring, TOLERANCE, circle, circle_inside};
use crate::region::{Corner, Locator, Region, ring_area, turned_out};
use ecad_model::{Hatch, Smoothing};

/// Smoothing below this cannot be seen, and below the other only a chamfer is worth its points.
const SMALLEST_SMOOTHING: Nm = MM / 50;
const SMALLEST_FILLET: Nm = MM / 25;

/// A band round each pad with spokes, for the grid to hold on to.
pub(super) fn rings(site: &Site, joins: &Joins, start: &Region) -> Region {
    let mut bands = Vec::new();
    for spoked in joins.spoked.iter().filter(|s| s.width >= site.area.zone.min_width) {
        let (inner, outer) = (spoked.gap, spoked.gap + spoked.width);
        let round = |centre, radius: Nm| {
            let outside = turned_out([circle(centre, (radius + outer) as f64, 0)]);
            let inside = turned_out([circle_inside(centre, (radius + inner) as f64)]);
            Region { rings: outside }.without(&inside)
        };
        let band = match spoked.entry.item {
            Item::Via(via) => round(via.at, via.size_on(site.layer) / 2),
            Item::Pad(footprint, pad) => match pad.on(site.layer) {
                pad if super::spokes::is_round(&pad) => round(pad_middle(footprint, &pad), pad.size.0 / 2),
                pad => {
                    Region::union(&pad_outline(footprint, &pad, outer)).without(&pad_outline(footprint, &pad, inner))
                }
            },
            _ => continue,
        };
        bands.extend(band.rings);
    }
    Region::union(&bands).within(start)
}

/// Cuts the holes of the grid out of copper that has been shrunk by half its smallest width.
///
/// A hole that would leave one of `protected` standing alone is not cut.
pub(super) fn hatched(site: &Site, hatch: &Hatch, copper: Region, protected: &Region) -> Region {
    let min_width = site.area.zone.min_width;
    // A whole micron more than the least, because of rounding in files with fewer places.
    let step = hatch.width.max(min_width + SLACK) + hatch.gap;
    if copper.is_empty() || step <= 0 || hatch.gap <= 0 {
        return copper;
    }
    let whole = square(hatch.gap + min_width);
    let smallest = ring_area(&whole) * hatch.smallest_hole;
    let (hole, tolerance) = smoothed_hole(hatch, whole, min_width);
    let usual = site.scene.rules.settings().hatch_offsets.get(&site.layer);
    let shift = hatch.offsets.get(&site.layer).or(usual).copied().unwrap_or_default();
    let holes = Region::union(&grid(&copper, hatch.angle, step, &hole, shift));
    // The copper is already shrunk by half the smallest width, so only the rest is left to do.
    let web = (hatch.width - min_width).max(tolerance * 2);
    let holes = holes
        .within(&copper.grown(-web, Corner::Cut, tolerance))
        .within(&site.area.outline.grown(-min_width, Corner::Cut, tolerance));
    copper.without(&worth_cutting(holes, smallest, protected))
}

fn square(side: Nm) -> Ring {
    [(0, 0), (side, 0), (side, side), (0, side)]
        .map(|(x, y)| Point::new(x, y))
        .to_vec()
}

/// One hole with its corners smoothed, and how closely curves are followed.
fn smoothed_hole(hatch: &Hatch, whole: Ring, min_width: Nm) -> (Ring, Nm) {
    let wanted = (hatch.gap as f64 * hatch.smoothed / 2.0).round() as Nm;
    if hatch.smoothing == Smoothing::None || wanted <= SMALLEST_SMOOTHING {
        return (whole, TOLERANCE);
    }
    let size = (wanted + min_width / 2).min(hatch.gap / 2);
    let tolerance = (TOLERANCE * 2).max(size / 20);
    let whole = Region { rings: vec![whole] };
    let (smooth, tolerance) = match hatch.smoothing {
        Smoothing::Fillet if wanted >= SMALLEST_FILLET => (whole.filleted(size, tolerance), tolerance),
        Smoothing::FineFillet if wanted >= SMALLEST_FILLET => (whole.filleted(size, tolerance / 2), tolerance / 2),
        _ => (whole.chamfered(size), tolerance),
    };
    (smooth.rings.into_iter().next().unwrap_or_default(), tolerance)
}

/// The hole again and again over the whole of the copper.
fn grid(copper: &Region, angle: f64, step: Nm, hole: &Ring, shift: Point) -> Vec<Ring> {
    let upright = copper.rings.iter().flatten().map(|p| p.rotated(-angle));
    let bounds = Rect::around(upright);
    // Counted from the board's origin, so that two areas side by side have one grid.
    let first = |least: Nm| least - least % step - step;
    let along = |from: Nm, to: Nm| {
        (0..)
            .map(move |n| first(from) + n * step)
            .take_while(move |&at| at <= to)
    };
    let shift = Point::new(shift.x % step, shift.y % step);
    let corners = along(bounds.min.x, bounds.max.x)
        .flat_map(|x| along(bounds.min.y, bounds.max.y).map(move |y| Point::new(x, y)));
    let holes = corners.map(|corner| hole.iter().map(|&p| (p + corner).rotated(angle) + shift).collect());
    turned_out(holes)
}

/// Leaves out holes that the edge has cut too small, and those round the whole of a ring.
fn worth_cutting(holes: Region, smallest: f64, protected: &Region) -> Vec<Ring> {
    let outlines = protected.rings.iter().filter(|r| ring_area(r) > 0.0);
    let guarded: Vec<(Rect, &Ring)> = outlines.map(|r| (Rect::around(r.iter().copied()), r)).collect();
    let cuts_off = |hole: &Ring| {
        let bounds = Rect::around(hole.iter().copied());
        let mut inside = guarded
            .iter()
            .filter(|(r, _)| bounds.contains(r.min) && bounds.contains(r.max));
        inside.any(|(_, ring)| {
            let edge = Locator::new(std::slice::from_ref(hole));
            ring.iter().all(|&p| edge.contains(p))
        })
    };
    let pieces = holes.pieces().into_iter();
    let kept = pieces.filter(|p| {
        let outside = &p.rings[0];
        ring_area(outside) >= smallest && !cuts_off(outside)
    });
    kept.flat_map(|p| p.rings).collect()
}
