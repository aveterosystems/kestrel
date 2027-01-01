//! A spoke for a pad with a via of its own: straight on through that via into the area.

use ecad_model::{Nm, Point, Track, Via};

use super::{
    is_beside,
    site::Site,
    ways::{Line, STEP},
};
use crate::{
    room::Room,
    shape::Corners,
    tool::{Pen, Tool},
};

/// How far from the middle of a pad a via is still its own.
const NEAR: f64 = 1_500_000.0;
/// And how far past that via the copper of the area may begin.
const PAST: Nm = 700_000;

/// The track that leads from the pad straight on through a via of its own into the area, where there is room. It may lie
/// in a spoke that the area has there already, as the via is the other way out of the pad.
pub(super) fn own_via(site: &Site, laid: &[Track]) -> Option<Track> {
    let is_own = |via: &&Via| {
        let is_near = via.at.distance(site.middle) <= NEAR;
        via.net == site.net && via.pads.contains(site.layer) && is_near
    };
    let mut own: Vec<&Via> = site.world.board().vias.iter().filter(is_own).collect();
    own.sort_by_key(|via| via.at.distance(site.middle) as Nm);
    let through = |via: &Via, width: Nm| {
        let (start, end) = past(site, via, width)?;
        let pen = Pen {
            net: site.net,
            width,
            layer: site.layer,
        };
        let mut room = Room::new(site.world.clone(), Tool::Track(pen), Corners::FortyFive);
        let track = pen.leg(start, end);
        let has_room = room.is_clear(start, end) && laid.iter().all(|other| is_beside(site.world, &track, other));
        has_room.then_some(track)
    };
    let widths = || site.widths.iter();
    own.into_iter()
        .find_map(|via| widths().find_map(|&width| through(via, width)))
}

/// From the pad along its side through the middle of a via to where a spoke as wide has come out of the gap and the via.
fn past(site: &Site, via: &Via, width: Nm) -> Option<(Point, Point)> {
    let (middle, at) = (site.middle, via.at);
    let beside = [Point::new(middle.x, at.y), Point::new(at.x, middle.y)];
    let start = beside
        .into_iter()
        .find(|&from| from != at && site.copper.contains(from))?;
    let far = start.distance(at);
    let out = at - start;
    let line = Line {
        from: start,
        along: (out.x as f64 / far, out.y as f64 / far),
        aside: 0,
    };
    let ring = far as Nm + via.size_on(site.layer) / 2;
    let first = line.leaves(&site.beyond, 0).max(ring / STEP + 1);
    let is_filled = |n: &Nm| line.across(*n, width).iter().all(|&at| site.is_filled(at));
    let end = (first..=first + PAST / STEP).find(is_filled)?;
    Some((start, line.at(end)))
}
