//! What the request asks for, as sets of pins.

use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Page, pins};

use super::before::{Before, pins_of};
use super::kinds::Supplies;
use super::{Joins, NetKind, Origin, Piece, PinKey, Who};
use crate::drawing::unfit;
use crate::{Error, Pin, Request};

/// Everything that says which pins belong together.
pub(super) struct Asking<'a> {
    pub old: Before<'a>,
    pub request: &'a Request,
    pub pieces: Vec<Piece>,
    pub joins: Joins,
    pub supplies: Supplies,
    /// Whether every net has to stay as it is, with all its names.
    pub keeps: bool,
}

impl Asking<'_> {
    pub fn join_all(&mut self) -> Result<(), Error> {
        for instance in self.old.uses() {
            self.join_cut(instance)?;
            self.add_pieces(instance);
            for join in &self.request.nets {
                let mut nodes = Vec::new();
                for pin in &join.pins {
                    nodes.extend(self.nodes(instance, pin)?);
                }
                if let Some(name) = &join.name {
                    nodes.push(self.name(instance, name)?);
                }
                nodes.windows(2).for_each(|two| self.joins.join(two[0], two[1]));
            }
        }
        Ok(())
    }

    /// Pins that are cut come off their nets, but not off each other where the part joins them or they are in one place.
    fn join_cut(&mut self, instance: u32) -> Result<(), Error> {
        let cut: Vec<(usize, usize)> = self.old.cut(&self.request.cut)?.into_iter().collect();
        let (page, sheet) = (self.old.page, self.old.page.sheet());
        for of_symbol in cut.chunk_by(|a, b| a.0 == b.0) {
            let symbol = &sheet.symbols[of_symbol[0].0];
            let Some(whole) = symbol.def.and_then(|def| sheet.library.get(def)) else {
                continue;
            };
            let defs: Vec<&PinDef> = pins(sheet, symbol, page.unit(symbol)).collect();
            let key = |pin: usize| PinKey {
                instance,
                who: Who::Old(symbol.uuid.clone()),
                pin: pin as u32,
            };
            for (at, &(_, pin)) in of_symbol.iter().enumerate() {
                let touches = |other: &&(usize, usize)| joined_inside(whole, defs[pin], defs[other.1]);
                for &(_, other) in of_symbol[..at].iter().filter(touches) {
                    self.joins.join_pins(&key(pin), &key(other));
                }
            }
        }
        Ok(())
    }

    /// The pins of the new parts, joined where the part joins them or they are in one place.
    fn add_pieces(&mut self, instance: u32) {
        for piece in &self.pieces {
            let Origin::New(part) = piece.origin else { continue };
            let key = |pin: usize| PinKey {
                instance,
                who: Who::New(part, piece.unit),
                pin: pin as u32,
            };
            let defs = piece.pin_defs();
            for (n, pin) in defs.iter().enumerate() {
                self.joins.add_pin(key(n));
                for (k, _) in defs[..n]
                    .iter()
                    .enumerate()
                    .filter(|(_, other)| joined_inside(&piece.def, pin, other))
                {
                    self.joins.join_pins(&key(n), &key(k));
                }
            }
        }
        self.add_hidden_supplies(instance);
    }

    /// A hidden supply pin is on the net of its name without a wire.
    fn add_hidden_supplies(&mut self, instance: u32) {
        let mut hidden = Vec::new();
        for piece in &self.pieces {
            let Origin::New(part) = piece.origin else { continue };
            for (n, pin) in piece.pin_defs().iter().enumerate() {
                if pin.kind == PinKind::PowerIn && !pin.visible {
                    let who = Who::New(part, piece.unit);
                    let key = PinKey {
                        instance,
                        who,
                        pin: n as u32,
                    };
                    hidden.push((key, Arc::<str>::from(ecad_text::unescape(&pin.name))));
                }
            }
        }
        for (key, name) in hidden {
            let known = self.old.nets.named(&ecad_nets::escape(&name));
            let node = match known {
                Some(net) => self.joins.net(net),
                None => self.joins.name(None, &name),
            };
            if let Some(pin) = self.joins.pin(&key) {
                self.joins.join(pin, node);
            }
        }
    }

    /// The pins that a name stands for on one use of the sheet.
    pub fn nodes(&self, instance: u32, pin: &Pin) -> Result<Vec<usize>, Error> {
        let mut keys = Vec::new();
        for (part, name) in self.request.parts.iter().enumerate() {
            if name.reference != pin.part {
                continue;
            }
            for piece in self.pieces.iter().filter(|p| p.origin == Origin::New(part)) {
                for (n, def) in piece
                    .pin_defs()
                    .iter()
                    .enumerate()
                    .filter(|(_, d)| d.number == pin.number)
                {
                    let who = Who::New(part, piece.unit);
                    keys.push((
                        PinKey {
                            instance,
                            who,
                            pin: n as u32,
                        },
                        def.kind,
                    ));
                }
            }
        }
        let sheet = self.old.page.sheet();
        for (n, k) in pins_of(self.old.page, pin) {
            let symbol = &sheet.symbols[n];
            let def = pins(sheet, symbol, self.old.page.unit(symbol)).nth(k);
            let who = Who::Old(symbol.uuid.clone());
            keys.push((
                PinKey {
                    instance,
                    who,
                    pin: k as u32,
                },
                def.map_or(PinKind::Passive, |d| d.kind),
            ));
        }
        if keys.is_empty() {
            return unfit(format!("There's no pin {pin} on this sheet."));
        }
        if keys.iter().any(|(_, kind)| *kind == PinKind::NoConnect) {
            return unfit(format!("{pin} can't be joined: its symbol says it's not connected."));
        }
        Ok(keys.iter().filter_map(|(key, _)| self.joins.pin(key)).collect())
    }

    /// The net of a name on one use of the sheet, which may be new.
    fn name(&mut self, instance: u32, name: &Arc<str>) -> Result<usize, Error> {
        if name.trim().is_empty() || ecad_nets::is_bus(name) {
            return unfit(format!("“{name}” can't be the name of a net."));
        }
        let page = Page {
            instance: instance as usize,
            ..*self.old.page
        };
        let nets = self.old.nets;
        let own = format!("{}{}", page.path(), ecad_nets::escape(name));
        let known = [&**name, &ecad_nets::escape(name), &own]
            .into_iter()
            .find_map(|name| nets.named(name));
        if let Some(net) = known {
            return Ok(self.joins.net(net));
        }
        let everywhere = self.supplies.kind(name) != NetKind::Signal;
        Ok(self.joins.name((!everywhere).then_some(instance), name))
    }
}

/// Whether two pins of a part are joined without a wire: by the part itself, or since they are in one place.
fn joined_inside(part: &SymbolDef, a: &PinDef, b: &PinDef) -> bool {
    let touch = a.at == b.at && ![a.kind, b.kind].contains(&PinKind::NoConnect);
    let one = part.same_numbers_join && a.number == b.number;
    let inside = |all: &Vec<Arc<str>>| all.contains(&a.number) && all.contains(&b.number);
    touch || one || part.joined_pins.iter().any(inside)
}
