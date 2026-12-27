//! New ways for the arms of a corner or via.

use ecad_model::Point;

use super::arm::Arm;
use super::tracks::TrackDrag;
use crate::room::{Room, nearest_where};
use crate::route::{Mode, clearance};
use crate::search::{self, Ask, Cost, Found};
use crate::shape::{Corners, Heading, Path};
use crate::tidy::{price, tidy};
use crate::tool::Pen;
use crate::world::World;

/// How much may be looked at for one move of the pointer, by all arms together.
const WORK: u64 = 4_000;

/// Stopping ends as near to things as this.
const NEAR: f64 = 1_000.0;

impl TrackDrag {
    /// Whether it got there, or as near to it as there is room.
    pub(super) fn joint_to(&mut self, pointer: Point) -> bool {
        match self.mode {
            Mode::WalkAround => self.walk_to(pointer),
            Mode::Mark | Mode::Push => self.go_plainly(pointer),
            Mode::Stop => self.go_plainly(pointer) || self.go_near(pointer),
        }
    }

    fn walk_to(&mut self, pointer: Point) -> bool {
        let mut rooms: Vec<&mut Room> = self.rooms.iter_mut().chain(&mut self.via_rooms).collect();
        let (world, from) = (&self.world, self.held.at);
        let Some(goal) = nearest_where(&mut rooms, pointer, |at| may_go(world, from, at)) else {
            return self.go_near(pointer);
        };
        let most_work = WORK / self.rooms.len().max(1) as u64;
        self.lay(goal, |world, room, arm, leads_on| {
            let cost = cost(world, arm.pen, goal, leads_on);
            way_round(world, room, arm, goal, cost, most_work)
        })
    }

    /// Plain ways to a place, if there is room for them and the via.
    fn go_plainly(&mut self, to: Point) -> bool {
        let is_marked = self.mode.goes_through();
        let is_clear = self.via_rooms.iter_mut().all(|room| room.is_clear(to, to));
        let has_room = is_marked || (is_clear && may_go(&self.world, self.held.at, to));
        has_room
            && self.lay(to, |world, room, arm, leads_on| {
                let cost = cost(world, arm.pen, to, leads_on);
                let price = |path: &Path| price(path.points(), arm.before, &cost, true, true);
                let mut free = plain_ways(arm, to);
                free.retain(|path| is_marked || path.legs().all(|(a, b)| room.is_clear(a, b)));
                free.into_iter().min_by(|a, b| price(a).total_cmp(&price(b)))
            })
    }

    /// As far towards the pointer as there is room.
    fn go_near(&mut self, pointer: Point) -> bool {
        let mut blocked = pointer;
        while self.at.distance(blocked) > NEAR {
            let middle = Point::new((self.at.x + blocked.x) / 2, (self.at.y + blocked.y) / 2);
            if !self.go_plainly(middle) {
                blocked = middle;
            }
        }
        false
    }

    /// Lays all arms to a place, if there is a way for each and they make no sharper corner than there was. The last
    /// argument of `way` is the direction in which the track goes on from there.
    fn lay(&mut self, to: Point, way: impl Fn(&World, &mut Room, &Arm, Option<Heading>) -> Option<Path>) -> bool {
        let world = &self.world;
        let mut arms = self.held.arms.iter().zip(&mut self.rooms);
        let ways = if self.held.is_one_track() {
            let (Some((one, room)), Some((other, other_room))) = (arms.next(), arms.next()) else {
                return false;
            };
            two_ways(|on| way(world, room, one, on), |on| way(world, other_room, other, on))
        } else {
            arms.map(|(arm, room)| way(world, room, arm, None)).collect()
        };
        let Some(ways) = ways else { return false };
        let is_marked = self.mode == Mode::Mark;
        if self.held.via.is_none() && !is_marked && has_spur(&ways) {
            return false;
        }
        let pens = self.held.arms.iter().map(|arm| arm.pen);
        let mut paths: Vec<(Pen, Path)> = pens.zip(ways).collect();
        if let ([(pen, one), (_, other)], true) = (&paths[..], self.held.is_one_track()) {
            let points = one.points().iter().chain(other.points().iter().rev());
            let path = Path::through(points.copied()).without_loops();
            if !is_marked && path.sharp_corners() > self.held.sharp_corners() {
                return false;
            }
            paths = vec![(*pen, path)];
        }
        (self.at, self.paths) = (to, paths);
        true
    }
}

/// Whether a joint that was at `from` may be at a place. A via without tracks could jump over the edge of the board.
fn may_go(world: &World, from: Point, to: Point) -> bool {
    !world.is_outside(to) || world.is_outside(from)
}

/// Ways for two arms that make one track. Each is given the direction in which the other goes on.
fn two_ways(
    mut one: impl FnMut(Option<Heading>) -> Option<Path>,
    mut other: impl FnMut(Option<Heading>) -> Option<Path>,
) -> Option<Vec<Path>> {
    let away = |path: &Path| path.legs().next_back().map(|(a, b)| Heading::of(b, a));
    let mut first = one(None)?;
    let second = other(away(&first))?;
    // The first did not know yet where the second would come from.
    if let (Some(on), Some(back)) = (first.last_heading(), away(&second))
        && on.turn(back) > 91.0
    {
        first = one(Some(back))?;
    }
    Some(vec![first, second])
}

/// Whether two arms come to the corner from the same side, which would leave a dead end there.
fn has_spur(ways: &[Path]) -> bool {
    let sides: Vec<Heading> = ways.iter().filter_map(Path::last_heading).collect();
    (1..sides.len()).any(|n| sides[..n].iter().any(|side| side.turn(sides[n]) < 1.0))
}

/// The way of one arm to where the corner goes, round everything.
fn way_round(world: &World, room: &mut Room, arm: &Arm, goal: Point, cost: Cost, most_work: u64) -> Option<Path> {
    let ask = Ask {
        before: &arm.stays(),
        heading: arm.before,
        goal,
        cost,
        most_work,
        stop: None,
    };
    let Found { path, arrives } = search::find(room, ask)?;
    let spare = clearance(world, arm.pen, goal).max(arm.pen.width / 2);
    arrives.then(|| tidy(room, path, arm.before, &cost, spare))
}

/// The ways of one arm to a place: over its corner, or straight from the place that stays.
pub(crate) fn plain_ways(arm: &Arm, to: Point) -> Vec<Path> {
    let stays = arm.stays();
    let points = stays.points();
    let from = (1..=points.len()).map(|n| &points[..n]);
    from.flat_map(|first| {
        let last = first[first.len() - 1];
        let ways = Corners::FortyFive.ways(last, to).into_iter().flatten();
        ways.map(|way| {
            let on = [way.corner, Some(way.to)].into_iter().flatten();
            Path::through(first.iter().copied().chain(on))
        })
    })
    .collect()
}

pub(crate) fn cost(world: &World, pen: Pen, at: Point, leads_on: Option<Heading>) -> Cost {
    Cost {
        leads_on,
        ..Cost::new(Corners::FortyFive, pen.width, clearance(world, pen, at))
    }
}
