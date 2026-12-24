//! What a click, a box or the pointer means on the board.

use ecad_model::{NetId, Point, Rect};
use ecad_render::Item;
use gpui::{App, Context};

use crate::{
    drawings::{On, pointer::Under},
    workspace::{Pick, Workspace},
};

impl Workspace {
    /// The likeliest thing at a place that the filter lets through.
    pub fn thing_at(&self, at: Point, cx: &App) -> Option<Item> {
        let list = self.board.read(cx).drawer().pick(at);
        list.into_iter().map(owner).find(|i| self.lets(*i))
    }

    pub fn lets(&self, item: Item) -> bool {
        let [parts, pads, tracks, vias, areas] = self.shows.filter;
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
    fn meant(&self, item: Item, net: bool) -> Pick {
        let on = self.design.scene.net(item);
        match item {
            Item::Track(i) => Pick::Tracks(vec![i as usize]),
            Item::Via(i) => Pick::Vias(vec![i as usize]),
            Item::Footprint(i) => Pick::Parts(vec![i as usize]),
            Item::Pad(i, _) => {
                let net = net || !self.shows.filter[0] || self.picked_parts().contains(&(i as usize));
                if net && on != NetId::NONE {
                    Pick::Net(on)
                } else {
                    Pick::Parts(vec![i as usize])
                }
            }
            _ if on != NetId::NONE => Pick::Net(on),
            _ => Pick::Nothing,
        }
    }

    /// What a click on something, or on nothing, selects.
    pub fn board_meant(&self, thing: Option<Item>, net: bool) -> Pick {
        thing.map_or(Pick::Nothing, |i| self.meant(i, net))
    }

    pub fn board_click(&mut self, at: Point, thing: Option<Item>, add: bool, net: bool, cx: &mut Context<Self>) {
        if self.tool == "measure" {
            self.measure = match self.measure {
                Some((a, None)) => Some((a, Some(at))),
                _ => Some((at, None)),
            };
            cx.notify();
            return;
        }
        let pick = match thing {
            // Adding is always about parts and copper, never a whole net.
            Some(Item::Pad(i, _)) if add => Pick::Parts(vec![i as usize]),
            Some(i) => self.meant(i, net),
            None => Pick::Nothing,
        };
        if add && matches!(pick, Pick::Nothing | Pick::Net(_)) {
            return;
        }
        let pick = if add { self.pick.joined(pick) } else { pick };
        self.clicked = Some((On::Board, at));
        self.select(pick, false, cx);
    }

    /// Takes what is in a box: whole things when it was drawn to the right, and all it touches when to the left.
    pub fn board_box(&self, area: Rect, touching: bool, cx: &App) -> Pick {
        let list = {
            let b = self.board.read(cx).drawer();
            b.scene.pick_box(&b.view(), area, touching)
        };
        // shortcut: a selection holds one kind of thing, so parts win over tracks and tracks over vias. Mixed ones
        // are needed once copper can be edited.
        let kind = |f: fn(Item) -> Option<u32>| -> Vec<usize> {
            let mut l: Vec<_> = list.iter().filter(|i| self.lets(**i)).filter_map(|i| f(*i)).collect();
            l.dedup();
            l.into_iter().map(|i| i as usize).collect()
        };
        let parts = kind(|i| if let Item::Footprint(i) = i { Some(i) } else { None });
        let tracks = kind(|i| if let Item::Track(i) = i { Some(i) } else { None });
        let vias = kind(|i| if let Item::Via(i) = i { Some(i) } else { None });
        match (parts.is_empty(), tracks.is_empty(), vias.is_empty()) {
            (false, ..) => Pick::Parts(parts),
            (_, false, _) => Pick::Tracks(tracks),
            (.., false) => Pick::Vias(vias),
            _ => Pick::Nothing,
        }
    }

    /// How far it is between the two ends being measured.
    pub fn span_note(&self) -> Option<Under> {
        let u = self.unit();
        let (a, b, _) = self.span().filter(|_| self.tool == "measure")?;
        let by = b - a;
        Some(Under {
            name: u.full(a.distance(b), 3),
            about: format!("{} across, {} down", u.show(by.x as f64, 3), u.show(by.y as f64, 3)),
        })
    }

    pub fn under_on_board(&self, item: Item) -> Option<Under> {
        let (d, u) = (&self.design, self.unit());
        let net = d.net_name(d.scene.net(item));
        let (name, about) = match item {
            Item::Track(i) => {
                let t = d.board.tracks.get(i as usize)?;
                let about = format!("{}, {} wide", d.layer_name(t.layer), u.full(t.width as f64, 3));
                (net, about)
            }
            Item::Via(i) => {
                let v = d.board.vias.get(i as usize)?;
                (net, format!("Via, {}", u.full(v.size as f64, 2)))
            }
            Item::Pad(i, k) => {
                let f = d.board.footprints.get(i as usize)?;
                let number = &f.pads.get(k as usize)?.number;
                (format!("{} pin {number}", f.reference()), net)
            }
            Item::Footprint(i) => {
                let f = d.board.footprints.get(i as usize)?;
                (f.reference().to_owned(), f.value().to_owned())
            }
            _ => (net, "Copper area".to_owned()),
        };
        Some(Under { name, about })
    }
}

/// A part's own texts stand for the part.
pub fn owner(i: Item) -> Item {
    match i {
        Item::Property(f, _) | Item::PartText(f, _) => Item::Footprint(f),
        i => i,
    }
}
