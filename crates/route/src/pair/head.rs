//! The middle line of a pair to the pointer, as the mode for obstacles says, and the two tracks either side of it,
//! each held to the rules. Where they cannot all be laid, the head goes as far along the way as they can.

use ecad_model::Point;
use ecad_rules::ItemId;

use super::halves::{halves, nearest};
use super::{End, Head, PairRoute};
use crate::push::{Piece, Pushed, Pusher, drill_of};
use crate::room::nearest as nearest_free;
use crate::route::{Look, Mode, clearance, find, only, part_of};
use crate::search::{self, Ask, Cost, Found, free_part};
use crate::shape::{Heading, Path};
use crate::tidy::tidy;
use crate::tool::Pen;

/// How much may be looked at for one move of the pointer, as for one track.
const WORK: u64 = 3_000;
/// How many times the way is halved to find how far along it the pair can go.
const HALVINGS: usize = 7;
/// How far the other half's pad may be from the one under the pointer.
const PARTNER_REACH: ecad_model::Nm = 3_000_000;

impl PairRoute {
    /// Works the head out for a place of the pointer. Where the pair cannot come together near the pads it starts or
    /// ends on, the halves are held apart there, as the pads are, a little further each time, as KiCad's gateways do.
    pub(super) fn head_to(&mut self, pointer: Point) -> Head {
        let pads = self.pads_at(pointer);
        let is_starting = self.run.middle.points().len() == 1;
        let start = if is_starting { 0.0 } else { self.run.hold };
        let usual = self.head_held(pointer, pads, [start, 0.0]);
        if let Ok(head) = &usual
            && (head.arrives || pads.is_none() && !is_starting)
        {
            return usual.unwrap_or_default();
        }
        for holds in self.holds(pointer, pads) {
            if let Ok(head) = self.head_held(pointer, pads, holds)
                && head.arrives
            {
                return head;
            }
        }
        match usual {
            Ok(head) => head,
            Err(middle) => self.as_far_as_can(&middle),
        }
    }

    /// The head with the halves held apart by `holds` off where they start and end. The middle line it tried when
    /// both tracks cannot be laid along it.
    fn head_held(&mut self, pointer: Point, pads: Option<[Point; 2]>, holds: [f64; 2]) -> Result<Head, Path> {
        let start = self.run.middle.end().unwrap_or(pointer);
        let goal = pads.map_or_else(|| self.on_grid(pointer), middle_of);
        let is_starting = self.run.middle.points().len() == 1;
        if is_starting && start.distance(goal) < (self.width + self.gap) as f64 {
            return Err(Path::at(start));
        }
        // Both tracks leave the two they start on, and come into the two pads they end on, square to them first,
        // as KiCad's gateways do, so neither cuts past the other's pad.
        let before = match is_starting {
            true => {
                let mut out = Path::at(start);
                out.go_to(self.straight_out(self.run.from, start, goal, holds[0]));
                out
            }
            false => self.run.middle.clone(),
        };
        let from = before.end().unwrap_or(start);
        let into = pads.map(|pads| self.straight_out(pads, goal, from, holds[1]));
        let heading = before.last_heading();
        let (way, arrives) = match self.options.mode {
            Mode::Mark | Mode::Push => (self.plain(from, into.unwrap_or(goal), heading), true),
            Mode::Stop => self.stopping(from, into.unwrap_or(goal)),
            Mode::WalkAround => self.walking(from, into.unwrap_or(goal), heading),
        };
        let mut middle = Path::at(start);
        let stub = is_starting.then_some(from);
        for at in stub.into_iter().chain(way.points().iter().copied()) {
            middle.go_to(at);
        }
        let reaches = arrives && way.end() == Some(into.unwrap_or(goal));
        if reaches && into.is_some() {
            middle.go_to(goal);
        }
        let to = match pads {
            Some(pads) if reaches => Some(End::Pads(pads)),
            _ => self.vias_at(&middle),
        };
        self.settle(&middle, reaches, to, holds).ok_or(middle)
    }

