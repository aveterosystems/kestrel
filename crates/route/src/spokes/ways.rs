//! The places where a spoke can lead out of a pad: lines square to its sides, side by side, where none of these has room
//! those at 45 degrees to them, and then the turns between.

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
/// So many turns between the eighths are tried.
const BETWEEN: usize = 6;

/// The widest track for a spoke, and of those the shortest. With the pad as it was `before` room was made, it is one
/// where there was no spoke then, whether the area has one there by now or not.
pub(super) fn best(site: &Site, laid: &[Track], before: Option<&Site>) -> Option<Track> {
    let (straight, others): (Vec<usize>, Vec<usize>) = (0..8 * BETWEEN).partition(|turn| turn % (2 * BETWEEN) == 0);
    let (slanted, between) = others.into_iter().partition(|turn| turn % BETWEEN == 0);
    [straight, slanted, between]
        .iter()
        .find_map(|turns| widest(site, lines(site, turns), laid, before))
}

fn widest(site: &Site, mut lines: Vec<Line>, laid: &[Track], before: Option<&Site>) -> Option<Track> {
    lines.sort_by_key(|line| line.aside.abs());
    site.widths.iter().find_map(|&width| {
        let pen = Pen {
            net: site.net,
            width,
            layer: site.layer,
        };
        let mut room = Room::new(site.world.clone(), Tool::Track(pen), Corners::FortyFive);
        let ways = lines.iter().flat_map(|line| line.ways(site, width, before));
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

/// What is in the way of a spoke at each place round the pad where there is none, if that is all that is. The numbers
/// are those of the world.
pub(super) fn in_the_way(site: &Site) -> Vec<Vec<u32>> {
    let mut found = Vec::new();
    let turns: Vec<usize> = (0..8).map(|n| n * BETWEEN).collect();
    let widest = site.widths.first().into_iter().chain(site.widths.last());
    for &width in widest {
        let pen = Pen {
            net: site.net,
            width,
            layer: site.layer,
        };
        let mut room = Room::new(site.world.clone(), Tool::Track(pen), Corners::FortyFive);
        for line in lines(site, &turns) {
            for past in [width, 3 * width] {
                let Some((start, end)) = line.wanted(site, width, past) else {
                    continue;
                };
                let hits = room.too_close(start, end);
                if !hits.is_empty() {
                    found.push(hits);
                }
            }
        }
    }
    found.iter_mut().for_each(|hits| hits.sort_unstable());
    found.sort();
    found.dedup();
    found
}

/// A line past the middle of a pad.
struct Line {
    from: Point,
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

fn lines(site: &Site, turns: &[usize]) -> Vec<Line> {
    let reach = site.reach();
    let angle = |&n: &usize| (site.angle + 45.0 * n as f64 / BETWEEN as f64).to_radians();
    let lines = turns.iter().map(angle).flat_map(|angle| {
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

    /// The first step whose whole width is on the pad. In a via it would end off its middle, which KiCad finds fault with
    /// (`track_not_centered_on_via`).
    fn start(&self, site: &Site, width: Nm) -> Option<Nm> {
        let steps = site.reach() / STEP + 1;
        let is_on_pad = |n: &Nm| self.is_on_pad(site, width, *n);
        (0..=steps).chain((1..=steps).map(|n| -n)).find(is_on_pad)
    }

    fn is_on_pad(&self, site: &Site, width: Nm, n: Nm) -> bool {
        let is_in_via = || site.vias.iter().any(|(_, via)| via.contains(self.at(n)));
        self.across(n, width).iter().all(|&at| site.copper.contains(at)) && !is_in_via()
    }

    /// The first step outside.
    fn leaves(&self, outline: &Outline, from: Nm) -> Nm {
        (from..).find(|&n| !outline.contains(self.at(n))).unwrap_or(from)
    }

    /// From the pad to so far past the gap, where a spoke would be if nothing were in its way. `None` where one is.
    fn wanted(&self, site: &Site, width: Nm, past: Nm) -> Option<(Point, Point)> {
        let start = self.start(site, width)?;
        let halfway = self.leaves(&site.halfway, start);
        if self.across(halfway, width).iter().any(|&at| site.is_filled(at)) {
            return None;
        }
        Some((
            self.at(start),
            self.at(self.leaves(&site.beyond, halfway) + past / STEP),
        ))
    }

    /// The spoke along this line, if its whole width leaves the pad, passes the gap beside every other spoke, and comes
    /// to copper. It starts well inside the pad, or as near to the edge as it can where something is beside the pad.
    fn ways(&self, site: &Site, width: Nm, before: Option<&Site>) -> impl Iterator<Item = Way> + use<> {
        let way = |start: Nm| {
            let edge = self.leaves(&site.copper, start);
            let halfway = self.leaves(&site.halfway, edge);
            let has_spoke = |site: &Site| self.across(halfway, width).iter().any(|&at| site.is_filled(at));
            if has_spoke(before.unwrap_or(site)) {
                return None;
            }
            let is_filled = |n: &Nm| self.across(*n, width).iter().all(|&at| site.is_filled(at));
            let end = (self.leaves(&site.beyond, halfway)..=edge + REACH / STEP).find(is_filled)?;
            Some((self.at(halfway), self.at(end)))
        };
        let first = self.start(site, width);
        let last = first.and_then(|first| (first..).take_while(|&n| self.is_on_pad(site, width, n)).last());
        let found = first.and_then(way);
        let starts = [first, last].map(|n| n.map(|n| self.at(n)));
        let ways = starts.into_iter().flatten();
        ways.filter_map(move |start| found.map(|(halfway, end)| Way { start, halfway, end }))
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
/// its own, or end off the middle of a via. A pad in the same place, a via that the pad lies on and a track that only
/// leads there are no other copper.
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
            ItemId::Via(n) if site.vias.iter().any(|(via, _)| *via == n) => copper().contains(way.end),
            ItemId::Track(n) if site.is_within(n) => false,
            _ => copper().touches(&outline),
        }
    })
}

fn times((x, y): (f64, f64), by: Nm) -> Point {
    Point::new((x * by as f64).round() as Nm, (y * by as f64).round() as Nm)
}
