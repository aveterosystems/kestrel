//! Follows the ways that are open until one arrives.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

use ecad_model::Point;

use super::Cost;
use super::open::{Open, Try};
use crate::room::{Obstacle, Room};
use crate::shape::{Heading, Path, Way};

/// What is looked for.
pub(crate) struct Ask<'a> {
    /// The way there was before, of which any first part may be kept. It starts where the route starts.
    pub before: &'a Path,
    /// The direction a track already comes from at the start.
    pub heading: Option<Heading>,
    pub goal: Point,
    pub cost: Cost,
    /// How many things may be looked at before giving the best there is.
    pub most_work: u64,
    pub stop: Option<&'a AtomicBool>,
}

pub(crate) struct Found {
    pub path: Path,
    /// Whether it goes all the way to the goal.
    pub arrives: bool,
}

/// How much less the way there was before counts, so that the route goes where the pointer went as long as
/// that is not much of a detour.
const KEPT: f64 = 0.8;

/// A place that can be reached.
struct Reached {
    at: Point,
    heading: Option<Heading>,
    cost: f64,
    from: Option<(u32, Way)>,
}

struct Search<'a> {
    ask: Ask<'a>,
    room: &'a mut Room,
    reached: Vec<Reached>,
    /// The directions a place was reached in, and what each way there cost.
    best: HashMap<Point, Vec<(Option<Heading>, f64)>>,
    open: Open,
    /// Which corners have been tried from where.
    tried: HashSet<(u32, Obstacle)>,
}

/// The way to the goal, or as near to it as was found within the limit.
pub(crate) fn find(room: &mut Room, ask: Ask) -> Option<Found> {
    let start = ask.before.start()?;
    let mut search = Search {
        ask,
        room,
        reached: Vec::new(),
        best: HashMap::new(),
        open: Open::default(),
        tried: HashSet::new(),
    };
    if start == search.ask.goal {
        return Some(Found {
            path: Path::at(start),
            arrives: true,
        });
    }
    search.keep_before();
    let arrived = search.run();
    let path = match arrived {
        Some(last) => search.path_to(last),
        None => search.nearest_end(),
    };
    let arrives = path.end() == Some(search.ask.goal);
    Some(Found { path, arrives })
}

