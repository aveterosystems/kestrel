//! What is drawn of copper that is not on the board yet.

use std::sync::Arc;

use ecad_edit::{Change, Command, Item as Gone, Laying as Step, Outcome};
use ecad_model::{Board, Nm, Point};
use ecad_render::{Item, Laying, Mark, Tone};
use ecad_route::{Clash, Laid, Preview};
use ecad_rules::ItemId;

use super::UnderWay;
use crate::{
    drawings::{DrawingId, board::shown::follow},
    workspace::Workspace,
};

/// The most places to go to that are marked. A supply net may have hundreds.
const MOST_TARGETS: usize = 32;

/// The board without what goes, to draw it with. `None` when nothing goes.
pub(super) fn without(board: &Board, gone: &[Gone]) -> Option<Outcome> {
    let command = Command::Route {
        what: Step::Route,
        remove: gone.to_vec(),
        add: vec![],
    };
    (!gone.is_empty()).then(|| command.on(board).ok()).flatten()
}

/// Copper to draw, with the distance it asks others to keep and what is in its way.
pub(super) fn picture(laid: &[&Laid], gap: Nm, in_the_way: &[Clash]) -> Laying {
    let things = in_the_way
        .iter()
        .filter_map(|clash| Some((drawn(clash.item?), clash.wanted)));
    Laying {
        tracks: laid.iter().flat_map(|laid| laid.tracks.iter().copied()).collect(),
        vias: laid.iter().flat_map(|laid| laid.vias.iter().cloned()).collect(),
        gap,
        in_the_way: things.collect(),
        ..Laying::default()
    }
}

/// The same of what a click is still to lay in part.
fn under_way(preview: &Preview, gap: Nm, in_the_way: &[Clash]) -> Laying {
    let mut picture = picture(&[&preview.fixed, &preview.pushed], gap, in_the_way);
    picture.vias.extend(preview.head.vias.iter().cloned());
    picture.coming = preview.head.tracks.clone();
    picture
}

impl Workspace {
    /// What is being laid or dragged now.
    pub(crate) fn laying(&self) -> Option<Arc<Laying>> {
        let mut picture = match &self.routing.now {
            Some(UnderWay::Track(track)) => {
                let preview = &track.preview;
                // One of the two is enough: round the track, or round everything else.
                let gap = if self.shades_clearance() {
                    0
                } else {
                    track.route.clearance()
                };
                let mut picture = under_way(preview, gap, &track.in_the_way);
                if !self.settings.routing.lay_last_leg && track.route.leaves_last_leg() {
                    picture.ahead.extend(picture.coming.pop());
                }
                picture
            }
            Some(UnderWay::Search(search)) => picture(&[&search.fixed], 0, &[]),
            Some(UnderWay::Drag(dragging)) => picture(&[&dragging.now.laid], 0, &dragging.in_the_way),
            Some(UnderWay::Pair(pair)) => under_way(&pair.preview, 0, &pair.preview.clashes),
            Some(UnderWay::Bus(bus)) => under_way(&bus.preview, 0, &bus.preview.clashes),
            Some(UnderWay::Tune(tuning)) => picture(&[&tuning.now.laid], 0, &tuning.now.clashes),
            None => match &self.editing.carried {
                Some(carried) if !carried.brought.laid.tracks.is_empty() => picture(&[&carried.brought.laid], 0, &[]),
                _ => self.via_to_come()?,
            },
        };
        picture.held_by = self.held_by();
        if let Some(hidden) = self.routing.hidden() {
            // Without what is dragged, the rest has other numbers.
            let has_number = |(item, gap)| Some((follow_one(&hidden.change, item)?, gap));
            picture.in_the_way = picture.in_the_way.into_iter().filter_map(has_number).collect();
            picture.held_by = picture.held_by.and_then(has_number);
        }
        Some(Arc::new(picture))
    }

    fn via_to_come(&self) -> Option<Laying> {
        if self.pointer.spot.is_none_or(|spot| spot.0 != DrawingId::Board) {
            return None;
        }
        let placed = match self.tool {
            "via" => self.routing.via.as_ref()?.as_ref().ok()?,
            "testpoint" => return self.test_point_picture(),
            _ => return None,
        };
        let laid = Laid {
            vias: vec![placed.via.clone()],
            ..Laid::default()
        };
        Some(picture(&[&laid], 0, &placed.clashes))
    }

    /// What was laid last, until the drawing of the board has it.
    pub(crate) fn landed(&self) -> Option<(u64, Arc<Laying>)> {
        self.routing.landed.clone()
    }

    /// What a thing is called on the board as it is drawn, which is without what is dragged. `None` for that.
    pub(crate) fn unless_dragged(&self, item: Item) -> Option<Item> {
        match self.routing.hidden() {
            Some(hidden) => follow_one(&hidden.change, item),
            None => Some(item),
        }
    }

    /// The end of the track, and where its net is still open.
    pub(crate) fn routing_marks(&self) -> Vec<Mark> {
        let hold = self.hold_mark();
        let Some(track) = self.routing.track() else {
            return hold.into_iter().collect();
        };
        let end = track.preview.end;
        let has_arrived = |at: &Point| track.preview.on.is_some() && track.preview.arrives && *at == end;
        let mut targets: Vec<Point> = track.targets.iter().copied().filter(|at| !has_arrived(at)).collect();
        targets.sort_by(|a, b| end.distance(*a).total_cmp(&end.distance(*b)));
        targets.truncate(MOST_TARGETS);
        let is_near = |n: usize| (n == 0 && track.preview.on.is_none()).then_some(end);
        let marks = targets
            .into_iter()
            .enumerate()
            .map(|(n, at)| Mark::Target(at, is_near(n)));
        marks.chain(hold).chain([Mark::Dot(end, Tone::Gold)]).collect()
    }
}

fn follow_one(change: &Change, item: Item) -> Option<Item> {
    item.follow(|item| follow(std::slice::from_ref(change), item))
}

/// The thing on the board that something in the way is drawn with.
pub(crate) fn drawn(item: ItemId) -> Item {
    match item {
        ItemId::Track(n) => Item::Track(n),
        ItemId::Via(n) => Item::Via(n),
        ItemId::Zone(n) => Item::Zone(n),
        ItemId::Shape(n) => Item::Shape(n),
        ItemId::Text(n) => Item::Text(n),
        ItemId::Pad(f, n) => Item::Pad(f, n),
        ItemId::FootprintZone(f, n) => Item::PartZone(f, n),
        ItemId::PropertyText(f, n) => Item::Property(f, n),
        ItemId::FootprintText(f, n) => Item::PartText(f, n),
        ItemId::Footprint(f) | ItemId::FootprintShape(f, _) => Item::Footprint(f),
    }
}
