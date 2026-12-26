//! Many changes to the parts and nets of a board as one step, which is what an update from the schematic is.
//!
//! What becomes of a part under another footprint is ported from KiCad's `PCB_EDIT_FRAME::ExchangeFootprint` in
//! `pcbnew/pcb_edit_frame.cpp`, except that its fields stay where the user put them.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::*;

use super::add::{New, check_net};
use super::draft::Draft;
use super::setting::set_property;
use super::{Error, check_place};
use crate::item::Item;
use crate::motion::{Motion, move_part, move_zone};

/// What to do to a board. It happens to locked items as well, so leave out what must not.
#[derive(Clone, Debug, Default)]
pub struct Update {
    /// Nets that the board lacks, each with its class. The first gets the number after the board's last one.
    pub nets: Vec<(Arc<str>, NetClass)>,
    /// Nets that are called otherwise now, by the old name and the new one. Their settings go along.
    pub renamed: Vec<(Arc<str>, Arc<str>)>,
    /// Tracks, vias, areas and drawings that go to another net.
    pub copper: Vec<(Item, NetId)>,
    /// Parts to change, by their place on the board.
    pub parts: Vec<(u32, PartUpdate)>,
    /// Parts to take away.
    pub remove: Vec<u32>,
    /// New parts, with where to put them. They stand on the top, as their library has them.
    pub add: Vec<(Point, PartUpdate)>,
}

/// What to change about a part. All that is not here stays as it is.
#[derive(Clone, Debug, Default)]
pub struct PartUpdate {
    /// The footprint it gets, with its library and name. A new part needs one.
    pub footprint: Option<(Arc<str>, Arc<LibraryFootprint>)>,
    /// The symbol it stands for, as in [`Footprint::path`].
    pub link: Option<Arc<str>>,
    /// Fields by name, the reference and value among them. Those that the part lacks are added, out of sight.
    pub fields: Vec<(Arc<str>, Arc<str>)>,
    pub do_not_fit: Option<bool>,
    pub not_in_bom: Option<bool>,
    pub not_in_positions: Option<bool>,
    pub pads: Vec<PadUpdate>,
}

/// What a pad joins.
#[derive(Clone, Debug, Default)]
pub struct PadUpdate {
    /// A place in [`Footprint::pads`], of the new footprint if there is one.
    pub pad: usize,
    pub net: NetId,
    /// The name of its pin.
    pub function: Option<Arc<str>>,
    /// The kind of its pin in KiCad's words.
    pub pin_type: Arc<str>,
}

pub(super) fn update(draft: &mut Draft, to: &Update) -> Result<(), Error> {
    ecad_rules::rename_nets(&mut draft.board, &to.renamed);
    for (name, class) in &to.nets {
        add_net(&mut draft.board, name, class);
    }
    for &(item, net) in &to.copper {
        check_net(&draft.board, net)?;
        match item {
            _ if !item.is_on(&draft.board) => return Err(Error::NoItem(item)),
            Item::Track(n) => draft.track(n).net = net,
            Item::Via(n) => draft.via(n).net = net,
            Item::Zone(n) => draft.zone(n).net = net,
            Item::Shape(n) => draft.shape(n).net = net,
            Item::Footprint(_) | Item::Property(..) | Item::Text(_) => return Err(Error::NoItem(item)),
        }
    }
    for (n, change) in &to.parts {
        let old = part_of(draft, *n)?;
        if let Some((name, from)) = &change.footprint {
            let new = replaced(draft, &old, name, from);
            *draft.part(*n) = new;
        }
        change_part(draft, *n, change)?;
    }
    for (at, new) in &to.add {
        check_place(*at)?;
        let Some((name, from)) = &new.footprint else {
            return Err(Error::Unfit("A new part needs a footprint."));
        };
        let mut part = from_library(draft, name, from);
        part.src = Some(draft.number(None));
        part.place.at = *at;
        for zone in &mut part.zones {
            move_zone(Arc::make_mut(zone), Motion::Shift(*at), &draft.sides);
        }
        if let Item::Footprint(n) = draft.add(New::Footprint(Arc::new(part))) {
            change_part(draft, n, new)?;
        }
    }
    let gone = to.remove.iter().map(|&n| part_of(draft, n).map(|_| Item::Footprint(n)));
    let gone = gone.collect::<Result<_, _>>()?;
    draft.remove(gone);
    Ok(())
}

fn part_of(draft: &Draft, n: u32) -> Result<Arc<Footprint>, Error> {
    let part = draft.board.footprints.get(n as usize);
    part.cloned().ok_or(Error::NoItem(Item::Footprint(n)))
}

/// Adds a net after the last one.
pub(crate) fn add_net(board: &mut Board, name: &Arc<str>, class: &NetClass) {
    let known = board.classes.iter().position(|c| c.name == class.name);
    let class = known.unwrap_or_else(|| {
        let classes = Arc::make_mut(&mut board.classes);
        classes.push(class.clone());
        classes.len() - 1
    });
    let nets = Arc::make_mut(&mut board.nets);
    // The first stands for no net at all.
    if nets.is_empty() {
        nets.push(Net::default());
    }
    nets.push(Net {
        name: name.clone(),
        class: class as u32,
    });
}

