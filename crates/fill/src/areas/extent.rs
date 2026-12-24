//! How far an area may reach: its outline with smoothed corners, within the board.
//!
//! Ported from `ZONE::BuildSmoothedPoly` in KiCad's `pcbnew/zone.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::borrow::Cow;

use ecad_model::LayerId;

use super::{Area, Areas};
use crate::outline::TOLERANCE;
use crate::region::{Corner, Region};
use ecad_model::Corners;

/// Where an area's copper starts out from, and where it has to end.
pub(crate) struct Extent {
    /// Reaches a little into areas of the same net, so that nothing is lost at the join when thin
    /// copper is taken away.
    pub start: Region,
    pub limit: Region,
}

/// `edge` is the board's own shape, if it has one.
pub(crate) fn extent(area: &Area, areas: &Areas, layer: LayerId, edge: Option<&Region>, outside: bool) -> Extent {
    let outline = &area.outline;
    let smoothed = |r: Region| match area.zone.pour.corners {
        _ if area.zone.teardrop => r,
        Corners::Sharp => r,
        Corners::Chamfer(size) => r.chamfered(size),
        Corners::Fillet(radius) => r.filleted(radius, TOLERANCE),
    };
    let outside = outside && area.zone.pour.corners != Corners::Sharp && !area.zone.teardrop;
    let most = match outside {
        true => Cow::Owned(smoothed(outline.clone()).with(outline)),
        false => Cow::Borrowed(outline),
    };
    // Corners where two areas of a net meet stay as they are.
    let mut joined = joined_outlines(area, areas, layer);
    if let Some(edge) = edge {
        joined = joined.within(edge);
    }
    let mut apron = most.grown(area.zone.min_width, Corner::Round, TOLERANCE);
    if !outside {
        apron = apron.within(&joined);
    }
    let smooth = smoothed(joined);
    Extent {
        start: smooth.within(&apron),
        limit: smooth.within(&most),
    }
}

/// The outline with those of areas of the same net that it runs into.
fn joined_outlines(area: &Area, areas: &Areas, layer: LayerId) -> Region {
    let near = areas.others(area, layer, area.bounds.grown(1000));
    let near = near.filter(|o| o.id.footprint().is_none() && o.is_filled() && !o.zone.teardrop);
    let (same, others): (Vec<&Area>, Vec<&Area>) = near.partition(|o| o.has_net_of(area));
    let mut joined = area.outline.clone();
    for next in same.into_iter().filter(|o| area.meets(o)) {
        // One that is walled off by areas of other nets stands alone.
        let walls = others
            .iter()
            .filter(|o| o.goes_before(next) && o.bounds.intersects(&next.bounds));
        let walls: Vec<_> = walls.flat_map(|o| o.outline.rings.iter().cloned()).collect();
        if walls.is_empty() || !area.outline.without(&walls).is_empty() {
            joined = joined.with(&next.outline);
        }
    }
    joined
}
