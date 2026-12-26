//! How the copies hold together: tabs across the gaps with rows of small holes where they meet a copy, or V-score
//! lines between copies that touch.
//!
//! The sizes are KiKit's usual ones: tabs 3 mm wide, holes of 0.5 mm 0.8 mm apart, centred on the board's edge.

use ecad_model::{Nm, Point, Polygon, Rect, mm};

use crate::layout::Grid;

/// How wide a tab is.
const TAB: Nm = 3_000_000;
/// How far a tab reaches into what it joins, so that the areas overlap.
const OVERLAP: Nm = 100_000;
/// The furthest a tab looks past the gap for the edge of a copy that is not a rectangle.
const REACH: Nm = 5_000_000;
/// The holes along the edge, unless the board's rules ask for larger holes or more room between them.
const BITE: Nm = 500_000;
const BITE_PITCH: Nm = 800_000;
/// How far a tab may move along its edge, a millimetre at a time, to keep its holes out of the parts' courtyards.
const SHIFT: Nm = 1_000_000;
/// About how far apart tabs are along an edge.
const TABS_APART: f64 = 40.0;

/// What one side of a gap is.
#[derive(Clone, Copy)]
pub(crate) enum Side<'a> {
    /// A copy of the board, by the rings of its outline.
    Copy(&'a [Polygon]),
    /// A rail, by the place of its edge along the tab.
    Rail(Nm),
}

/// Tabs, and the holes that make them break off.
#[derive(Default)]
pub(crate) struct Tabs {
    pub areas: Vec<Polygon>,
    /// Each row of holes, by where its holes are.
    pub bites: Vec<Vec<Point>>,
    /// How wide the holes are, and how far apart their middles.
    pub bite: Nm,
    pub pitch: Nm,
    /// Where holes would weaken a part's footing: the boxes of the courtyards of every copy.
    pub keep_out: Vec<Rect>,
    /// Tabs that found no edge to join.
    pub missed: usize,
    /// Tabs whose holes could not be kept out of a courtyard, kept as their edge had no other.
    pub crowded: usize,
    /// Tabs left out for the same reason, as their edge has others.
    pub dropped: usize,
}

impl Tabs {
    /// Holes as large and as far apart as the board's rules ask, at least KiKit's usual ones.
    pub fn new(smallest_hole: Option<Nm>, hole_to_hole: Option<Nm>, keep_out: Vec<Rect>) -> Self {
        let bite = smallest_hole.unwrap_or(0).max(BITE);
        Self {
            bite,
            pitch: (bite + hole_to_hole.unwrap_or(0)).max(BITE_PITCH - BITE + bite),
            keep_out,
            ..Self::default()
        }
    }

    /// Tabs across a gap, between what is before it and what is after it.
    pub fn across(&mut self, gap: Gap, sides: [Side; 2]) {
        let length = (gap.along.1 - gap.along.0) as f64 / 1e6;
        let count = (length / TABS_APART).round().clamp(1.0, 8.0) as i64;
        let room = (gap.along.1 - gap.along.0) / (2 * count);
        let mut found = vec![];
        for i in 0..count {
            let at = gap.along.0 + (gap.along.1 - gap.along.0) * (2 * i + 1) / (2 * count);
            match self.free(gap, at, room, sides) {
                Some(tab) => found.push(tab),
                None => self.missed += 1,
            }
        }
        let any_clear = found.iter().any(|(_, _, crowded)| !crowded);
        for (area, bites, crowded) in found {
            if crowded && any_clear {
                self.dropped += 1;
                continue;
            }
            self.crowded += usize::from(crowded);
            self.areas.push(area);
            self.bites.extend(bites);
        }
    }

