//! Lays parts out as others are: their places, their texts, and copies of the tracks and whatever else goes with them.

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_model::*;

use super::copy::Clipboard;
use super::draft::Draft;
use super::places::{PartPlace, send};
use super::units::Units;
use super::{Block, Error, Twin};
use crate::bounds::{around, body};
use crate::item::Item;

/// Each twin goes by its main part, which stays where it is. One with anything locked in it stays as it is, and that
/// is given.
pub(super) fn repeat(draft: &mut Draft, block: &Block, twins: &[Twin]) -> Result<Vec<Item>, Error> {
    let before = draft.board.clone();
    let (mut locked, mut gone) = (Vec::new(), BTreeSet::new());
    for twin in twins {
        let parts: Vec<Item> = twin.parts.iter().map(|&n| Item::Footprint(n)).collect();
        if parts.len() != block.parts.len() {
            return Err(Error::Unfit("The parts have changed. Start again."));
        }
        let held = Units::each(&before, &parts)?.locked;
        if held.is_empty() {
            let old = lay_out(draft, &before, block, twin)?;
            locked.extend(old.locked.concat());
            gone.extend(old.free.concat());
        } else {
            locked.extend(held.concat());
        }
    }
    draft.remove(gone.into_iter().collect());
    Ok(locked)
}

/// Gives the copper and drawings that were there and that the new ones come in place of.
fn lay_out(draft: &mut Draft, before: &Board, block: &Block, twin: &Twin) -> Result<Units, Error> {
    // The block itself is taken there on a board that is only for this.
    let mut there = Draft::new(&block.from);
    let main = &before.footprints[twin.parts[0] as usize];
    let whole: Vec<Item> = block.parts.iter().map(|&n| Item::Footprint(n)).collect();
    let whole = [whole, block.others.clone()].concat();
    let to = PartPlace {
        part: block.main(),
        place: main.place,
        side: main.side,
    };
    send(&mut there, &whole, &to);
    let mut there = there.board;
    let nets = block.nets_of(before, twin);
    let is_same = block.is_on(before);
    if !is_same {
        // Copies for another board find their nets by name.
        for (n, net) in (0..).zip(Arc::make_mut(&mut there.nets)) {
            let other = nets.get(&NetId(n)).and_then(|other| before.nets.get(other.0 as usize));
            net.name = other.map(|other| other.name.clone()).unwrap_or_default();
        }
    }
    let layer = |layer: LayerId| match is_same {
        true => Some(layer),
        false => before.layer(&there.layers.get(layer.0 as usize)?.name),
    };

    for (&own, &part) in block.parts.iter().zip(&twin.parts) {
        let as_this = &there.footprints[own as usize];
        let to = PartPlace {
            part,
            place: as_this.place,
            side: as_this.side,
        };
        send(draft, &[Item::Footprint(part)], &to);
        copy_texts(as_this, draft.part(part), layer);
    }

    let area = around(whole.iter().map(|&item| body(&there, item)));
    let mut old = block.copper_of(before, twin, area);
    let copies = Clipboard::copy(&there, &block.others)?.paste(draft, Point::ZERO)?;
    for item in copies {
        let other = |net: NetId| nets.get(&net).copied().filter(|_| is_same).unwrap_or(net);
        match item {
            Item::Track(n) => draft.track(n).net = other(draft.board.tracks[n as usize].net),
            Item::Via(n) => draft.via(n).net = other(draft.board.vias[n as usize].net),
            Item::Zone(n) => {
                draft.zone(n).net = other(draft.board.zones[n as usize].net);
                old.extend(same_rule_area(before, &draft.board.zones[n as usize]));
            }
            Item::Shape(n) => {
                draft.shape(n).net = other(draft.board.shapes[n as usize].net);
                old.extend(same_shape(before, &draft.board.shapes[n as usize]));
            }
            Item::Text(n) => old.extend(same_text(before, &draft.board.texts[n as usize])),
            Item::Footprint(_) | Item::Property(..) => {}
        }
    }
    Units::each(before, &old)
}

/// Its reference, value and other texts go where those of another part are.
fn copy_texts(from: &Footprint, to: &mut Footprint, layer: impl Fn(LayerId) -> Option<LayerId>) {
    for property in &mut to.properties {
        let same = from.properties.iter().find(|other| other.name == property.name);
        if let (Some(text), Some(other)) = (&mut property.text, same.and_then(|other| other.text.as_ref()))
            && let Some(layer) = layer(other.layer)
        {
            let (words, src) = (text.text.clone(), text.src);
            *text = Text {
                text: words,
                src,
                outlines: None,
                layer,
                ..other.clone()
            };
        }
    }
}

/// A drawing that is there already, from the last time.
fn same_shape(board: &Board, new: &Shape) -> Option<Item> {
    let same = |old: &Shape| (&old.kind, old.width, old.layer) == (&new.kind, new.width, new.layer);
    let at = board.shapes.iter().position(same)?;
    Some(Item::Shape(at as u32))
}

fn same_rule_area(board: &Board, new: &Zone) -> Option<Item> {
    let what = |zone: &Zone| (zone.keepout, zone.layers);
    let same = |old: &Zone| old.keepout.is_some() && what(old) == what(new) && old.outline == new.outline;
    let at = board.zones.iter().position(|old| same(old))?;
    Some(Item::Zone(at as u32))
}

fn same_text(board: &Board, new: &Text) -> Option<Item> {
    let same = |old: &Text| (&old.text, old.at, old.layer) == (&new.text, new.at, new.layer);
    let at = board.texts.iter().position(same)?;
    Some(Item::Text(at as u32))
}