/// The footprint as its library has it, with numbers of its own for all that is in it.
fn from_library(draft: &mut Draft, name: &Arc<str>, from: &LibraryFootprint) -> Footprint {
    let mut part = from.footprint.clone();
    let mut numbers: HashMap<u32, u32> = HashMap::new();
    // What draws several things, such as a text box, has one number for all of them.
    let mut number = |src: &mut Source| {
        if let Some(old) = *src {
            *src = Some(*numbers.entry(old).or_insert_with(|| draft.number(None)));
        }
    };
    part.pads.iter_mut().for_each(|p| number(&mut p.src));
    let shapes = part.shapes.iter_mut().chain(&mut part.private.shapes);
    shapes.for_each(|s| number(&mut s.src));
    let zones = part.zones.iter_mut();
    zones.for_each(|z| number(&mut Arc::make_mut(z).src));
    let texts = part.properties.iter_mut().filter_map(|p| p.text.as_mut());
    let texts = texts.chain(&mut part.texts).chain(&mut part.private.texts);
    texts.for_each(|t| number(&mut t.src));
    let free = from.free_texts.iter().filter_map(|old| numbers.get(old)).copied();
    Arc::make_mut(&mut draft.board.free_texts).extend(free);
    part.library = name.clone();
    part.uuid = Arc::default();
    part.locked = false;
    part.path = None;
    part.template = Some(from.text.clone());
    part
}

/// Another footprint in the place of a part, which keeps its fields and how they look.
fn replaced(draft: &mut Draft, old: &Footprint, name: &Arc<str>, from: &LibraryFootprint) -> Footprint {
    let mut part = from_library(draft, name, from);
    let free = draft.board.free_texts.clone();
    if old.side == Side::Bottom {
        move_part(&mut part, &free, Motion::Over(Point::ZERO), &draft.sides);
    }
    let turn = Motion::Turn {
        about: Point::ZERO,
        angle: old.place.angle - part.place.angle,
    };
    move_part(&mut part, &free, turn, &draft.sides);
    move_part(&mut part, &free, Motion::Shift(old.place.at), &draft.sides);
    let mut others = std::mem::take(&mut part.properties);
    let mut properties = old.properties.clone();
    for property in &mut properties {
        let Some(place) = others.iter().position(|p| p.name == property.name) else {
            continue;
        };
        let text = others.remove(place).text;
        if property.text.is_none() {
            property.text = text.map(|t| Text {
                text: property.value.clone(),
                outlines: None,
                ..t
            });
        }
    }
    properties.extend(others);
    Footprint {
        uuid: old.uuid.clone(),
        place: old.place,
        locked: old.locked,
        properties,
        path: old.path.clone(),
        flags: FootprintFlags {
            smd: part.flags.smd,
            through_hole: part.flags.through_hole,
            ..old.flags
        },
        src: old.src,
        ..part
    }
}

/// Everything but the footprint itself.
fn change_part(draft: &mut Draft, n: u32, to: &PartUpdate) -> Result<(), Error> {
    for (name, value) in &to.fields {
        if !set_property(draft, n, name, value)? {
            add_field(draft, n, name, value);
        }
    }
    for pad in &to.pads {
        check_net(&draft.board, pad.net)?;
    }
    let part = draft.part(n);
    if let Some(link) = &to.link {
        part.path = Some(link.clone());
    }
    let marks = [
        (to.do_not_fit, &mut part.flags.do_not_fit),
        (to.not_in_bom, &mut part.flags.not_in_bom),
        (to.not_in_positions, &mut part.flags.not_in_positions),
    ];
    for (new, mark) in marks {
        *mark = new.unwrap_or(*mark);
    }
    for change in &to.pads {
        let missing = Error::Unfit("The part doesn't have that pad.");
        let pad = part.pads.get_mut(change.pad).ok_or(missing)?;
        pad.net = change.net;
        pad.function = change.function.clone();
        pad.pin_type = change.pin_type.clone();
    }
    Ok(())
}

/// A field as KiCad adds it: out of sight, at the part's own place.
fn add_field(draft: &mut Draft, n: u32, name: &Arc<str>, value: &Arc<str>) {
    let on_bottom = draft.board.footprints[n as usize].side == Side::Bottom;
    let layer = draft.board.layer(if on_bottom { "B.Fab" } else { "F.Fab" });
    let number = draft.number(None);
    let part = draft.part(n);
    // These two belong to a part and are never drawn.
    let is_drawn = !matches!(&**name, "Sheetname" | "Sheetfile");
    let text = layer.filter(|_| is_drawn).map(|layer| Text {
        text: value.clone(),
        at: Point::ZERO,
        angle: part.place.angle.rem_euclid(180.0),
        layer,
        knockout: false,
        visible: false,
        outlines: None,
        room: None,
        style: TextStyle {
            size: (MM, MM),
            thickness: Some(MM * 15 / 100),
            bold: false,
            italic: false,
            mirrored: on_bottom,
            h: HAlign::Centre,
            v: VAlign::Middle,
            face: None,
        },
        src: Some(number),
    });
    part.properties.push(Property {
        name: name.clone(),
        value: value.clone(),
        text,
    });
}