    /// The tab nearest `at`, within `room` of it, whose holes are out of every courtyard, or else the first that
    /// joins anything, which is then crowded.
    fn free(&self, gap: Gap, at: Nm, room: Nm, sides: [Side; 2]) -> Option<(Polygon, Vec<Vec<Point>>, bool)> {
        let steps = (room - TAB / 2).max(0) / SHIFT;
        let shifts = (0..=steps).flat_map(|i| [i * SHIFT, -i * SHIFT]).skip(1);
        let mut first = None;
        for shift in shifts {
            let Some((area, bites)) = self.tab(gap, at + shift, sides) else {
                continue;
            };
            if !bites.iter().flatten().any(|hole| self.is_kept_out(*hole)) {
                return Some((area, bites, false));
            }
            first.get_or_insert((area, bites, true));
        }
        first
    }

    fn is_kept_out(&self, hole: Point) -> bool {
        let r = self.bite / 2;
        let inside =
            |b: &Rect| hole.x + r > b.min.x && hole.x - r < b.max.x && hole.y + r > b.min.y && hole.y - r < b.max.y;
        self.keep_out.iter().any(inside)
    }

    /// The tab at `at` and its rows of holes, or nothing when it finds no edge to join.
    fn tab(&self, gap: Gap, at: Nm, sides: [Side; 2]) -> Option<(Polygon, Vec<Vec<Point>>)> {
        let centre = gap.point(gap.middle, at);
        let reach = |side: Side, sign: i64| match side {
            Side::Copy(rings) => hit(rings, centre, gap.across_x, sign).filter(|d| *d <= REACH),
            Side::Rail(edge) => Some((edge - gap.middle).abs()),
        };
        let reach = [reach(sides[0], -1), reach(sides[1], 1)];
        let [Some(before), Some(after)] = reach else {
            return None;
        };
        let reach = [before, after];
        let low = gap.middle - before - OVERLAP;
        let high = gap.middle + after + OVERLAP;
        let corners = [
            (low, at - TAB / 2),
            (high, at - TAB / 2),
            (high, at + TAB / 2),
            (low, at + TAB / 2),
        ];
        let area = vec![corners.iter().map(|(a, b)| gap.point(*a, *b)).collect()];
        let mut rows = vec![];
        for (k, side) in sides.iter().enumerate() {
            if matches!(side, Side::Copy(_)) {
                let edge = if k == 0 {
                    gap.middle - reach[0]
                } else {
                    gap.middle + reach[1]
                };
                rows.push(self.along(at).map(|b| gap.point(edge, b)).collect());
            }
        }
        Some((area, rows))
    }

    /// Where the holes of one row are along it, about the middle of a tab at `at`.
    fn along(&self, at: Nm) -> impl Iterator<Item = Nm> + use<> {
        let pitch = self.pitch.max(1);
        let count = ((TAB - self.bite) / pitch + 1).max(1);
        let first = at - pitch * (count - 1) / 2;
        (0..count).map(move |i| first + pitch * i)
    }
}

/// A gap between two things, and how it lies.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Gap {
    /// The tabs cross the gap along x, so the gap runs along y.
    pub across_x: bool,
    pub middle: Nm,
    /// Where the gap starts and ends along its length.
    pub along: (Nm, Nm),
}

impl Gap {
    fn point(&self, across: Nm, along: Nm) -> Point {
        if self.across_x {
            Point::new(across, along)
        } else {
            Point::new(along, across)
        }
    }
}

/// Lines to score between copies that touch, and along the rails, past the panel's edge by 3 mm at both ends.
pub(crate) fn scores(grid: &Grid, frame: Rect) -> Vec<(Point, Point)> {
    let past = mm(3.0);
    let all = grid.copies();
    let mut across: Vec<Nm> = (1..grid.rows).map(|r| all.min.y + grid.pitch.y * r as Nm).collect();
    if grid.rails().is_some() {
        across.extend([all.min.y, all.max.y]);
    }
    let down = (1..grid.columns).map(|c| all.min.x + grid.pitch.x * c as Nm);
    let mut out: Vec<(Point, Point)> = across
        .into_iter()
        .map(|y| (Point::new(frame.min.x - past, y), Point::new(frame.max.x + past, y)))
        .collect();
    out.extend(down.map(|x| (Point::new(x, frame.min.y - past), Point::new(x, frame.max.y + past))));
    out
}