    /// Away from between two pads or vias, square to the line through them, on the side of `toward`: a pitch, or
    /// with the halves held apart, far enough for them to go `hold` and then come in to the pitch.
    pub(super) fn straight_out(&self, pair: [Point; 2], between: Point, toward: Point, hold: f64) -> Point {
        let (dx, dy) = ((pair[1].x - pair[0].x) as f64, (pair[1].y - pair[0].y) as f64);
        let length = dx.hypot(dy).max(1.0);
        let (mut nx, mut ny) = (-dy / length, dx / length);
        if nx * ((toward.x - between.x) as f64) + ny * ((toward.y - between.y) as f64) < 0.0 {
            (nx, ny) = (-nx, -ny);
        }
        let pitch = (self.width + self.gap) as f64;
        let by = match hold > 0.0 {
            true => hold + (length - pitch).abs() / 2.0 + pitch / 2.0 + 2.0,
            false => pitch,
        };
        Point::new(
            between.x + (nx * by).round() as i64,
            between.y + (ny * by).round() as i64,
        )
    }

    /// The head along the whole middle line, if both tracks can be laid there, or always when clashes are marked.
    fn settle(&mut self, middle: &Path, arrives: bool, to: Option<End>, holds: [f64; 2]) -> Option<Head> {
        let whole: Vec<Point> = self
            .run
            .middle
            .points()
            .iter()
            .chain(middle.points().iter().skip(1))
            .copied()
            .collect();
        let ends = to.as_ref().map(|end| match end {
            End::Pads(pads) => *pads,
            End::Vias(vias) => vias.each_ref().map(|via| via.at),
        });
        let pitch = (self.width + self.gap) as f64;
        let halves = halves(&whole, self.run.from, ends, pitch, holds);
        let mut head = Head {
            middle: middle.clone(),
            arrives,
            to,
            halves,
            clashes: Vec::new(),
            pushed: None,
            holds,
        };
        let is_apart = nearest(&head.halves) >= self.least_apart(ends) - 2.0;
        match self.options.mode {
            Mode::Mark => {
                head.clashes = self.clashes_of(&head);
                Some(head)
            }
            Mode::Push => {
                head.pushed = Some(self.push(&head)?);
                is_apart.then_some(head)
            }
            _ => (is_apart && self.is_clear(&head)).then_some(head),
        }
    }

    /// As far along the middle line as both tracks can go, without vias.
    fn as_far_as_can(&mut self, middle: &Path) -> Head {
        let start = middle.start().unwrap_or(self.pointer);
        let (mut low, mut high) = (0.0, middle.length());
        let holds = [self.run.hold, 0.0];
        let mut best = self.settle(&Path::at(start), false, None, holds);
        for _ in 0..HALVINGS {
            let half_way = (low + high) / 2.0;
            match self.settle(&part_of(middle, half_way), false, None, holds) {
                Some(head) => {
                    low = half_way;
                    best = Some(head);
                }
                None => high = half_way,
            }
        }
        best.unwrap_or_else(|| Head {
            middle: Path::at(start),
            halves: self.run.halves.clone(),
            ..Head::default()
        })
    }

    /// The tracks may come no nearer than the pitch, except where the pads they start or end on are nearer.
    fn least_apart(&self, to: Option<[Point; 2]>) -> f64 {
        let pitch = (self.width + self.gap) as f64;
        let apart = |ends: [Point; 2]| ends[0].distance(ends[1]);
        let mut least = pitch.min(apart(self.run.from));
        if let Some(to) = to {
            least = least.min(apart(to));
        }
        least
    }

    fn is_clear(&mut self, head: &Head) -> bool {
        let tracks_clear = head
            .halves
            .iter()
            .zip(self.rooms.iter_mut())
            .all(|(half, room)| half.windows(2).all(|leg| room.is_clear(leg[0], leg[1])));
        tracks_clear && self.vias_clear(head)
    }

    fn clashes_of(&mut self, head: &Head) -> Vec<crate::Clash> {
        let mut clashes = Vec::new();
        for (half, room) in head.halves.iter().zip(self.rooms.iter_mut()) {
            for leg in half.windows(2) {
                clashes.extend(room.clashes(leg[0], leg[1]));
            }
        }
        clashes.extend(self.via_clashes(head));
        crate::clash::worst_of_each(clashes)
    }

