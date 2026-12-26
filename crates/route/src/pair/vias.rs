//! Two vias side by side where the middle line ends, across its last leg, each half to its own side, as far apart
//! as the pitch of the pair or as the vias and the clearance between them need.

use ecad_model::{Point, Via};

use super::halves::side_of;
use super::{End, Head, PairRoute};
use crate::clash::Clash;
use crate::push::drill_of;
use crate::room::Room;
use crate::route::drill;
use crate::shape::Path;
use crate::tool::{Pen, Tool};
use ecad_rules::{Constraint, Item};

impl PairRoute {
    /// The vias that the next click lays at the end of a middle line, if another layer was asked for.
    pub(super) fn vias_at(&self, middle: &Path) -> Option<End> {
        let (_, span) = self.next?;
        let end = middle.end()?;
        let whole = self.run.middle.points().iter().chain(middle.points().iter().skip(1));
        let mut whole: Vec<Point> = whole.copied().collect();
        whole.dedup();
        let [.., before, last] = whole[..] else { return None };
        let length = before.distance(last).max(1.0);
        let left = (
            -(last.y - before.y) as f64 / length,
            (last.x - before.x) as f64 / length,
        );
        let side = side_of(&whole, self.run.from[0]);
        let kind = self.world.board().kind_of_span(span);
        let drills = self
            .nets
            .map(|net| drill(&self.world, net, end, kind, span.layers, self.options.via));
        let size = drills.iter().map(|d| d.size).max().unwrap_or(0);
        let apart = ((self.width + self.gap).max(size + self.clearance()) as f64) / 2.0;
        let at = |sign: f64| {
            Point::new(
                end.x + (left.0 * sign * apart).round() as i64,
                end.y + (left.1 * sign * apart).round() as i64,
            )
        };
        Some(End::Vias(Box::new([drills[0].via(at(side)), drills[1].via(at(-side))])))
    }

    /// Whether the vias of the head, if any, have room, and whether each half keeps clear of the other half's vias,
    /// those it ends on and those it leaves from.
    pub(super) fn vias_clear(&mut self, head: &Head) -> bool {
        let ends = match &head.to {
            Some(End::Vias(vias)) => vias.to_vec(),
            _ => Vec::new(),
        };
        let of_board = ends.iter().all(|via| self.via_room(via).is_clear(via.at, via.at));
        let starts = match self.runs.last().map(|run| &run.to) {
            Some(Some(End::Vias(vias))) => vias.to_vec(),
            _ => Vec::new(),
        };
        of_board
            && ends
                .iter()
                .chain(&starts)
                .all(|via| self.clear_of_via(&head.halves, via))
    }

    /// Whether the half of the other net keeps from a via what the rules ask between their nets, as neither is on
    /// the board yet for a room to see.
    fn clear_of_via(&self, halves: &[Vec<Point>; 2], via: &Via) -> bool {
        let other = usize::from(via.net == self.nets[0]);
        let pen = Pen {
            net: self.nets[other],
            width: self.width,
            layer: self.run.layer,
        };
        halves[other].windows(2).all(|leg| {
            let track = pen.leg(leg[0], leg[1]);
            let asked = self.world.rules().ask(
                Constraint::Clearance,
                Item::Track(&track),
                Some(Item::Via(via)),
                Some(pen.layer),
            );
            let middle = via.at.distance(crate::shape::on_leg(via.at, leg[0], leg[1]));
            middle - (via.size + self.width) as f64 / 2.0 >= asked.least() as f64 - 2.0
        })
    }

    pub(super) fn via_clashes(&mut self, head: &Head) -> Vec<Clash> {
        let Some(End::Vias(vias)) = &head.to else {
            return Vec::new();
        };
        vias.iter()
            .flat_map(|via| self.via_room(via).clashes(via.at, via.at))
            .collect()
    }

    /// The room for a via of this size and net, which is kept, as every move asks again.
    fn via_room(&mut self, via: &Via) -> &mut Room {
        let tool = Tool::Via(drill_of(via));
        let at = self.via_rooms.iter().position(|room| *room.tool() == tool);
        let at = at.unwrap_or_else(|| {
            self.via_rooms
                .push(Room::new(self.world.clone(), tool, self.options.corners));
            self.via_rooms.len() - 1
        });
        &mut self.via_rooms[at]
    }
}
