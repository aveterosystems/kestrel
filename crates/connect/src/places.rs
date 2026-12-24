//! Which slot each item of the board is in, and what changed from one board to the next.

use std::sync::Arc;

use ecad_model::*;
use rayon::prelude::*;

use crate::item::{Item, ItemId, Slot};
use crate::items::Items;
use crate::kept::kept;

/// In the order of the board's own lists. `None` is for items without copper.
#[derive(Clone, Default)]
pub(crate) struct Places {
    tracks: Vec<Option<Slot>>,
    vias: Vec<Option<Slot>>,
    shapes: Vec<Option<Slot>>,
    /// A list for each footprint.
    pads: Vec<Vec<Option<Slot>>>,
    /// A list for each footprint.
    drawn: Vec<Vec<Option<Slot>>>,
    /// A list for each zone.
    fills: Vec<Vec<Option<Slot>>>,
}

impl Places {
    pub fn get(&self, id: ItemId) -> Option<Slot> {
        match id {
            ItemId::Track(i) => *self.tracks.get(i)?,
            ItemId::Via(i) => *self.vias.get(i)?,
            ItemId::Shape(i) => *self.shapes.get(i)?,
            ItemId::Pad { footprint, pad } => *self.pads.get(footprint)?.get(pad)?,
            ItemId::Drawn { footprint, shape } => *self.drawn.get(footprint)?.get(shape)?,
            ItemId::Fill { zone, fill } => *self.fills.get(zone)?.get(fill)?,
        }
    }

    pub fn set(&mut self, id: ItemId, slot: Slot) {
        let place = match id {
            ItemId::Track(i) => &mut self.tracks[i],
            ItemId::Via(i) => &mut self.vias[i],
            ItemId::Shape(i) => &mut self.shapes[i],
            ItemId::Pad { footprint, pad } => &mut self.pads[footprint][pad],
            ItemId::Drawn { footprint, shape } => &mut self.drawn[footprint][shape],
            ItemId::Fill { zone, fill } => &mut self.fills[zone][fill],
        };
        *place = Some(slot);
    }

    fn all(&self) -> impl Iterator<Item = (ItemId, Slot)> + '_ {
        let tracks = self.tracks.iter().enumerate().map(|(i, &s)| (ItemId::Track(i), s));
        let vias = self.vias.iter().enumerate().map(|(i, &s)| (ItemId::Via(i), s));
        let shapes = self.shapes.iter().enumerate().map(|(i, &s)| (ItemId::Shape(i), s));
        let pads = self.pads.iter().enumerate().flat_map(|(footprint, slots)| {
            let slots = slots.iter().enumerate();
            slots.map(move |(pad, &s)| (ItemId::Pad { footprint, pad }, s))
        });
        let fills = self.fills.iter().enumerate().flat_map(|(zone, slots)| {
            let slots = slots.iter().enumerate();
            slots.map(move |(fill, &s)| (ItemId::Fill { zone, fill }, s))
        });
        let drawn = self.drawn.iter().enumerate().flat_map(|(footprint, slots)| {
            let slots = slots.iter().enumerate();
            slots.map(move |(shape, &s)| (ItemId::Drawn { footprint, shape }, s))
        });
        let every = tracks.chain(vias).chain(pads).chain(shapes).chain(drawn).chain(fills);
        every.filter_map(|(id, slot)| Some((id, slot?)))
    }

    /// Goes from one board to the next. Items that stayed keep their slot and get their new number.
    /// Gives the slots of those that went, and those that came or changed.
    pub fn follow(&mut self, old: &Board, new: &Board, items: &mut Items) -> (Vec<Slot>, Vec<Item>) {
        let mut stays = vec![true; items.len()];
        items.iter().for_each(|(slot, _)| stays[slot as usize] = false);
        let came = self.carry_over(old, new);
        for (id, slot) in self.all() {
            stays[slot as usize] = true;
            items[slot].id = id;
        }
        let went = (0..).zip(stays).filter(|(_, stays)| !stays).map(|(slot, _)| slot);
        let copper: LayerSet = new.copper().collect();
        let came = came.into_par_iter().filter_map(|id| Item::new(id, new, copper));
        (went.collect(), came.collect())
    }

    /// Moves every slot to where its item is now, and gives the items that have none yet.
    fn carry_over(&mut self, old: &Board, new: &Board) -> Vec<ItemId> {
        let mut came = Vec::new();
        if !Arc::ptr_eq(&old.tracks, &new.tracks) {
            let places = kept(&old.tracks, &new.tracks, PartialEq::eq, |t| {
                let (start, end) = ends(t);
                (start, end, t.layer, t.net)
            });
            came.extend(carry(&mut self.tracks, places).map(ItemId::Track));
        }
        if !Arc::ptr_eq(&old.vias, &new.vias) {
            let places = kept(&old.vias, &new.vias, PartialEq::eq, |v| (v.at, v.span, v.net));
            came.extend(carry(&mut self.vias, places).map(ItemId::Via));
        }
        if !Arc::ptr_eq(&old.shapes, &new.shapes) {
            let places = kept(&old.shapes, &new.shapes, PartialEq::eq, |s| (s.layer, s.width, s.src));
            came.extend(carry(&mut self.shapes, places).map(ItemId::Shape));
        }
        if !Arc::ptr_eq(&old.footprints, &new.footprints) {
            let places = kept(&old.footprints, &new.footprints, Arc::ptr_eq, Arc::as_ptr);
            carry(&mut self.drawn, places.clone()).for_each(drop);
            for footprint in carry(&mut self.pads, places) {
                let Footprint { pads, shapes, .. } = &*new.footprints[footprint];
                came.extend((0..pads.len()).map(|pad| ItemId::Pad { footprint, pad }));
                came.extend((0..shapes.len()).map(|shape| ItemId::Drawn { footprint, shape }));
            }
        }
        if !Arc::ptr_eq(&old.zones, &new.zones) {
            let places = kept(&old.zones, &new.zones, Arc::ptr_eq, Arc::as_ptr);
            for zone in carry(&mut self.fills, places) {
                let count = new.zones[zone].fills.len();
                came.extend((0..count).map(|fill| ItemId::Fill { zone, fill }));
            }
        }
        self.make_room(new);
        came
    }

    fn make_room(&mut self, board: &Board) {
        for (slots, footprint) in self.pads.iter_mut().zip(board.footprints.iter()) {
            slots.resize(footprint.pads.len(), None);
        }
        for (slots, footprint) in self.drawn.iter_mut().zip(board.footprints.iter()) {
            slots.resize(footprint.shapes.len(), None);
        }
        for (slots, zone) in self.fills.iter_mut().zip(board.zones.iter()) {
            slots.resize(zone.fills.len(), None);
        }
    }
}

fn ends(track: &Track) -> (Point, Point) {
    match track.shape {
        TrackShape::Line { start, end } => (start, end),
        TrackShape::Arc(arc) => (arc.start, arc.end),
    }
}

/// Puts what is kept in its new order, leaves the rest empty and says where that is.
fn carry<P: Default>(places: &mut Vec<P>, kept: Vec<Option<usize>>) -> impl Iterator<Item = usize> {
    let mut old = std::mem::take(places);
    let from = kept.iter().map(|k| k.and_then(|k| old.get_mut(k)).map(std::mem::take));
    places.extend(from.map(Option::unwrap_or_default));
    let came = kept.into_iter().enumerate();
    came.filter(|(_, k)| k.is_none()).map(|(i, _)| i)
}
