//! Pins that stay open on purpose, and the no-connect marks that say so.

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Item, Nets, Page, pins};

use super::asking::Asking;
use super::before::pins_of;
use super::names::has_name;
use super::{Origin, Piece};
use crate::drawing::unfit;
use crate::{Error, Pin, Request};

impl Asking<'_> {
    /// Marks the pins of what is drawn that the request names, and those of parts drawn again that had a mark.
    pub fn mark_unused(&self, page: &Page, pieces: &mut [Piece]) -> Result<(), Error> {
        let before = self.old.page.sheet();
        for piece in pieces {
            let defs: Vec<PinDef> = piece.pin_defs().into_iter().cloned().collect();
            let (name, was) = match piece.origin {
                Origin::New(part) => (self.request.parts[part].reference.clone(), None),
                Origin::Again(n) => {
                    let uuid = &page.sheet().symbols[n].uuid;
                    let was = before.symbols.iter().find(|s| s.uuid == *uuid);
                    (piece.reference.clone(), was)
                }
            };
            for (pin, def) in std::iter::zip(&mut piece.pins, defs) {
                let asked = self.request.unused.iter();
                let asked = asked.clone().find(|p| p.part == name && p.number == pin.number);
                if let Some(asked) = asked.filter(|_| pin.net.is_some()) {
                    return self.refuse_joined(asked);
                }
                let had = was.is_some_and(|s| before.no_connects.contains(&s.apply(def.at)));
                pin.unused = pin.net.is_none() && (had || asked.is_some() && def.kind != PinKind::NoConnect);
            }
        }
        Ok(())
    }

    /// Where the pins that the request names get a mark on parts that stay in their places. `page` is the sheet once
    /// everything is loose.
    pub fn open_places(&self, page: &Page, now: &Nets) -> Result<BTreeSet<Point>, Error> {
        let is_drawn = |n: usize| self.pieces.iter().any(|piece| piece.origin == Origin::Again(n));
        let mut places = BTreeSet::new();
        for asked in &self.request.unused {
            self.check_not_to_be_joined(asked)?;
            for pin in pins_of(page, asked).into_iter().filter(|&(n, _)| !is_drawn(n)) {
                if let Some(why) = joined(page, now, pin) {
                    return refuse(asked, &why);
                }
                places.extend(place(page, pin));
            }
        }
        page.sheet().no_connects.iter().for_each(|at| {
            places.remove(at);
        });
        Ok(places)
    }

    /// Refuses a pin that the same request joins.
    fn check_not_to_be_joined(&self, asked: &Pin) -> Result<(), Error> {
        let instance = self.old.page.instance as u32;
        let nodes = self.nodes(instance, asked)?;
        for pin in self.request.nets.iter().flat_map(|net| &net.pins) {
            if self.nodes(instance, pin)?.iter().any(|node| nodes.contains(node)) {
                return unfit(format!(
                    "{asked} is to be joined too, so it can't be marked as not connected."
                ));
            }
        }
        Ok(())
    }

    /// Refuses a pin that stays joined to what it was.
    fn refuse_joined(&self, asked: &Pin) -> Result<(), Error> {
        self.check_not_to_be_joined(asked)?;
        let mut old = pins_of(self.old.page, asked).into_iter();
        let why = old.find_map(|pin| joined(self.old.page, self.old.nets, pin));
        refuse(asked, why.as_deref().unwrap_or("is joined"))
    }
}

fn refuse<T>(pin: &Pin, why: &str) -> Result<T, Error> {
    unfit(format!(
        "{pin} {why}, so it can't be marked as not connected. Cut it first."
    ))
}

fn place(page: &Page, (symbol, pin): (usize, usize)) -> Option<Point> {
    let symbol = page.sheet().symbols.get(symbol)?;
    let pin = pins(page.sheet(), symbol, page.unit(symbol)).nth(pin)?;
    Some(symbol.apply(pin.at))
}

fn name(page: &Page, (symbol, pin): (usize, usize)) -> Option<Pin> {
    let symbol = page.sheet().symbols.get(symbol)?;
    let pin = pins(page.sheet(), symbol, page.unit(symbol)).nth(pin)?;
    Some(Pin {
        part: page.reference(symbol).into(),
        number: pin.number.clone(),
    })
}

/// What a pin is joined to, such as “is on GND”. The same pin drawn twice and others of its symbol in the same place
/// don't count, as they are open together.
fn joined(page: &Page, nets: &Nets, own: (usize, usize)) -> Option<String> {
    let net = nets.net(page.instance, Item::Pin(own.0 as u32, own.1 as u32))?;
    let is_same = |other: (usize, usize)| {
        name(page, other) == name(page, own) || other.0 == own.0 && place(page, other) == place(page, own)
    };
    let others = nets.items(net).iter().filter(|(instance, item)| match *item {
        Item::NoConnect(_) => false,
        Item::Pin(n, k) => *instance as usize != page.instance || !is_same((n as usize, k as usize)),
        _ => true,
    });
    let others: Vec<&(u32, Item)> = others.collect();
    let pin = others.iter().find_map(|(instance, item)| match *item {
        Item::Pin(n, k) if *instance as usize == page.instance => name(page, (n as usize, k as usize)),
        _ => None,
    });
    match pin {
        _ if others.is_empty() => None,
        _ if has_name(page.schematic, nets, net) => Some(format!("is on {}", ecad_nets::net_short(nets.name(net)))),
        Some(pin) => Some(format!("is joined to {pin}")),
        None => Some("has a wire on it".to_owned()),
    }
}

/// The pins of the request that got a mark, by comparing the sheet before and after. A pin without one is an error, so
/// that nobody is told of a mark that isn't there.
pub(crate) fn marked(request: &Request, names: &[Arc<str>], before: &Page, after: &Page) -> Result<Vec<Pin>, Error> {
    let is_marked = |page: &Page, pin: &Pin| {
        let marks = &page.sheet().no_connects;
        let mut places = pins_of(page, pin).into_iter().map(|pin| place(page, pin));
        places.len() > 0 && places.all(|at| at.is_some_and(|at| marks.contains(&at)))
    };
    let mut marked = Vec::new();
    for asked in &request.unused {
        let new = request.parts.iter().position(|part| part.reference == asked.part);
        let now = Pin {
            part: new.map_or(&asked.part, |part| &names[part]).clone(),
            number: asked.number.clone(),
        };
        if !is_marked(after, &now) {
            return unfit(format!("Couldn't mark {now} as not connected."));
        }
        if new.is_some() || !is_marked(before, asked) {
            marked.push(asked.clone());
        }
    }
    Ok(marked)
}
