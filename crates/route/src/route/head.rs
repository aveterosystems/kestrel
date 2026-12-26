//! The part of a route that follows the pointer.

use ecad_model::{Point, TrackShape};

use super::spot::{Look, Spot, find, only};
use super::{Mode, Route, clearance};
use crate::clash::{self, Clash};
use crate::push::Pushed;
use crate::room::{Room, nearest};
use crate::search::{self, Ask, Cost, Found, free_part};
use crate::shape::{Corners, Path, Way};
use crate::tidy::{rounded, tidy};

/// What would be laid if the user clicked now.
#[derive(Clone, Default)]
pub(super) struct Head {
    /// The neck-down that leads from the pad at the start to `path`.
    pub exit: Path,
    pub path: Path,
    pub shapes: Vec<TrackShape>,
    /// The neck-down that leads from there onto the pad at the end.
    pub entry: Path,
    /// What it ends on.
    pub on: Option<Spot>,
    /// Whether it ends where the pointer is, or in the middle of what is under it.
    pub arrives: bool,
    /// Whether a via ends it.
    pub has_via: bool,
    pub clashes: Vec<Clash>,
    /// Everything that is pushed aside with it, and by the clicks before. `None` when nothing has been.
    pub pushed: Option<Pushed>,
}

/// How much may be looked at for one move of the pointer. Each thing takes up to one and a half microseconds.
pub(super) const WORK: u64 = 3_000;

/// What a posture that was chosen is worth, in turns, and one that only follows the pointer.
const CHOSEN: f64 = 4.0;
const FOLLOWED: f64 = 0.9;

impl Route {
    /// Works the head out for a place of the pointer.
    pub(super) fn head_to(&mut self, pointer: Point, most_work: u64) -> Head {
        let start = self.start_of_head();
        let on = find(
            &self.world,
            Look {
                at: pointer,
                reach: self.options.reach,
                layers: only(self.pen.layer),
                net: Some(self.pen.net),
            },
        );
        let on = on.filter(|spot| spot.at != start && !self.is_own_start(spot));
        let wanted = on.map_or_else(|| self.on_grid(pointer), |spot| spot.at);
        self.head_onto(wanted, on, most_work)
    }

    fn on_grid(&self, at: Point) -> Point {
        let grid = self.options.grid.max(1);
        let near = |v: i64| (v + grid / 2).div_euclid(grid) * grid;
        Point::new(near(at.x), near(at.y))
    }

    /// The head to a place, which is on `on` if that is something.
    pub(super) fn head_at_full_width(&mut self, wanted: Point, on: Option<Spot>, most_work: u64) -> Head {
        self.fit_via_to(wanted);
        let before = self.room.work();
        let head = self.head_with_via(wanted, on, most_work);
        let end = head.path.end().unwrap_or(wanted);
        if self.drill_to(self.next, end) == self.drill() {
            return head;
        }
        // It ended where another via is asked for. Both searches share what one move may look at.
        self.fit_via_to(end);
        let left = most_work.saturating_sub(self.room.work() - before);
        self.head_with_via(wanted, on, left)
    }

    pub(super) fn head_with_via(&mut self, wanted: Point, on: Option<Spot>, most_work: u64) -> Head {
        let start = self.start_of_head();
        let has_via = self.next.is_some() && !on.is_some_and(|spot| self.goes_on_from(&spot));
        let cost = self.cost(on.as_ref());
        let (path, arrives) = match self.options.mode {
            Mode::Mark => (self.plain(start, wanted, &cost), true),
            Mode::Stop => self.stopping(start, wanted, &cost, has_via),
            Mode::WalkAround => self.walking(start, wanted, &cost, has_via, most_work),
            Mode::Push => {
                let (path, arrives, pushed) = self.pushing(start, wanted, &cost, has_via, most_work);
                return self.head_of(path, on, arrives, has_via && arrives, Some(pushed));
            }
        };
        let has_via = has_via && self.via_fits(path.end().unwrap_or(start));
        match self.after_pushes(&path, has_via, most_work) {
            Some(pushed) => self.head_of(path, on, arrives, has_via, pushed),
            None => self.no_head(),
        }
    }

    /// A head that goes nowhere.
    pub(super) fn no_head(&mut self) -> Head {
        let pushed = Some(self.pushed_before());
        self.head_of(Path::at(self.start_of_head()), None, false, false, pushed)
    }

    /// The head along a path.
    fn head_of(&mut self, path: Path, on: Option<Spot>, arrives: bool, has_via: bool, pushed: Option<Pushed>) -> Head {
        let shapes = match self.options.corners {
            // shortcut: pushing goes round straight legs alone, so tracks that push have sharp corners; round them once
            // arcs can be pushed against
            Corners::Rounded if pushed.is_none() => rounded(&mut self.room, &path),
            _ => path
                .legs()
                .map(|(start, end)| TrackShape::Line { start, end })
                .collect(),
        };
        let mut head = Head {
            exit: self.head.exit.clone(),
            entry: self.head.entry.clone(),
            shapes,
            on: on.filter(|_| arrives),
            arrives,
            has_via,
            clashes: Vec::new(),
            pushed,
            path,
        };
        if self.options.mode == Mode::Mark {
            head.clashes = self.clashes_of(&head);
        }
        head
    }

