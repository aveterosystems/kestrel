//! The places where a spoke can lead out of a pad: straight lines at every eighth of a turn of the pad, side by side.

use ecad_model::{Nm, Point, Track};
use ecad_rules::{
    ItemId,
    shape::{self, Outline},
};

use super::is_beside;
use super::site::{REACH, Site};
use crate::room::Room;
use crate::shape::Corners;
use crate::tool::{Pen, Tool};

/// How far apart lines and places on them are.
const STEP: Nm = 50_000;

/// The widest track for a spoke, and of those the shortest.
pub(super) fn best(site: &Site, laid: &[Track]) -> Option<Track> {
    let mut lines = lines(site);
    lines.sort_by_key(|line| line.aside.abs());
    site.widths.iter().find_map(|&width| {
        let pen = Pen {
            net: site.net,
            width,
            layer: site.layer,
        };
        let mut room = Room::new(site.world.clone(), Tool::Track(pen), Corners::FortyFive);
        let ways = lines.iter().filter_map(|line| line.way(site, width));
        let ways = ways.filter(|way| {
            let outside = pen.leg(way.halfway, way.end);
            room.is_clear(way.start, way.end)
                && !meets_own(site, way, &outside)
                && laid.iter().all(|other| is_beside(site.world, &outside, other))
        });
        let shortest = ways.min_by_key(|way| way.halfway.distance(way.end) as Nm);
        shortest.map(|way| pen.leg(way.start, way.end))
    })
}

/// A line past the middle of a pad.
struct Line {
    from: Point,
    /// Degrees, and the way that is.
    along: (f64, f64),
    /// How far beside the middle it is.
    aside: Nm,
}

/// A spoke along a line.
struct Way {
    /// In the pad.
    start: Point,
    /// Halfway across the gap, from where on it has to be apart from all others.
    halfway: Point,
    /// In the copper of the area.
    end: Point,
}

fn lines(site: &Site) -> Vec<Line> {
    let reach = site.reach();
    let turns = (0..8).map(|n| (site.angle + 45.0 * n as f64).to_radians());
    let lines = turns.flat_map(|angle| {
        let along = (angle.cos(), angle.sin());
        (-reach / STEP..=reach / STEP).map(move |n| {
            let aside = n * STEP;
            let from = site.middle + times((-along.1, along.0), aside);
            Line { from, along, aside }
        })
    });
    lines.collect()
}

impl Line {
    fn at(&self, n: Nm) -> Point {
        self.from + times(self.along, n * STEP)
    }

    /// The place `n` steps along with those at both edges of a track.
    fn across(&self, n: Nm, width: Nm) -> [Point; 3] {
        let side = times((-self.along.1, self.along.0), width / 2);
        let at = self.at(n);
        [at - side, at, at + side]
    }

    /// The spoke along this line, if its whole width leaves the pad, passes the gap beside every other spoke, and comes
    /// to copper.
    fn way(&self, site: &Site, width: Nm) -> Option<Way> {
        let steps = site.reach() / STEP + 1;
        let is_on_pad = |n: &Nm| self.across(*n, width).iter().all(|&at| site.copper.contains(at));
        let start = (0..=steps).chain((1..=steps).map(|n| -n)).find(is_on_pad)?;
        let leaves = |outline: &Outline, from: Nm| (from..).find(|&n| !outline.contains(self.at(n))).unwrap_or(from);
        let edge = leaves(&site.copper, start);
        let halfway = leaves(&site.halfway, edge);
        let filled = |n: Nm| self.across(n, width).map(|at| site.is_filled(at));
        if filled(halfway).contains(&true) {
            return None;
        }
        let end = (leaves(&site.beyond, halfway)..=edge + REACH / STEP).find(|&n| filled(n) == [true; 3])?;
        Some(Way {
            start: self.at(start),
            halfway: self.at(halfway),
            end: self.at(end),
        })
    }
}

impl Site<'_> {
    /// Half the longest way over the pad.
    fn reach(&self) -> Nm {
        let bounds = self.copper.bounds;
        let far = [bounds.min, bounds.max].map(|corner| corner.distance(self.middle) as Nm);
        far[0].max(far[1])
    }
}

/// Whether what leads out of the pad meets copper of its own net other than the areas, where it would be no spoke of
/// its own, or end off the middle of a via (KiCad's `track_not_centered_on_via`). A pad in the same place is no other.
fn meets_own(site: &Site, way: &Way, outside: &Track) -> bool {
    let (outline, layers) = (shape::track(outside), std::iter::once(outside.layer).collect());
    let near = site.world.near(way.halfway, way.end, outside.width / 2 + 1, layers);
    let mut own = near
        .map(|n| site.world.thing(n))
        .filter(|thing| thing.is_copper_of(site.net));
    own.any(|thing| {
        let copper = || &thing.body(site.world.board()).copper;
        match thing.id {
            ItemId::Zone(_) => false,
            ItemId::Pad(..) if copper().contains(way.start) => false,
            _ => copper().touches(&outline),
        }
    })
}

fn times((x, y): (f64, f64), by: Nm) -> Point {
    Point::new((x * by as f64).round() as Nm, (y * by as f64).round() as Nm)
}