/// How far from `from` a ray across the gap first meets the rings, going the way of `sign` (-1 or 1) along x if
/// `along_x`, else along y.
pub(crate) fn hit(rings: &[Polygon], from: Point, along_x: bool, sign: i64) -> Option<Nm> {
    let (across, at) = if along_x { (from.y, from.x) } else { (from.x, from.y) };
    let mut best: Option<Nm> = None;
    for ring in rings.iter().flatten() {
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (a, b) = if along_x {
                ((a.y, a.x), (b.y, b.x))
            } else {
                ((a.x, a.y), (b.x, b.y))
            };
            if (a.0 > across) == (b.0 > across) {
                continue;
            }
            let t = (across - a.0) as f64 / (b.0 - a.0) as f64;
            let meet = a.1 + ((b.1 - a.1) as f64 * t).round() as Nm;
            let distance = (meet - at) * sign;
            if distance >= 0 && best.is_none_or(|d| distance < d) {
                best = Some(distance);
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f64, y: f64, size: f64) -> Polygon {
        vec![vec![
            Point::mm(x, y),
            Point::mm(x + size, y),
            Point::mm(x + size, y + size),
            Point::mm(x, y + size),
        ]]
    }

    #[test]
    fn a_ray_meets_the_nearest_edge_on_its_side() {
        let rings = [square(0.0, 0.0, 10.0)];
        let from = Point::mm(12.0, 5.0);
        assert_eq!(hit(&rings, from, true, -1), Some(mm(2.0)));
        assert_eq!(hit(&rings, from, true, 1), None);
        assert_eq!(hit(&rings, Point::mm(5.0, -1.0), false, 1), Some(mm(1.0)));
    }

    #[test]
    fn a_tab_joins_two_copies_with_holes_on_both_edges() {
        let (left, right) = ([square(0.0, 0.0, 10.0)], [square(12.0, 0.0, 10.0)]);
        let mut tabs = Tabs::new(None, None, vec![]);
        let gap = Gap {
            across_x: true,
            middle: mm(11.0),
            along: (0, mm(10.0)),
        };
        tabs.across(gap, [Side::Copy(&left), Side::Copy(&right)]);
        assert_eq!((tabs.areas.len(), tabs.bites.len(), tabs.missed), (1, 2, 0));
        let xs: Vec<Nm> = tabs.areas[0][0].iter().map(|p| p.x).collect();
        assert_eq!((xs[0], xs[1]), (mm(9.9), mm(12.1)));
        assert_eq!(tabs.bites[0].len(), 4);
        assert_eq!(tabs.bites[0][0], Point::new(mm(10.0), mm(5.0) - BITE_PITCH * 3 / 2));
        // A courtyard over the first place moves the tab along the edge.
        let mut kept = Tabs::new(
            Some(600_000),
            Some(250_000),
            vec![Rect {
                min: Point::mm(9.0, 4.0),
                max: Point::mm(10.5, 6.0),
            }],
        );
        kept.across(gap, [Side::Copy(&left), Side::Copy(&right)]);
        assert_eq!((kept.bite, kept.pitch, kept.crowded), (600_000, 900_000, 0));
        assert!(
            kept.bites[0].iter().all(|p| p.y > mm(6.3) || p.y < mm(3.7)),
            "{:?}",
            kept.bites[0]
        );
        // Nothing to join on one side: the tab is left out.
        tabs.across(gap, [Side::Copy(&left), Side::Copy(&[])]);
        assert_eq!(tabs.missed, 1);
        tabs.across(gap, [Side::Copy(&left), Side::Rail(mm(12.0))]);
        assert_eq!((tabs.areas.len(), tabs.bites.len()), (2, 3));
    }
}
