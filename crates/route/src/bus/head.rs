//! The middle line to the pointer, as the mode for obstacles says, with the tracks beside it, each held to the rules.
//! Where they cannot all be laid, the head goes as far along the way as they can.

use ecad_model::{Nm, Point};

use super::ends::stepped;
use super::lanes::{Side, lead_length, setback, side_of, tracks};
use super::row::{Row, along};
use super::{BusRoute, End, Head};
use crate::room::nearest;
use crate::route::{Mode, clearance, part_of};
use crate::search::{self, Ask, Cost, Found};
use crate::shape::{Heading, Path};
use crate::tidy::tidy;
use crate::tool::Pen;

/// How much may be looked at for one move of the pointer, as for one track.
const WORK: u64 = 3_000;
/// How many times the way is halved to find how far along it the tracks can go.
const HALVINGS: usize = 7;
/// How far before a corner the innermost track turns, as a part of half the width of the bus: for a turn of 45
/// degrees and for a square one.
const TURNS: [f64; 2] = [0.42, 1.0];
/// How far the tracks go straight on past the pads before they come together, tried until there is room for that: as
/// past a second row of pads or the small parts in front of a chip.
const HOLDS: [f64; 7] = [0.0, 0.5e6, 1e6, 2e6, 3e6, 5e6, 8e6];

/// One way to try: straight out of the row it starts on, and straight into the one it ends on.
struct Try {
    from: Out,
    heading: Option<Heading>,
    /// Where the way into the pads starts, or where it goes when there are none.
    into: Point,
    to: Option<(Row, f64)>,
}

/// The way straight out of a row of pads.
#[derive(Clone, Copy)]
struct Out {
    /// Where it ends, or the end of what clicks have fixed.
    end: Point,
    /// How far the tracks go straight on before they come together.
    hold: f64,
}

impl BusRoute {
    /// Works the head out for a place of the pointer.
    pub(super) fn head_to(&mut self, pointer: Point) -> Head {
        if let Some(pads) = self.pads_at(pointer) {
            for one in self.tries_to(&pads) {
                if let Ok(head) = self.head_by(one)
                    && head.arrives
                {
                    self.run.hold = head.hold;
                    return head;
                }
            }
        }
        let mut blocked = None;
        for one in self.tries(pointer) {
            match self.head_by(one) {
                Ok(head) => return head,
                Err(middle) => blocked = blocked.or(Some((middle, self.run.hold))),
            }
        }
        let Some((middle, hold)) = blocked else {
            return Head::default();
        };
        self.run.hold = hold;
        self.as_far_as_can(&middle)
    }

    /// The ways to a row of pads that do not cross the tracks, the direct one first.
    fn tries_to(&mut self, pads: &Row) -> Vec<Try> {
        let mut tries = Vec::new();
        for ask in self.ways_out() {
            for (from, heading) in self.starts(pads.middle, true, ask) {
                let ahead = pads.out(from.end);
                for way in [ahead, (-ahead.0, -ahead.1)] {
                    // Seen from the end, left and right are the other way round.
                    let back = [pads.middle, stepped(pads.middle, way, 1e6)];
                    if side_of(&back, &pads.at) == self.side_from(from.end) {
                        continue;
                    }
                    let into = self.way_out(pads, way, ask);
                    tries.extend(into.map(|into| Try {
                        from,
                        heading,
                        into: into.end,
                        to: Some((pads.clone(), into.hold)),
                    }));
                }
            }
        }
        tries
    }

    /// The ways to a place where there is nothing. In front of the pads that it starts on it goes at least as far as
    /// the way out of them.
    fn tries(&mut self, pointer: Point) -> Vec<Try> {
        let goal = self.on_grid(pointer);
        let is_starting = self.is_starting();
        let row = self.run.from.clone();
        let mut tries = Vec::new();
        for ask in self.ways_out() {
            for (from, heading) in self.starts(goal, false, ask) {
                let out = row.out(goal);
                let short = along(from.end, out) - along(goal, out);
                let into = match is_starting && short > 0.0 {
                    true => stepped(goal, out, short),
                    false => goal,
                };
                let to = None;
                tries.push(Try {
                    from,
                    heading,
                    into,
                    to,
                });
            }
        }
        tries
    }

    /// What to try for the way out of pads: the part of half the width that a turn after it takes, and whether to look
    /// for room.
    fn ways_out(&self) -> Vec<(f64, bool)> {
        let [slight, square] = TURNS;
        match self.options.mode {
            Mode::Mark => vec![(slight, false), (square, false)],
            // Tracks in the way are pushed aside, but pads are not.
            Mode::Push => vec![(slight, false), (square, false), (slight, true)],
            Mode::Stop | Mode::WalkAround => vec![(slight, true), (square, true)],
        }
    }

