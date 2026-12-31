//! Leaving and reaching a pad on a narrower track. One that is wider than the pad is as wide as the pad there. A net
//! with a neck-down of its own takes that, and also where the full width has no room at the pad. It is as short as it can
//! be and never longer than allowed.

use std::sync::Arc;

use ecad_model::{Nm, Point, TrackShape};
use ecad_rules::{Item, ItemId};

use super::head::Head;
use super::sizes::widths;
use super::stage::Stage;
use super::{Mode, Route, Spot};
use crate::clash::Clash;
use crate::neck_length;
use crate::pin_widths::{PAST, across, short_side};
use crate::push::Pushed;
use crate::room::Room;
use crate::shape::{Corners, Path};
use crate::tool::{Pen, Tool};
use crate::world::World;

/// The narrower track at a pad, beside the full width that is being laid.
pub(super) struct Neck {
    pub pen: Pen,
    /// How long it is past the edge of the pad.
    shortest: Nm,
    longest: Nm,
    room: Room,
}

/// The neck-downs of a route: out of the pad at its start, and into the one at its end.
pub(super) const OUT: usize = 0;
pub(super) const IN: usize = 1;

/// How many lengths are tried in each direction.
const LENGTHS: Nm = 16;

/// How many ways out of a pad, and into one, are tried, the best first.
const MOST_WAYS: usize = 3;

/// Enough halvings to find the edge of any pad to a nanometre.
const HALVINGS: usize = 40;

// shortcut: a neck-down is one straight leg in a direction of the board, give it a corner and the pad's own directions
// once pads at odd angles need them
const DIRECTIONS: [Point; 8] = {
    const fn to(x: Nm, y: Nm) -> Point {
        Point { x, y }
    }
    // Those that every kind of corner allows come first.
    [
        to(1, 0),
        to(0, 1),
        to(-1, 0),
        to(0, -1),
        to(1, 1),
        to(-1, 1),
        to(-1, -1),
        to(1, -1),
    ]
};

impl Neck {
    /// For the pad at a place. `None` when it needs none, or nothing narrower is allowed there.
    fn new(
        world: &Arc<World>,
        full: Pen,
        corners: Corners,
        (at, pad): (Point, ItemId),
        has_room: bool,
    ) -> Option<Self> {
        let item = pad.find(world.board())?;
        let Item::Pad(_, pad) = item else {
            return None;
        };
        let outline = world.rules().outline(item, full.layer);
        let across = across((short_side(&pad.on(full.layer)), &outline), at, full.width);
        let is_slim = across < full.width;
        let (width, shortest, longest) = match world.board().neck_of(full.net) {
            Some(own) if is_slim || !has_room => (own.width, 0, own.longest),
            None if is_slim => {
                let width = across.max(widths(world, full.net, full.layer, at).least);
                let copper = neck_length::copper(world.board());
                (width, PAST, neck_length::longest(width, full.width, copper).max(PAST))
            }
            _ => return None,
        };
        let pen = Pen { width, ..full };
        (width < full.width).then(|| Self {
            pen,
            shortest,
            longest,
            room: Room::new(world.clone(), Tool::Track(pen), corners),
        })
    }

    pub fn clashes(&mut self, a: Point, b: Point) -> Vec<Clash> {
        self.room.clashes(a, b)
    }
}

impl Route {
    /// The head to a place, by way of neck-downs where the pads it leaves and reaches need them.
    pub(super) fn head_onto(&mut self, wanted: Point, on: Option<Spot>, most_work: u64) -> Head {
        (self.head.exit, self.head.entry) = Default::default();
        let from = self.origin;
        let own = from.item.filter(|_| self.stages.is_empty());
        let ways = own.map_or_else(Vec::new, |item| self.necks_at(OUT, from.at, item, wanted));
        let mut nearest = None;
        for end in ways.into_iter().take(MOST_WAYS) {
            self.head.exit = Path::through([from.at, end]);
            if on.is_none() && from.at.distance(wanted) <= from.at.distance(end) {
                break;
            }
            let head = self.head_from_neck(wanted, on, most_work);
            if head.arrives {
                return head;
            }
            nearest.get_or_insert(head);
        }
        if let Some(head) = nearest {
            return head;
        }
        if !self.head.exit.is_empty() {
            // The pointer is still nearer to the pad than the end of the neck-down, so there is nothing to lay yet.
            self.head.exit = Path::default();
            return self.no_head();
        }
        self.head_from_neck(wanted, on, most_work)
    }

    fn head_from_neck(&mut self, wanted: Point, on: Option<Spot>, most_work: u64) -> Head {
        self.head.entry = Path::default();
        let into = on.and_then(|pad| self.head_into(pad, most_work));
        into.unwrap_or_else(|| self.head_at_full_width(wanted, on, most_work))
    }