    /// What the two tracks and their vias push aside, on top of what the clicks before have.
    fn push(&mut self, head: &Head) -> Option<Pushed> {
        let pens = self.nets.map(|net| Pen {
            net,
            width: self.width,
            layer: self.run.layer,
        });
        let mut moving: Vec<Piece> = Vec::new();
        for (half, pen) in head.halves.iter().zip(pens) {
            moving.extend(half.windows(2).map(|leg| Piece::Leg(pen, leg[0], leg[1])));
        }
        if let Some(End::Vias(vias)) = &head.to {
            moving.extend(vias.iter().map(|via| Piece::Via(drill_of(via), via.at)));
        }
        let fixed = self.fixed_pieces();
        let base = self.run.pushed.clone();
        let pusher = self
            .pusher
            .get_or_insert_with(|| Pusher::new(self.world.clone(), self.nets[0]));
        pusher.push(&base, &fixed, &moving, WORK * 8)
    }

    /// What the runs before have laid, which stays where it is.
    fn fixed_pieces(&self) -> Vec<Piece> {
        let mut pieces = Vec::new();
        for run in &self.runs {
            for (half, net) in run.halves.iter().zip(self.nets) {
                let pen = Pen {
                    net,
                    width: run.sizes.0,
                    layer: run.layer,
                };
                pieces.extend(half.windows(2).map(|leg| Piece::Leg(pen, leg[0], leg[1])));
            }
            if let Some(End::Vias(vias)) = &run.to {
                pieces.extend(vias.iter().map(|via| Piece::Via(drill_of(via), via.at)));
            }
        }
        pieces
    }

    /// The two pads of the pair under the pointer, by net, other than those the run starts on.
    fn pads_at(&self, pointer: Point) -> Option<[Point; 2]> {
        let layers = only(self.run.layer);
        let look = |at, net, reach| Look { at, reach, layers, net };
        let is_new = |at: Point| !self.run.from.contains(&at);
        // Each half is looked for by itself, as an area of another net may lie nearer under its pad.
        let near = |net| {
            find(&self.world, look(pointer, Some(net), self.options.reach))
                .filter(|spot| is_new(spot.at) && matches!(spot.item, ItemId::Pad(..) | ItemId::Via(_)))
        };
        let spot = self
            .nets
            .map(near)
            .into_iter()
            .flatten()
            .min_by(|a, b| a.at.distance(pointer).total_cmp(&b.at.distance(pointer)))?;
        let other_net = if spot.net == self.nets[0] {
            self.nets[1]
        } else {
            self.nets[0]
        };
        let other =
            find(&self.world, look(spot.at, Some(other_net), PARTNER_REACH)).filter(|other| is_new(other.at))?;
        Some(match spot.net == self.nets[0] {
            true => [spot.at, other.at],
            false => [other.at, spot.at],
        })
    }

    pub(super) fn on_grid(&self, at: Point) -> Point {
        let grid = self.options.grid.max(1);
        let near = |v: i64| (v + grid / 2).div_euclid(grid) * grid;
        Point::new(near(at.x), near(at.y))
    }

    /// What a track of the pair asks others to keep.
    pub(super) fn clearance(&self) -> ecad_model::Nm {
        let pen = Pen {
            net: self.nets[0],
            width: self.width,
            layer: self.run.layer,
        };
        clearance(&self.world, pen, self.run.from[0])
    }

    fn cost(&self) -> Cost {
        Cost::new(self.options.corners, 2 * self.width + self.gap, self.clearance())
    }

    fn plain(&self, start: Point, to: Point, heading: Option<Heading>) -> Path {
        let cost = self.cost();
        let ways = cost.corners.ways(start, to).into_iter().flatten();
        let best = ways.min_by(|a, b| {
            cost.of(*a, heading, true, true)
                .total_cmp(&cost.of(*b, heading, true, true))
        });
        best.map_or_else(|| Path::at(start), Path::along)
    }

    fn stopping(&mut self, start: Point, to: Point) -> (Path, bool) {
        let cost = self.cost();
        let Some(way) = cost.corners.ways(start, to).into_iter().flatten().next() else {
            return (Path::at(start), start == to);
        };
        let (free, end) = free_part(&mut self.wide, way);
        (Path::along(free), end == to)
    }

    fn walking(&mut self, start: Point, to: Point, heading: Option<Heading>) -> (Path, bool) {
        let goal = nearest_free(&mut [&mut self.wide], to);
        let cost = self.cost();
        let before = Path::at(start);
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
        let spare = self.clearance().max(self.width / 2);
        let path = tidy(&mut self.wide, path, heading, &cost, spare);
        (path, arrives && goal == Some(to))
    }
}

pub(super) fn middle_of(pads: [Point; 2]) -> Point {
    Point::new((pads[0].x + pads[1].x) / 2, (pads[0].y + pads[1].y) / 2)
}
