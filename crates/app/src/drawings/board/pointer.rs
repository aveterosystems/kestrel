//! What a click, a box or the pointer means on the board.

use ecad_model::{NetId, Point, Rect};
use ecad_render::Item;
use gpui::{App, Context};

use crate::{
    drawings::{DrawingId, pointer::UnderPointer},
    workspace::{Selection, Workspace, editable},
};

impl Workspace {
    /// The likeliest thing at a place that the filter lets through.
    pub(crate) fn board_thing_at(&self, at: Point, cx: &App) -> Option<Item> {
        let list = self.board_canvas.read(cx).drawer().pick(at);
        list.into_iter()
            .map(owner)
            .find(|i| self.filter_allows(*i) && editable(*i).is_on(&self.design.board))
    }

    pub(crate) fn filter_allows(&self, item: Item) -> bool {
        let [parts, pads, tracks, vias, areas] = self.board_shows.filter;
        match item {
            Item::Footprint(_) | Item::Property(..) | Item::PartText(..) => parts,
            Item::Pad(..) => pads,
            Item::Track(_) => tracks,
            Item::Via(_) => vias,
            // Areas of no net, such as rule areas, have their own properties; those inside a part do not.
            Item::Zone(_) => areas,
            Item::PartZone(..) => areas && item.net(&self.design.board) != NetId::NONE,
            Item::Shape(_) | Item::Text(_) => true,
        }
    }

    /// What a click on something selects. A pad stands for its part first, and for its net once the part is selected.
    fn board_item_meant(&self, item: Item, net: bool) -> Selection {
        let on = item.net(&self.design.board);
        let net = on != NetId::NONE
            && match item {
                Item::Pad(i, _) => {
                    let selected = !self.is_group() && self.selected_parts().contains(&(i as usize));
                    net || selected || !self.board_shows.filter[0]
                }
                Item::PartZone(..) => true,
                Item::Zone(_) => net,
                _ => false,
            };
        if net {
            Selection::Net(on)
        } else {
            self.with_groups(Selection::of([editable(item)]))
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
        if self.picks_for_rules() && !add {
            return self.pick_for_rules(thing, cx);
        }
        let pick = match thing {
            // Adding is always about parts and copper, never a whole net.
            Some(i) if add => self.with_groups(Selection::of([editable(i)])),
            Some(i) => match self.step_inside(editable(i)).filter(|_| !net) {
                Some(within) => within,
                None => self.board_item_meant(i, net),
            },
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
        let b = self.board_canvas.read(cx).drawer();
        let list = b
            .pick_box(area, touching)
            .into_iter()
            .filter(|i| self.filter_allows(*i));
        let whole = list.filter(|i| match i {
            // The texts of a part go with it.
            Item::Pad(..) | Item::PartZone(..) | Item::Property(..) | Item::PartText(..) => false,
            // Planes are under everything, so touching one says nothing.
            Item::Zone(_) if touching => false,
            _ => editable(*i).is_on(&self.design.board),
        });
        let found = Selection::of(whole.map(editable));
        if touching {
            self.with_groups(found)
        } else {
            self.whole_in_box(found, area)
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
        let id = item.net(&design.board);
        let net = design.net_name(id);
        let (name, mut about) = match item {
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
            Item::Property(i, k) => {
                let f = design.board.footprints.get(i as usize)?;
                let what = &f.properties.get(k as usize)?.name;
                (f.reference().to_owned(), format!("{what}, as a text"))
            }
            Item::Shape(i) => {
                let shape = design.board.shapes.get(i as usize)?;
                let is_measure = shape.src.is_some_and(|src| design.board.dimensions.contains_key(&src));
                let what = if is_measure { "Dimension" } else { "Drawing" };
                (what.to_owned(), design.layer_name(shape.layer).to_owned())
            }
            Item::Text(i) => {
                let t = design.board.texts.get(i as usize)?;
                ("Text".to_owned(), design.layer_name(t.layer).to_owned())
            }
            _ => (net, "Copper area".to_owned()),
        };
        if matches!(item, Item::Track(_) | Item::Via(_) | Item::Pad(..)) && id != NetId::NONE {
            about = format!("{about}\n{}", self.net_in_short(id));
        }
        Some(UnderPointer { name, about })
    }

    /// How long a net is, what it has and its class, for the note beside the pointer.
    fn net_in_short(&self, id: NetId) -> String {
        let net = self.design.net(id);
        let many = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
        let long = self.connections.as_ref().map(|c| c.length_of(id).total() as f64);
        let long = long.map(|long| self.unit().full(long, 2));
        let has = [many(net.vias, "via"), many(net.pins.len(), "pin")];
        let figures: Vec<_> = long.into_iter().chain(has).collect();
        format!("{}\n{} class", figures.join(", "), self.design.class_name(id))
    }
}

/// Texts of a part that are not one of its properties stand for the part.
pub(crate) fn owner(i: Item) -> Item {
    match i {
        Item::PartText(f, _) => Item::Footprint(f),
        i => i,
    }
}