impl Search<'_> {
    /// Every corner of the way there was is a place to go on from.
    fn keep_before(&mut self) {
        let corners = self.ask.before.points().to_vec();
        let mut last = self.reach(Reached {
            at: corners[0],
            heading: self.ask.heading,
            cost: 0.0,
            from: None,
        });
        for (n, leg) in corners.windows(2).enumerate() {
            let (a, b) = (leg[0], leg[1]);
            if !self.room.is_clear(a, b) {
                return;
            }
            let way = Way {
                from: a,
                corner: None,
                to: b,
            };
            let from = &self.reached[last as usize];
            let cost = from.cost + KEPT * self.ask.cost.of(way, from.heading, n == 0, false);
            last = self.reach(Reached {
                at: b,
                heading: Some(Heading::of(a, b)),
                cost,
                from: Some((last, way)),
            });
        }
    }

    /// Notes a place, and that the goal may be reached from there.
    fn reach(&mut self, place: Reached) -> u32 {
        let number = self.reached.len() as u32;
        self.best.entry(place.at).or_default().push((place.heading, place.cost));
        let at = place.at;
        self.reached.push(place);
        self.try_to(number, at, self.ask.goal, true);
        number
    }

    fn try_to(&mut self, from: u32, at: Point, to: Point, is_last: bool) {
        let place = &self.reached[from as usize];
        let is_first = place.from.is_none();
        for way in self.ask.cost.corners.ways(at, to).into_iter().flatten() {
            let cost = place.cost + self.ask.cost.of(way, place.heading, is_first, is_last);
            let left = self.ask.cost.corners.distance(to, self.ask.goal);
            self.open.push(Try {
                promise: cost + left,
                cost,
                from,
                way,
                is_last,
            });
        }
    }

    /// The number of the goal once it is reached.
    fn run(&mut self) -> Option<u32> {
        let most = self.room.work() + self.ask.most_work;
        while self.room.work() < most {
            if self.ask.stop.is_some_and(|stop| stop.load(Ordering::Relaxed)) {
                return None;
            }
            let next = self.open.pop()?;
            let Some((_, heading)) = next.way.headings() else {
                continue;
            };
            if !next.is_last && self.is_known(next.way.to, heading, next.cost) {
                continue;
            }
            if let Some((obstacle, at)) = self.blocked(next.way) {
                self.go_round(next.from, obstacle, at);
                continue;
            }
            let place = Reached {
                at: next.way.to,
                heading: Some(heading),
                cost: next.cost,
                from: Some((next.from, next.way)),
            };
            if next.is_last {
                self.reached.push(place);
                return Some(self.reached.len() as u32 - 1);
            }
            self.reach(place);
        }
        None
    }

    /// Whether the place was reached before for no more, with the turn that it takes to go on in this direction.
    fn is_known(&self, at: Point, heading: Heading, cost: f64) -> bool {
        let known = self.best.get(&at).into_iter().flatten();
        let mut costs = known.map(|&(from, best)| best + self.ask.cost.turning(from, heading));
        costs.any(|best| best <= cost)
    }

    /// The first thing in the way, and the start of the leg that runs into it.
    fn blocked(&mut self, way: Way) -> Option<(Obstacle, Point)> {
        way.legs().find_map(|(a, b)| Some((self.room.first(a, b)?, a)))
    }

    fn go_round(&mut self, from: u32, obstacle: Obstacle, at: Point) {
        if !self.tried.insert((from, obstacle)) {
            return;
        }
        let start = self.reached[from as usize].at;
        for turn in self.room.turns(obstacle, at) {
            if turn != start {
                self.try_to(from, start, turn, false);
            }
        }
    }

    fn path_to(&self, last: u32) -> Path {
        let mut ways = Vec::new();
        let mut at = &self.reached[last as usize];
        while let Some((from, way)) = at.from {
            ways.push(way);
            at = &self.reached[from as usize];
        }
        let corners = ways
            .iter()
            .rev()
            .flat_map(|way| [way.corner, Some(way.to)].into_iter().flatten());
        Path::through(std::iter::once(at.at).chain(corners))
    }

    /// The best of the ways that end short of the goal, going on from the places nearest to it as far as there
    /// is room.
    fn nearest_end(&mut self) -> Path {
        const FROM: usize = 4;
        // How much nearer to the goal a longer way has to end to be better, as a share of what it costs more.
        const WORTH: f64 = 0.2;
        let goal = self.ask.goal;
        let corners = self.ask.cost.corners;
        let price = |at: Point, cost: f64| corners.distance(at, goal) + WORTH * cost;
        let mut order: Vec<(f64, u32)> = (0..)
            .zip(&self.reached)
            .map(|(n, place)| (price(place.at, place.cost), n))
            .collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut best: Option<(f64, Path)> = None;
        for &(_, n) in order.iter().take(FROM) {
            let place = &self.reached[n as usize];
            let (at, heading, cost, is_first) = (place.at, place.heading, place.cost, place.from.is_none());
            let path = self.path_to(n);
            let stay = Way {
                from: at,
                corner: None,
                to: at,
            };
            for way in corners.ways(at, goal).into_iter().chain([Some(stay)]).flatten() {
                let (way, end) = free_part(self.room, way);
                let price = price(end, cost + self.ask.cost.of(way, heading, is_first, false));
                if best.as_ref().is_none_or(|(least, _)| price < *least) {
                    let on = way.legs().map(|(_, b)| b);
                    best = Some((price, Path::through(path.points().iter().copied().chain(on))));
                }
            }
        }
        best.map_or_else(|| self.ask.before.clone(), |(_, path)| path)
    }
}

/// A way as far as there is room, and where that ends.
pub(crate) fn free_part(room: &mut Room, way: Way) -> (Way, Point) {
    let corner = way.corner.unwrap_or(way.to);
    let first = room.free_part(way.from, corner);
    if first != corner || way.corner.is_none() {
        let part = Way {
            corner: None,
            to: first,
            ..way
        };
        return (part, first);
    }
    let end = room.free_part(corner, way.to);
    (Way { to: end, ..way }, end)
}