    fn is_starting(&self) -> bool {
        self.run.middle.points().len() == 1
    }

    /// Where the head can begin, and which way it goes there: the end of what is fixed, or straight out of the pads
    /// on the side of `toward`, and on the other side when `both` are asked for.
    fn starts(&mut self, toward: Point, both: bool, ask: (f64, bool)) -> Vec<(Out, Option<Heading>)> {
        if !self.is_starting() {
            let (middle, hold) = (&self.run.middle, self.run.hold);
            let end = middle.end().map(|end| (Out { end, hold }, middle.last_heading()));
            return end.into_iter().collect();
        }
        let row = self.run.from.clone();
        let out = row.out(toward);
        let ways = [Some(out), both.then_some((-out.0, -out.1))];
        let ends = ways
            .into_iter()
            .flatten()
            .filter_map(|way| self.way_out(&row, way, ask));
        ends.map(|out| (out, Some(Heading::of(row.middle, out.end)))).collect()
    }

    /// Which side of the middle line the first track is on when it starts by going to `end`.
    fn side_from(&self, end: Point) -> f64 {
        let first = match *self.run.middle.points() {
            [start, next, ..] => [start, next],
            _ => [self.run.from.middle, end],
        };
        side_of(&first, &self.run.from.at)
    }

    /// Straight out of a row, until all tracks are in their lanes and can turn: as near as they have room to come
    /// together, if that is to be looked for.
    fn way_out(&mut self, row: &Row, way: (f64, f64), (turn, looks): (f64, bool)) -> Option<Out> {
        let mut first = None;
        for hold in HOLDS {
            let lanes = &self.run.lanes;
            let least = lead_length(row.middle, way, row.side(hold), lanes)? + turn * lanes.half();
            // A little more than needed, as places are rounded.
            let end = stepped(row.middle, way, least.ceil() + 4.0);
            let out = Out { end, hold };
            first = first.or(Some(out));
            if !looks {
                break;
            }
            let there = tracks(&[row.middle, end], row.side(hold), None, lanes)?;
            let mut each = there.iter().zip(&mut self.rooms);
            let has_room = each.all(|(track, room)| track.windows(2).all(|leg| room.is_clear(leg[0], leg[1])));
            if has_room && self.wide.is_clear(end, end) {
                return Some(out);
            }
        }
        first
    }

    /// The head along a way, or the middle line that the tracks cannot all be laid beside.
    fn head_by(&mut self, one: Try) -> Result<Head, Path> {
        let start = self.run.middle.end().unwrap_or(one.from.end);
        self.run.hold = one.from.hold;
        // The plain way is looked at with the tracks themselves, as a wide one does not fit all they do.
        let middle = joined(start, &one, &self.plain(one.from.end, one.into, one.heading));
        let head = self.with_end(&middle, true, one.to.clone());
        if head.is_some() || self.options.mode != Mode::WalkAround {
            return head.ok_or(middle);
        }
        let (way, arrives) = self.walking(one.from.end, one.into, one.heading);
        let arrives = arrives && way.end() == Some(one.into);
        let middle = joined(start, &one, &way);
        self.with_end(&middle, arrives, one.to.filter(|_| arrives))
            .ok_or(middle)
    }

    /// The head along a middle line, into pads or through vias if it gets there.
    fn with_end(&mut self, middle: &Path, arrives: bool, pads: Option<(Row, f64)>) -> Option<Head> {
        if let Some((mut pads, hold)) = pads {
            pads.reach += hold;
            let mut middle = middle.clone();
            middle.go_to(pads.middle);
            return self.settle(&middle, arrives, Some(End::Pads(pads)));
        }
        let middle = self.trimmed(middle);
        match self.vias_at(&middle) {
            Some((middle, vias)) => self.settle(&middle, arrives, Some(End::Vias(vias))),
            None => self.settle(&middle, arrives, None),
        }
    }

    /// Without a last leg that is too short for the tracks to turn into. What clicks have fixed stays, and the way
    /// out of the pads.
    fn trimmed(&self, middle: &Path) -> Path {
        let fixed = self.run.middle.points();
        let mut all: Vec<Point> = fixed.iter().chain(middle.points().iter().skip(1)).copied().collect();
        while all.len() > fixed.len().max(2)
            && let [.., a, b, c] = all[..]
            && b.distance(c) < setback(a, b, c, self.run.lanes.half())
        {
            all.pop();
        }
        Path::through(all.split_off(fixed.len() - 1))
    }

