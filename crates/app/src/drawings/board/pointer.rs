//! What a click, a box or the pointer means on the board.

use ecad_model::{NetId, Point, Rect};
use ecad_render::Item;
use gpui::{App, Context};

use crate::{
    drawings::{DrawingId, pointer::UnderPointer},
    workspace::{Selection, Workspace},
};

impl Workspace {
    /// The likeliest thing at a place that the filter lets through.
    pub(crate) fn board_thing_at(&self, at: Point, cx: &App) -> Option<Item> {
        let list = self.board_canvas.read(cx).drawer().pick(at);
        list.into_iter().map(owner).find(|i| self.filter_allows(*i))
    }

    pub(crate) fn filter_allows(&self, item: Item) -> bool {
        let [parts, pads, tracks, vias, areas] = self.board_shows.filter;
        match item {
            Item::Footprint(_) => parts,
            Item::Pad(..) => pads,
            Item::Track(_) => tracks,
            Item::Via(_) => vias,
            Item::Zone(_) | Item::PartZone(..) => areas && self.design.scene.net(item) != NetId::NONE,
            _ => false,
        }
    }

    /// What a click on something selects. A pad stands for its part first, and for its net once the part is selected.
    fn board_item_meant(&self, item: Item, net: bool) -> Selection {
        let on = self.design.scene.net(item);
        match item {
            Item::Track(i) => Selection::Tracks(vec![i as usize]),
            Item::Via(i) => Selection::Vias(vec![i as usize]),
            Item::Footprint(i) => Selection::Parts(vec![i as usize]),
            Item::Pad(i, _) => {
                let net = net || !self.board_shows.filter[0] || self.selected_parts().contains(&(i as usize));
                if net && on != NetId::NONE {
                    Selection::Net(on)
                } else {
                    Selection::Parts(vec![i as usize])
                }
            }
            _ if on != NetId::NONE => Selection::Net(on),
            _ => Selection::Nothing,
        }
    }

    /// What a click on something, or on nothing, selects.
    pub(crate) fn board_meant(&self, thing: Option<Item>, net: bool) -> Selection {
        thing.map_or(Selection::Nothing, |i| self.board_item_meant(i, net))
    }

    pub(crate) fn board_click(&mut self, at: Point, thing: Option<Item>, add: bool, net: bool, cx: &mut Context<Self>) {
        if self.tool == "measure" {
            self.pointer.measured = match self.pointer.measured {
                Some((a, None)) => Some((a, Some(at))),
                _ => Some((at, None)),
            };
            cx.notify();
            return;
        }
        let pick = match thing {
            // Adding is always about parts and copper, never a whole net.
            Some(Item::Pad(i, _)) if add => Selection::Parts(vec![i as usize]),
            Some(i) => self.board_item_meant(i, net),
            None => Selection::Nothing,
        };
        if add && matches!(pick, Selection::Nothing | Selection::Net(_)) {
            return;
        }
        let pick = if add { self.selection.joined(pick) } else { pick };
        self.pointer.clicked = Some((DrawingId::Board, at));
        self.select(pick, false, cx);
    }

    /// Takes what is in a box: whole things when it was drawn to the right, and all it touches when to the left.
    pub(crate) fn board_box(&self, area: Rect, touching: bool, cx: &App) -> Selection {
        let list = {
            let b = self.board_canvas.read(cx).drawer();
            b.scene.pick_box(&b.view(), area, touching)
        };
        // shortcut: a selection holds one kind of thing, so parts win over tracks and tracks over vias. Mixed ones
        // are needed once copper can be edited.
        let kind = |f: fn(Item) -> Option<u32>| -> Vec<usize> {
            let mut l: Vec<_> = list
                .iter()
                .filter(|i| self.filter_allows(**i))
                .filter_map(|i| f(*i))
                .collect();
            l.dedup();
            l.into_iter().map(|i| i as usize).collect()
        };
        let parts = kind(|i| if let Item::Footprint(i) = i { Some(i) } else { None });
        let tracks = kind(|i| if let Item::Track(i) = i { Some(i) } else { None });
        let vias = kind(|i| if let Item::Via(i) = i { Some(i) } else { None });
        match (parts.is_empty(), tracks.is_empty(), vias.is_empty()) {
            (false, ..) => Selection::Parts(parts),
            (_, false, _) => Selection::Tracks(tracks),
            (.., false) => Selection::Vias(vias),
            _ => Selection::Nothing,
        }
    }

    /// How far it is between the two ends being measured.
    pub(crate) fn measured_note(&self) -> Option<UnderPointer> {
        let unit = self.unit();
        let (a, b, _) = self.measured_span().filter(|_| self.tool == "measure")?;
        let by = b - a;
        Some(UnderPointer {
            name: unit.full(a.distance(b), 3),
            about: format!(
                "{} across, {} down",
                unit.show(by.x as f64, 3),
                unit.show(by.y as f64, 3)
            ),
        })
    }

    pub(crate) fn describe_on_board(&self, item: Item) -> Option<UnderPointer> {
        let design = &self.design;
        let unit = self.unit();
        let net = design.net_name(design.scene.net(item));
        let (name, about) = match item {
            Item::Track(i) => {
                let t = design.board.tracks.get(i as usize)?;
                let about = format!("{}, {} wide", design.layer_name(t.layer), unit.full(t.width as f64, 3));
                (net, about)
            }
            Item::Via(i) => {
                let v = design.board.vias.get(i as usize)?;
                (net, format!("Via, {}", unit.full(v.size as f64, 2)))
            }
            Item::Pad(i, k) => {
                let f = design.board.footprints.get(i as usize)?;
                let number = &f.pads.get(k as usize)?.number;
                (format!("{} pin {number}", f.reference()), net)
            }
            Item::Footprint(i) => {
                let f = design.board.footprints.get(i as usize)?;
                (f.reference().to_owned(), f.value().to_owned())
            }
            _ => (net, "Copper area".to_owned()),
        };
        Some(UnderPointer { name, about })
    }
}

/// A part's own texts stand for the part.
pub(crate) fn owner(i: Item) -> Item {
    match i {
        Item::Property(f, _) | Item::PartText(f, _) => Item::Footprint(f),
        i => i,
    }
}