    fn cost(&self, on: Option<&Spot>) -> Cost {
        let mut cost = Cost::new(
            self.options.corners,
            self.pen.width,
            clearance(&self.world, self.pen, self.origin.at),
        );
        cost.posture = self.trail.posture();
        cost.other_posture = if self.trail.is_chosen() { CHOSEN } else { FOLLOWED };
        let is_at_pad = self.stages.is_empty() && self.head.exit.is_empty();
        cost.start = self.origin.end.filter(|_| is_at_pad);
        cost.end = on.and_then(|spot| spot.end);
        cost
    }

    /// The best of the plain ways, whatever it runs into.
    pub(super) fn plain(&self, start: Point, to: Point, cost: &Cost) -> Path {
        let ways = cost.corners.ways(start, to).into_iter().flatten();
        let heading = self.heading();
        let best = ways.min_by(|a, b| {
            let price = |way| cost.of(way, heading, true, true);
            price(*a).total_cmp(&price(*b))
        });
        best.map_or_else(|| Path::at(start), Path::along)
    }

    /// A plain way as far as there is room. The other posture is only taken when it goes all the way.
    fn stopping(&mut self, start: Point, to: Point, cost: &Cost, has_via: bool) -> (Path, bool) {
        let own = self.plain(start, to, cost);
        let corner = own.points().get(1).copied().filter(|_| own.points().len() > 2);
        let other = cost
            .corners
            .ways(start, to)
            .into_iter()
            .flatten()
            .find(|way| way.corner != corner);
        let first = as_way(&own);
        for way in first.into_iter().chain(other) {
            if way.legs().all(|(a, b)| self.room.is_clear(a, b)) && (!has_via || self.via_fits(to)) {
                return (Path::along(way), true);
            }
        }
        match first {
            Some(way) => (Path::along(free_part(&mut self.room, way).0), false),
            None => (own, start == to),
        }
    }

    fn walking(&mut self, start: Point, to: Point, cost: &Cost, has_via: bool, most_work: u64) -> (Path, bool) {
        let goal = self.nearest_free(to, has_via);
        let before = Some(self.arrived.clone()).filter(|path| path.start() == Some(start));
        let before = before.unwrap_or_else(|| Path::at(start));
        let ask = Ask {
            before: &before,
            heading: self.heading(),
            goal: goal.unwrap_or(to),
            cost: *cost,
            most_work,
            stop: self.stop.as_deref(),
        };
        let Some(Found { path, arrives }) = search::find(&mut self.room, ask) else {
            return (before, false);
        };
        // How much further than asked the track goes from other things where it can.
        let spare = clearance(&self.world, self.pen, self.origin.at).max(self.pen.width / 2);
        let heading = self.heading();
        let path = tidy(&mut self.room, path, heading, cost, spare);
        if arrives {
            self.arrived = path.clone();
        }
        (path, arrives && goal == Some(to))
    }

    /// The place nearest to the pointer where the track, and the via at its end, have room.
    fn nearest_free(&mut self, to: Point, has_via: bool) -> Option<Point> {
        match self.via_room.as_mut().filter(|_| has_via) {
            Some(via_room) => nearest(&mut [&mut self.room, via_room], to),
            None => nearest(&mut [&mut self.room], to),
        }
    }

    fn via_fits(&mut self, at: Point) -> bool {
        let is_marked = self.options.mode == Mode::Mark;
        let clear = |room: &mut Room| is_marked || room.is_clear(at, at);
        let is_right = is_marked || (self.drill_to(self.next, at) == self.drill() && !self.is_near_own_via(at));
        is_right && self.via_room.as_mut().is_some_and(clear)
    }

    fn clashes_of(&mut self, head: &Head) -> Vec<Clash> {
        let mut clashes = Vec::new();
        for (a, b) in head.path.legs() {
            clashes.extend(self.room.clashes(a, b));
        }
        let necks = head.exit.legs().chain(head.entry.legs());
        if let Some(neck) = self.neck.as_mut() {
            clashes.extend(necks.flat_map(|(a, b)| neck.clashes(a, b)));
        }
        if let (true, Some(at), Some(room)) = (head.has_via, head.path.end(), self.via_room.as_mut()) {
            clashes.extend(room.clashes(at, at));
        }
        clash::worst_of_each(clashes)
    }
}

fn as_way(path: &Path) -> Option<Way> {
    match *path.points() {
        [from, to] => Some(Way { from, corner: None, to }),
        [from, corner, to] => Some(Way {
            from,
            corner: Some(corner),
            to,
        }),
        _ => None,
    }
}
