//! A better way for a stretch, if there is one that is worse in nothing.

use std::collections::BTreeSet;

use ecad_model::{Nm, Point};
use ecad_rules::shape::{Core, Outline, Part};
use ecad_rules::{Constraint, Item, ItemId};

use super::cuts::widely_cut;
use super::exits::{is_straight, straightened};
use super::grid::onto_grid;
use super::grounds::{through, uncovered};
use super::jogs::without_jogs;
use super::joints::Joints;
use super::size::is_on_pad;
use super::stretch::{End, Stretch};
use crate::own::OwnCopper;
use crate::room::Room;
use crate::route::{clearance, only};
use crate::search::Cost;
use crate::shape::{Corners, Heading, Path, on_leg};
use crate::tidy::{price, tidy};

/// Pieces of this length are looked at for how near other things are.
const PIECE: f64 = 500_000.0;
/// What track costs that is as near to something as the rules allow, as a share of its length.
const CROWDED: f64 = 0.25;
/// A new way has to be better by this much of what a plain turn costs, so that smoothing comes to an end.
const LEAST_GAIN: f64 = 0.1;
/// So much further over a gap in an area is within how it's measured.
const HAIR: f64 = 100_000.0;
/// So much longer a stretch may be when it has fewer corners, as a run that goes onto the middle line of a pad can get.
const SIDEWAYS: f64 = 50_000.0;
/// What a slanted way out of a pad costs, in plain turns. Straight out takes one or two more of them.
const SLANTED: f64 = 4.0;
/// So much longer a stretch may be for each pad that it leaves straight then, as a share of the pad's longer half.
const STRAIGHTER: f64 = 1.5;
/// From how many of its places on a branch looks for a better way to its trunk.
const SLIDES: usize = 3;

pub(super) struct Judge<'a> {
    pub own: OwnCopper<'a>,
    pub joints: &'a Joints,
    pub stretch: &'a Stretch,
    /// The room there is without the stretch itself.
    pub room: &'a mut Room,
}