    /// The head onto a pad that it reaches on a neck-down. `None` when the pad needs none or there is no way.
    fn head_into(&mut self, pad: Spot, most_work: u64) -> Option<Head> {
        if self.next.is_some() {
            return None;
        }
        let ways = self.necks_at(IN, pad.at, pad.item, self.start_of_head());
        for start in ways.into_iter().take(MOST_WAYS) {
            self.head.entry = Path::through([start, pad.at]);
            let head = self.head_with_via(start, None, most_work);
            if head.arrives {
                let on = Some(pad);
                return Some(Head { on, ..head });
            }
        }
        self.head.entry = Path::default();
        None
    }

    /// Whether a neck-down leads out of the pad at the start.
    pub(super) fn can_leave_on_neck(&mut self) -> bool {
        let from = self.origin;
        from.item
            .is_some_and(|item| !self.necks_at(OUT, from.at, item, from.at).is_empty())
    }

    /// Where the neck-downs of a pad end, one for each direction with room, the best to go on to `to` from first.
    fn necks_at(&mut self, end: usize, at: Point, pad: ItemId, to: Point) -> Vec<Point> {
        let has_room = self.room.is_clear(at, at);
        self.necks[end] = Neck::new(&self.world, self.pen, self.options.corners, (at, pad), has_room);
        if self.necks[end].is_none() {
            return Vec::new();
        }
        let count = if self.options.corners == Corners::Ninety { 4 } else { 8 };
        let ends = DIRECTIONS[..count]
            .iter()
            .filter_map(|&by| self.neck_along(end, (at, pad, by), to));
        let mut ends: Vec<Point> = ends.collect();
        let corners = self.options.corners;
        ends.sort_by(|a, b| {
            let length = |end: &Point| at.distance(*end) + corners.distance(*end, to);
            length(a).total_cmp(&length(b))
        });
        ends
    }

    /// The end of the shortest neck-down in a direction, from which the full width has room.
    fn neck_along(&mut self, end: usize, (at, pad, by): (Point, ItemId, Point), goal: Point) -> Option<Point> {
        let to = |steps: Nm| at + Point::new(by.x * steps, by.y * steps);
        let edge = self.steps_to_edge(at, pad, by)?;
        let neck = self.necks[end].as_mut()?;
        let step = (by.x as f64).hypot(by.y as f64);
        let [least, most] = [neck.shortest, neck.longest].map(|long| (long as f64 / step) as Nm);
        // Between two pads close to each other the first neck-down goes half of the way, and the other the rest.
        let share = if end == OUT { 0.5 } else { 1.0 };
        let least = least.min(((at.distance(goal) * share / step) as Nm - edge).max(0));
        for n in 0..=LENGTHS {
            let end = to(edge + least + (most - least) * n / LENGTHS);
            if !neck.room.is_clear(at, end) {
                return None;
            }
            if self.room.is_clear(end, end) {
                return Some(end);
            }
        }
        (self.options.mode == Mode::Mark).then(|| to(edge + least))
    }

    /// How many steps from the middle of a pad its edge is.
    fn steps_to_edge(&self, at: Point, pad: ItemId, by: Point) -> Option<Nm> {
        let item = pad.find(self.world.board())?;
        let outline =
            ecad_rules::shape::outline(item, self.pen.layer, self.world.board(), |_, _, _| Default::default());
        let bounds = outline.bounds;
        let (mut inside, mut outside) = (0, (bounds.max.x - bounds.min.x).max(bounds.max.y - bounds.min.y) + 1);
        for _ in 0..HALVINGS {
            let middle = (inside + outside) / 2;
            match outline.contains(at + Point::new(by.x * middle, by.y * middle)) {
                true => inside = middle,
                false => outside = middle,
            }
        }
        Some(inside)
    }

    /// The tracks of a neck-down.
    pub(super) fn neck_tracks(&self, end: usize, path: &Path) -> Vec<ecad_model::Track> {
        let pen = self.necks[end].as_ref().map(|neck| neck.pen);
        let legs = pen
            .into_iter()
            .flat_map(|pen| path.legs().map(move |(a, b)| pen.leg(a, b)));
        legs.collect()
    }

    /// What a click fixes of a neck-down.
    pub(super) fn neck_stage(&self, end: usize, path: Path, on: Option<Spot>, pushed: &Pushed) -> Option<Stage> {
        let pen = self.necks[end].as_ref()?.pen;
        let line = |(start, end)| TrackShape::Line { start, end };
        (!path.is_empty()).then(|| Stage {
            shapes: path.legs().map(line).collect(),
            path,
            corners: self.options.corners,
            pen,
            via: None,
            on,
            leads_to: self.pen.layer,
            pushed: pushed.clone(),
            is_neck: true,
            goes_with_next: on.is_none(),
        })
    }
}
