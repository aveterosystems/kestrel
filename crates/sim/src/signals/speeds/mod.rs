//! How fast each signal is, and what says so.
//!
//! What the user says goes first: the figure typed for the net, then the protocol set on the net, then the one set
//! on its net class. Only where the user said nothing is it guessed, from the names of the signal's own nets, of
//! the nets behind parts in series, of its net class and of the pins it goes to. The first that says anything counts.

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use ecad_model::{Board, NetId};

use super::links::{Kind, ORDINARY, PAIR, is_serial, kind, kind_of_pin};
use super::words::{called_after, words};
use super::{Edge, Signal};
use crate::{Carrier, Signals};

/// How fast a signal is taken to be.
#[derive(Clone, Debug, PartialEq)]
pub struct Speed {
    pub kind: Kind,
    /// What says so. `None` if nothing does, and it is taken for an ordinary one.
    pub told: Option<Told>,
    /// What the user typed.
    pub typed: Option<Edge>,
}

impl Speed {
    /// `None` for signals that are slow, or that switch so seldom that nobody minds what their edges do.
    pub fn edge(&self) -> Option<Edge> {
        self.typed.or(match self.kind {
            Kind::Link(link) => Some(link.edge()),
            Kind::Own(_, edge) => Some(edge),
            Kind::Slow => None,
        })
    }

    /// Whether nobody said what it is.
    pub fn is_guess(&self) -> bool {
        self.typed.is_none() && !matches!(self.told, Some(Told::Set(_) | Told::SetOnClass(_)))
    }
}

impl Edge {
    /// Where nothing says how fast a signal is.
    pub fn of_ordinary_logic() -> Self {
        ORDINARY.edge()
    }
}

/// What says how fast a signal is.
#[derive(Clone, Debug, PartialEq)]
pub enum Told {
    /// The user, on this net. It is another than the signal's own if a part in series joins the two.
    Set(NetId),
    /// The user, on this net class, as a place in [`Board::classes`].
    SetOnClass(u32),
    Name,
    /// The name of a net behind a part in series.
    Joined(NetId),
    /// Its net class, as a place in [`Board::classes`].
    Class(u32),
    /// A pin it goes to, as places in [`Board::footprints`] and in the pads of that part.
    Pin(usize, usize),
}

/// A board made ready to be asked how fast its signals are.
pub struct Speeds<'a> {
    board: &'a Board,
    pads: HashMap<NetId, Vec<(usize, usize)>>,
    /// The other nets of those that parts in series join.
    joined: HashMap<NetId, Vec<NetId>>,
}

impl<'a> Speeds<'a> {
    /// `joined` holds the nets that parts in series make one signal of.
    pub fn new(board: &'a Board, joined: &[Vec<NetId>]) -> Self {
        let mut pads: HashMap<NetId, Vec<(usize, usize)>> = HashMap::new();
        for (part, footprint) in board.footprints.iter().enumerate() {
            for (at, pad) in footprint.pads.iter().enumerate() {
                pads.entry(pad.net).or_default().push((part, at));
            }
        }
        let others = |nets: &'_ Vec<NetId>| -> Vec<(NetId, Vec<NetId>)> {
            let but = |net: NetId| nets.iter().copied().filter(|n| *n != net).collect();
            nets.iter().map(|&net| (net, but(net))).collect()
        };
        Self {
            board,
            pads,
            joined: joined.iter().flat_map(others).collect(),
        }
    }

    /// `said` is what the user said of the signals on this board.
    pub fn of(&self, signal: Signal, said: &Signals) -> Speed {
        let typed = said.edge(self.name(signal.net)).map(Edge::from_10_to_90);
        let found = self.set(signal, said).or_else(|| self.guessed(signal));
        let usual = if signal.partner.is_some() { &PAIR } else { &ORDINARY };
        Speed {
            kind: found.as_ref().map_or(Kind::Link(usual), |f| f.0),
            told: found.map(|f| f.1),
            typed,
        }
    }

    /// What the user set. What a part in series joins is one signal, so it counts there too.
    fn set(&self, signal: Signal, said: &Signals) -> Option<(Kind, Told)> {
        let kind = |on: Carrier| Kind::called(said.protocol_on(&on)?, said);
        let on_net = |net: NetId| Some((kind(Carrier::Net(self.name(net).into()))?, Told::Set(net)));
        let on_class = |net: NetId| {
            let (class, name) = self.class(net)?;
            Some((kind(Carrier::Class(name.into()))?, Told::SetOnClass(class)))
        };
        let nets = || self.nets(signal);
        // One slow net among several says nothing of the others.
        let counts = |net: NetId, kind: Kind| net == signal.net || kind != Kind::Slow || nets().count() == 2;
        let first = |found: &dyn Fn(NetId) -> Option<(Kind, Told)>| {
            nets().find_map(|net| found(net).filter(|(kind, _)| counts(net, *kind)))
        };
        first(&on_net).or_else(|| first(&on_class))
    }

    /// Its own net, and then those behind parts in series.
    fn nets(&self, signal: Signal) -> impl Iterator<Item = NetId> {
        let joined = self.joined.get(&signal.net).into_iter().flatten();
        std::iter::once(signal.net).chain(joined.copied())
    }

    fn class(&self, net: NetId) -> Option<(u32, &'a str)> {
        let class = self.board.nets.get(net.0 as usize)?.class;
        Some((class, &self.board.classes.get(class as usize)?.name))
    }

    fn guessed(&self, signal: Signal) -> Option<(Kind, Told)> {
        let pair = signal.partner.is_some();
        let named = |net: NetId| {
            let name = self.name(net);
            // What hangs behind a resistor on a diode is a light.
            let light = called_after(name).is_some_and(|part| part.starts_with('D') || part.starts_with("LED"));
            if light {
                Some(Kind::Slow)
            } else {
                kind(&words(name), pair)
            }
        };
        let own = || named(signal.net).map(|kind| (kind, Told::Name));
        let joined = || {
            let all = self.joined.get(&signal.net)?;
            // Pull-ups can join half a board, and then one slow net among many says nothing of the others.
            let counts = |kind: &Kind| *kind != Kind::Slow || all.len() == 1;
            let told = |&net: &NetId| Some((named(net).filter(counts)?, Told::Joined(net)));
            all.iter().find_map(told)
        };
        let class = || {
            let (class, name) = self.class(signal.net)?;
            Some((kind(&words(name), pair)?, Told::Class(class)))
        };
        own()
            .or_else(joined)
            .or_else(class)
            .or_else(|| self.by_its_pins(signal))
            .or_else(|| {
                let is_serial = pair && is_serial(&words(self.name(signal.net)));
                is_serial.then_some((Kind::Link(&PAIR), Told::Name))
            })
    }

    fn by_its_pins(&self, signal: Signal) -> Option<(Kind, Told)> {
        let pads = self.nets(signal).filter_map(|net| self.pads.get(&net)).flatten();
        let says = |&(part, at): &(usize, usize)| {
            let function = self.board.footprints[part].pads[at].function.as_deref()?;
            let kind = kind_of_pin(function, signal.partner.is_some())?;
            Some((kind, Told::Pin(part, at)))
        };
        pads.into_iter().find_map(says)
    }

    fn name(&self, net: NetId) -> &'a str {
        self.board.nets.get(net.0 as usize).map_or("", |n| &n.name)
    }
}