impl Judge<'_> {
    /// The best way that is found, whose ends may have slid along the tracks that they branch off from. `None` when the
    /// stretch is as good as it gets.
    pub fn better(&mut self) -> Option<Vec<Point>> {
        let points = self.stretch.points.clone();
        let old = Path::through(points.iter().copied());
        let mut starts = Vec::new();
        if old.points().len() > 2 || self.slanted(old.points()).iter().any(|end| *end) {
            starts.push((old.points().to_vec(), [false, false]));
        }
        for n in 0..2 {
            let Some(trunk) = self.stretch.ends[n].trunk else {
                continue;
            };
            let line = trunk.map(|piece| self.far_end(piece, n));
            let mut from = old.points().to_vec();
            if n == 1 {
                from.reverse();
            }
            for mut slid in slides(&from, line) {
                if n == 1 {
                    slid.reverse();
                }
                starts.push((slid, [n == 0, n == 1]));
            }
        }
        let own = self.costs(&old);
        let mut most = own - LEAST_GAIN * self.cost().turn;
        let mut best = None;
        for (start, slid) in starts {
            let is_slid = slid != [false, false];
            // The part that is new must have room by itself, as what is there already may break a rule.
            if is_slid && !start.windows(2).all(|leg| self.room.is_clear(leg[0], leg[1])) {
                continue;
            }
            let (before, cost) = (self.before(start[0]), self.cost_to(&start));
            let start = Path::through(start);
            let plain = without_jogs(self.room, start.clone(), before, &cost);
            // Moving off from others can make it longer than it may be, and then it stays as near to them.
            for (start, spare) in [(&start, self.spare()), (&plain, self.spare()), (&plain, 0)] {
                let new = tidy(self.room, start.clone(), before, &cost, spare);
                let new = onto_grid(self.room, new, &old);
                for new in [self.straight(new.clone()), new] {
                    for new in [widely_cut(self.room, &new, self.stretch.pen.width), new] {
                        let costs = self.costs(&new);
                        if costs < most && self.is_allowed(&old, &new, slid) {
                            most = costs;
                            best = Some(new.points().to_vec());
                        }
                    }
                }
            }
        }
        // Tracks that go on in a line are one. The end of another track can cut the line without making it two.
        let legs = old.points().len().saturating_sub(1);
        let is_cut = legs > 0 && old.points().len() < self.stretch.points.len();
        let is_split = is_cut && self.stretch.tracks(self.joints).len() > legs;
        best.or_else(|| is_split.then(|| old.points().to_vec()))
    }

    /// Which of its ends leave a pad slanted.
    fn slanted(&self, points: &[Point]) -> [bool; 2] {
        let back: Vec<Point> = points.iter().rev().copied().collect();
        let [start, end] = &self.stretch.ends;
        [(start, points), (end, &back)].map(|(end, points)| end.pad.is_some_and(|pad| !is_straight(points, pad)))
    }

    /// The path with both of its ends straight out of their pads, where that costs less.
    fn straight(&mut self, path: Path) -> Path {
        let mut path = path;
        for n in 0..2 {
            if self.slanted(path.points())[n]
                && let Some(pad) = self.stretch.ends[n].pad
            {
                let turned = |path: &Path| Path::through(path.points().iter().rev().copied());
                let from = if n == 0 { path.clone() } else { turned(&path) };
                let new = straightened(self.room, &from, pad, self.stretch.pen.width).into_iter();
                let new = new.map(|new| if n == 0 { new } else { turned(&new) });
                let all = std::iter::once(path).chain(new).map(|path| (self.costs(&path), path));
                let best = all.min_by(|a, b| a.0.total_cmp(&b.0));
                path = best.map(|(_, path)| path).unwrap_or_default();
            }
        }
        path
    }

    /// The end of a piece of the trunk that is away from an end of the stretch.
    fn far_end(&self, piece: usize, end: usize) -> Point {
        let at = [self.stretch.points.first(), self.stretch.points.last()][end];
        let [a, b] = self.joints.pieces[piece].ends.map(|knot| self.joints.knots[knot].at);
        if Some(&a) == at { b } else { a }
    }

    /// How much further than asked a track goes from other things when it can.
    fn spare(&self) -> Nm {
        let pen = self.stretch.pen;
        clearance(self.own.world, pen, self.stretch.points[0]).max(pen.width / 2)
    }

    fn cost(&self) -> Cost {
        let pen = self.stretch.pen;
        let [start, end] = &self.stretch.ends;
        Cost {
            start: start.pad,
            end: end.pad,
            ..Cost::new(
                Corners::FortyFive,
                pen.width,
                clearance(self.own.world, pen, self.stretch.points[0]),
            )
        }
    }

    fn cost_to(&self, points: &[Point]) -> Cost {
        let on = self.stretch.ends[1].goes_on_to.zip(points.last().copied());
        Cost {
            leads_on: on.map(|(to, at)| Heading::of(at, to)),
            ..self.cost()
        }
    }

    fn before(&self, start: Point) -> Option<Heading> {
        self.stretch.ends[0].goes_on_to.map(|from| Heading::of(from, start))
    }

    /// Its length, its corners, and how near it is to other things.
    fn costs(&mut self, path: &Path) -> f64 {
        let points = path.points();
        let own = price(points, self.before(points[0]), &self.cost_to(points), true, true);
        let spare = self.spare().max(1);
        let mut crowded = 0.0;
        for (a, b) in path.legs() {
            let long = a.distance(b);
            let count = (long / PIECE).ceil().max(1.0) as Nm;
            let place = |n: Nm| a + Point::new((b - a).x * n / count, (b - a).y * n / count);
            for n in 0..count {
                let left = self.room.spare_beside(place(n), place(n + 1), spare);
                crowded += (1.0 - left / spare as f64) * long / count as f64;
            }
        }
        let slanted = self.slanted(points).into_iter().filter(|end| *end).count();
        own + CROWDED * crowded + SLANTED * slanted as f64 * self.cost().turn
    }

    /// Whether a new way is no longer than the old one or hardly, with no more right angles, over no more gaps in the areas beside
    /// it, through no more areas of other nets, and joined to nothing that the old one wasn't.
    fn is_allowed(&self, old: &Path, new: &Path, slid: [bool; 2]) -> bool {
        let (world, pen) = (self.own.world, self.stretch.pen);
        let of_area = (pen.net, pen.layer);
        let longer = self.may_be_longer(old, new);
        new.points().len() > 1
            && new.length() <= old.length() + longer
            && self.square_corners(new) <= self.square_corners(old)
            && self.meets_arcs(old, new)
            && self.keeps_leg_lengths(new)
            && through(world, of_area, new.points()) <= through(world, of_area, old.points()) + 1.0
            && uncovered(world, pen.layer, new.points()) <= uncovered(world, pen.layer, old.points()) + HAIR + longer
            && self.touched(new, slid).is_subset(&self.touched(old, slid))
    }

    /// By how much a new way may be longer than the old one.
    fn may_be_longer(&self, old: &Path, new: &Path) -> f64 {
        let ends = self.slanted(old.points()).into_iter().zip(self.slanted(new.points()));
        let straighter = ends.zip(&self.stretch.ends).filter(|((old, new), _)| *old && !*new);
        let pads = straighter.filter_map(|(_, end)| end.pad);
        let for_pads: f64 = pads.map(|pad| STRAIGHTER * pad.half.0.max(pad.half.1) as f64).sum();
        let is_simpler = new.points().len() < old.points().len();
        for_pads + if is_simpler { SIDEWAYS } else { 1.0 }
    }

    /// How many corners outside pads turn by a right angle or more, with those to the tracks that it goes on to.
    fn square_corners(&self, path: &Path) -> usize {
        let [start, end] = [path.start(), path.end()];
        let before = start.and_then(|start| self.before(start));
        let on = self.stretch.ends[1]
            .goes_on_to
            .zip(end)
            .map(|(to, at)| Heading::of(at, to));
        let legs = path.legs().map(|(a, b)| (a, Heading::of(a, b)));
        let before = before.zip(start).map(|(way, at)| (at, way));
        let all: Vec<(Point, Heading)> = before.into_iter().chain(legs).chain(end.zip(on)).collect();
        let square = all.windows(2).filter(|pair| pair[0].1.turn(pair[1].1) > 89.0);
        square
            .filter(|pair| !is_on_pad(self.own.world, pair[1].0, self.stretch.pen.layer))
            .count()
    }

    /// Whether it goes on from arcs as it did.
    fn meets_arcs(&self, old: &Path, new: &Path) -> bool {
        let first = |path: &Path| path.legs().next().map(|(a, b)| Heading::of(a, b));
        let [start, end]: &[End; 2] = &self.stretch.ends;
        (!start.is_arc || first(old) == first(new)) && (!end.is_arc || old.last_heading() == new.last_heading())
    }

    /// Whether the project has a rule for how long single tracks are, and it's kept.
    fn keeps_leg_lengths(&self, path: &Path) -> bool {
        let rules = self.own.world.rules();
        if !rules.has_custom(Constraint::TrackSegmentLength) {
            return true;
        }
        path.legs().all(|(a, b)| {
            let leg = self.stretch.pen.leg(a, b);
            let layer = Some(leg.layer);
            let asked = rules.ask(Constraint::TrackSegmentLength, Item::Track(&leg), None, layer);
            let long = a.distance(b) as Nm;
            asked.min.is_none_or(|min| long >= min) && asked.max.is_none_or(|max| long <= max)
        })
    }

    /// What of its own net it touches.
    fn touched(&self, path: &Path, slid: [bool; 2]) -> BTreeSet<ItemId> {
        let (world, pen) = (self.own.world, self.stretch.pen);
        let trunks = self.stretch.ends.iter().zip(slid).filter(|(_, slid)| *slid);
        let trunks = trunks.filter_map(|(end, _)| end.trunk).flatten();
        let mut known: BTreeSet<ItemId> = trunks
            .flat_map(|n| &self.joints.pieces[n].tracks)
            .map(|&track| ItemId::Track(track))
            .collect();
        known.extend(self.stretch.tracks(self.joints));
        let mut touched = BTreeSet::new();
        for (a, b) in path.legs() {
            let leg = Outline::new(vec![Part::new(Core::Line(a, b), pen.width as f64 / 2.0)]);
            for thing in world.near(a, b, pen.width / 2 + 1, only(pen.layer)) {
                let thing = world.thing(thing);
                let is_new = thing.is_copper_of(pen.net) && !known.contains(&thing.id) && !touched.contains(&thing.id);
                if is_new && thing.body(world.board()).copper.touches(&leg) {
                    touched.insert(thing.id);
                }
            }
        }
        touched
    }
}

/// The same way with its start moved along the straight track that it branches off from, so that it comes there straight
/// from one of its next places.
fn slides(points: &[Point], [a, b]: [Point; 2]) -> Vec<Vec<Point>> {
    let d = b - a;
    let mut slides = Vec::new();
    for from in 1..points.len().min(SLIDES + 1) {
        let at = points[from];
        for eighth in 0..8 {
            let way = Heading::of_angle(45.0 * f64::from(eighth));
            let step = way.step(1);
            let cross = |u: Point, v: Point| u.x as f64 * v.y as f64 - u.y as f64 * v.x as f64;
            let steep = cross(d, step);
            if steep.abs() < 1.0 {
                continue;
            }
            let far = (cross(d, a - at) / steep).round();
            let to = at + way.step(far as Nm);
            let is_there = on_leg(to, a, b).distance(to) <= 1.5 && to != points[0];
            if far >= 1.0 && is_there {
                slides.push(std::iter::once(to).chain(points[from..].iter().copied()).collect());
            }
        }
    }
    slides
}
