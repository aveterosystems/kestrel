//! The questions the finders ask of a circuit.

use ecad_model::{NetId, Nm};

use super::{Circuit, Net, Part, Pin, Sort};
use crate::{PinName, part_id};

/// A pin, as the place of its part and its place on that.
pub(crate) type At = (usize, usize);

/// More than any sheet is wide.
const ACROSS_FRAMES: Nm = 2_000_000_000;

impl Part {
    /// Whether its names or its description have this in them.
    pub fn says(&self, word: &str) -> bool {
        self.about.contains(word) || self.description.contains(word)
    }
}

impl Circuit<'_> {
    pub(crate) fn net(&self, net: NetId) -> &Net {
        static NONE: Net = Net {
            short: String::new(),
            is_ground: false,
            volts: None,
            pins: vec![],
        };
        self.nets.get(net.0 as usize).unwrap_or(&NONE)
    }

    pub(crate) fn is_ground(&self, net: NetId) -> bool {
        self.net(net).is_ground
    }

    /// Whether nobody gave a net its name, and it is called after one of its pins.
    pub(crate) fn is_unnamed(&self, net: NetId) -> bool {
        self.net(net).short.starts_with("Net-(")
    }

    pub(crate) fn pin(&self, (part, pin): At) -> &Pin {
        &self.parts[part].pins[pin]
    }

    pub(crate) fn sort(&self, part: usize) -> Sort {
        self.parts[part].sort
    }

    /// The pins on a net.
    pub(crate) fn on(&self, net: NetId) -> impl Iterator<Item = At> + '_ {
        self.net(net).pins.iter().copied()
    }

    /// The pins on a net that parts of one sort have.
    pub(crate) fn of_sort(&self, net: NetId, sort: Sort) -> impl Iterator<Item = At> + '_ {
        self.on(net).filter(move |at| self.sort(at.0) == sort)
    }

    /// The parts of one sort.
    pub(crate) fn all(&self, sort: Sort) -> impl Iterator<Item = usize> + '_ {
        (0..self.parts.len()).filter(move |&p| self.sort(p) == sort)
    }

    /// The pin of a part on a net.
    pub(crate) fn pin_on(&self, part: usize, net: NetId) -> Option<At> {
        let pins = &self.parts[part].pins;
        Some((part, pins.iter().position(|p| p.net == net)?))
    }

    /// The two nets of a part that joins just two.
    pub(crate) fn ends(&self, part: usize) -> Option<[NetId; 2]> {
        let pins = &self.parts[part].pins;
        let first = pins.first()?.net;
        let other = pins.iter().map(|p| p.net).find(|n| *n != first)?;
        let is_all = pins.iter().all(|p| p.net == first || p.net == other);
        is_all.then_some([first, other])
    }

    /// The net on the other side of a part that joins two.
    pub(crate) fn across(&self, part: usize, net: NetId) -> Option<NetId> {
        let [a, b] = self.ends(part)?;
        match net {
            _ if net == a => Some(b),
            _ if net == b => Some(a),
            _ => None,
        }
    }

    /// The net that a part holds against ground.
    pub(crate) fn above_ground(&self, part: usize) -> Option<NetId> {
        let [a, b] = self.ends(part)?;
        match (self.is_ground(a), self.is_ground(b)) {
            (true, false) => Some(b),
            (false, true) => Some(a),
            _ => None,
        }
    }

    /// The capacitors between a net and ground.
    pub(crate) fn capacitors_to_ground(&self, net: NetId) -> impl Iterator<Item = usize> + '_ {
        self.of_sort(net, Sort::Capacitor)
            .map(|at| at.0)
            .filter(move |&c| self.above_ground(c) == Some(net))
    }

    /// Whether a part is a resistor or a capacitor, which are there for the sake of others.
    pub(crate) fn is_small(&self, part: usize) -> bool {
        matches!(self.sort(part), Sort::Resistor | Sort::Capacitor)
    }

    /// How far apart two pins are drawn, if they are on the same sheet. A frame holds one circuit, so what is in
    /// another is further away than anything in the same.
    pub(crate) fn drawn_apart(&self, one: At, other: At) -> Option<Nm> {
        let (one, other) = (self.pin(one).drawn?, self.pin(other).drawn?);
        let across = if one.frame == other.frame { 0 } else { ACROSS_FRAMES };
        (one.page == other.page).then(|| one.at.distance(other.at) as Nm + across)
    }

    /// How a reason names a part.
    pub(crate) fn name(&self, part: usize) -> &str {
        &self.parts[part].reference
    }

    /// How a reason names a pin: `VDD of U1`, or `pin 4 of U1` when it has no name.
    pub(crate) fn pin_text(&self, at: At) -> String {
        let (pin, part) = (self.pin(at), self.name(at.0));
        if pin.name.is_empty() {
            format!("pin {} of {part}", pin.number)
        } else {
            format!("{} of {part}", pin.name)
        }
    }

    /// The name of a pin that stays the same however the board is edited.
    pub(crate) fn pin_name(&self, at: At) -> PinName {
        PinName {
            part: self.id(at.0),
            number: self.pin(at).number.clone(),
        }
    }

    pub(crate) fn id(&self, part: usize) -> std::sync::Arc<str> {
        part_id(&self.board.footprints[part])
    }

    pub(crate) fn part(&self, part: usize) -> &Part {
        &self.parts[part]
    }
}