    /// The head along the whole middle line, if all tracks can be laid there, or always when clashes are marked.
    fn settle(&mut self, middle: &Path, arrives: bool, to: Option<End>) -> Option<Head> {
        let ends = match &to {
            Some(End::Pads(pads)) => Some(pads.clone()),
            Some(End::Vias(vias)) => Some(super::ends::row_of(vias)),
            None => None,
        };
        let whole = self.whole(middle);
        let side = ends.as_ref().map(|row| row.side(0.0));
        let mut head = Head {
            tracks: self.tracks_along(&whole, side)?,
            middle: middle.clone(),
            arrives,
            to,
            clashes: Vec::new(),
            pushed: None,
            hold: self.run.hold,
        };
        match self.options.mode {
            Mode::Mark => {
                head.clashes = self.clashes_of(&head);
                Some(head)
            }
            Mode::Push => {
                if !self.is_apart(&head) {
                    return None;
                }
                let base = self.run.pushed.clone();
                head.pushed = Some(self.push(&head, &base)?);
                Some(head)
            }
            _ => self.is_clear(&head).then_some(head),
        }
    }

    /// The tracks beside a middle line. They are only places while that goes nowhere.
    pub(super) fn tracks_along(&self, whole: &Path, to: Option<Side>) -> Option<Vec<Vec<Point>>> {
        if whole.is_empty() {
            return Some(self.run.from.at.iter().map(|&at| vec![at]).collect());
        }
        tracks(whole.points(), self.run.from.side(self.run.hold), to, &self.run.lanes)
    }

    /// As far along the middle line as all tracks can go, without vias.
    fn as_far_as_can(&mut self, middle: &Path) -> Head {
        // Less than the way out of the pads is no use to any track.
        let first = middle.legs().next().filter(|_| self.is_starting());
        let least = first.map_or(0.0, |(a, b)| a.distance(b).min(self.least_out(a, b)));
        let (mut low, mut high) = (least, middle.length());
        let Some(mut best) = self.settle(&part_of(middle, low), false, None) else {
            return Head::default();
        };
        for _ in 0..HALVINGS {
            let half_way = (low + high) / 2.0;
            let part = self.trimmed(&part_of(middle, half_way));
            match self.settle(&part, false, None) {
                Some(head) => (low, best) = (half_way, head),
                None => high = half_way,
            }
        }
        best
    }

    /// How far out of the pads the tracks are in their lanes.
    fn least_out(&self, start: Point, end: Point) -> f64 {
        let way = super::lanes::way(start, end);
        let length = lead_length(start, way, self.run.from.side(self.run.hold), &self.run.lanes);
        length.map_or(f64::INFINITY, |length| length + 4.0)
    }

    fn on_grid(&self, at: Point) -> Point {
        let grid = self.options.grid.max(1);
        let near = |v: Nm| (v + grid / 2).div_euclid(grid) * grid;
        Point::new(near(at.x), near(at.y))
    }

    fn clearance(&self) -> Nm {
        let pen = Pen {
            net: self.nets[0],
            width: self.run.lanes.widths[0],
            layer: self.run.layer,
        };
        clearance(&self.world, pen, self.run.from.at[0])
    }

    fn cost(&self) -> Cost {
        Cost::new(self.options.corners, self.run.lanes.whole() as Nm, self.clearance())
    }

    fn plain(&self, start: Point, to: Point, heading: Option<Heading>) -> Path {
        let cost = self.cost();
        let ways = cost.corners.ways(start, to).into_iter().flatten();
        let of = |way: &_| cost.of(*way, heading, true, true);
        let best = ways.min_by(|a, b| of(a).total_cmp(&of(b)));
        best.map_or_else(|| Path::at(start), Path::along)
    }

    fn walking(&mut self, start: Point, to: Point, heading: Option<Heading>) -> (Path, bool) {
        let before = Path::at(start);
        if start == to {
            return (before, true);
        }
        let goal = nearest(&mut [&mut self.wide], to);
        let cost = self.cost();
        let ask = Ask {
            before: &before,
            heading,
            goal: goal.unwrap_or(to),
            cost,
            most_work: WORK,
            stop: None,
        };
        let Some(Found { path, arrives }) = search::find(&mut self.wide, ask) else {
            return (before, false);
        };
        // How much further than asked the middle line keeps from other things where it can.
        let spare = self.clearance().max(self.run.lanes.widths[0] / 2);
        let path = tidy(&mut self.wide, path, heading, &cost, spare);
        (path, arrives && goal == Some(to))
    }
}

/// From where a run has come to, out of the pads if it starts there, and along a way.
fn joined(start: Point, one: &Try, way: &Path) -> Path {
    Path::through([start, one.from.end].into_iter().chain(way.points().iter().copied()))
}
