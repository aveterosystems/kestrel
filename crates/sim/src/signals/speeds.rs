//! How fast each signal is, and what says so.
//!
//! What the user says goes first. Then come the names of the signal's own nets, of the nets behind parts in
//! series, of its net class and of the pins it goes to. The first of them that says anything is believed.

use std::collections::HashMap;

use ecad_model::{Board, NetId};

use super::links::{Kind, ORDINARY, PAIR, kind, kind_of_pin};
use super::words::{called_after, words};
use super::{Edge, Signal};
use crate::Signals;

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
            Kind::Slow => None,
        })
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
        let found = self.recognised(signal);
        let usual = if signal.partner.is_some() { &PAIR } else { &ORDINARY };
        Speed {
            kind: found.as_ref().map_or(Kind::Link(usual), |f| f.0),
            told: found.map(|f| f.1),
            typed,
        }
    }

    fn recognised(&self, signal: Signal) -> Option<(Kind, Told)> {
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
            let class = self.board.nets.get(signal.net.0 as usize)?.class;
            let name = &self.board.classes.get(class as usize)?.name;
            Some((kind(&words(name), pair)?, Told::Class(class)))
        };
        own()
            .or_else(joined)
            .or_else(class)
            .or_else(|| self.by_its_pins(signal))
    }

    fn by_its_pins(&self, signal: Signal) -> Option<(Kind, Told)> {
        let nets = std::iter::once(&signal.net).chain(self.joined.get(&signal.net).into_iter().flatten());
        let pads = nets.filter_map(|net| self.pads.get(net)).flatten();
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::{LayerId, Net, NetClass, PadShape, Point};

    use super::*;
    use crate::Rise;
    use crate::small_boards::{F, add, board, part, smd};

    const NONE: NetId = NetId(0);

    /// Nets by name and class. Those of class 1 are for PCI Express.
    fn with_nets(nets: &[(&str, u32)]) -> Board {
        let mut b = board(2, 35.0, 1.0);
        let net = |&(name, class): &(&str, u32)| Net {
            name: name.into(),
            class,
        };
        b.nets = Arc::new(nets.iter().map(net).collect());
        let class = |name: &str| NetClass {
            name: name.into(),
            ..NetClass::default()
        };
        b.classes = Arc::new(vec![class("Default"), class("85R PCIe")]);
        b
    }

    fn pin(b: &mut Board, reference: &str, net: NetId, function: &str) {
        let mut pad = smd("1", Point::ZERO, PadShape::Rect, 1.0, 1.0, net, LayerId(F.0));
        pad.function = Some(function.into());
        add(b, part(reference, Point::ZERO, vec![pad]));
    }

    fn found(speeds: &Speeds, net: u32) -> (&'static str, Option<Told>) {
        let speed = speeds.of(Signal::of(speeds.board, NetId(net)), &Signals::default());
        let name = match speed.kind {
            Kind::Link(link) => link.name,
            Kind::Slow => "slow",
        };
        (name, speed.told)
    }

    #[test]
    fn the_first_that_says_anything_is_believed() {
        let mut b = with_nets(&[
            ("", 0),
            ("USB_D+", 1),
            ("USB_D-", 1),
            ("RX_P", 1),
            ("RX_N", 1),
            ("Net-(R1-Pad1)", 0),
            ("out3", 0),
            ("Net-(D3-A)", 0),
            ("x", 0),
            ("y", 0),
            ("z", 0),
        ]);
        pin(&mut b, "U1", NetId(1), "SCL");
        pin(&mut b, "U1", NetId(8), "GPIO3_SCL");
        pin(&mut b, "U2", NetId(8), "SDA");
        pin(&mut b, "U2", NONE, "SDA");
        let joined = [
            vec![NetId(5), NetId(1), NetId(9)],
            vec![NetId(6), NetId(7)],
            vec![NetId(7), NetId(9), NetId(10)],
        ];
        let speeds = Speeds::new(&b, &joined[..2]);
        assert_eq!(found(&speeds, 2), ("USB 2.0 High Speed", Some(Told::Name)));
        assert_eq!(found(&speeds, 3), ("PCI Express at 5 GT/s", Some(Told::Class(1))));
        assert_eq!(found(&speeds, 5), ("USB 2.0 High Speed", Some(Told::Joined(NetId(1)))));
        assert_eq!(found(&speeds, 6), ("slow", Some(Told::Joined(NetId(7)))));
        assert_eq!(found(&speeds, 8), ("slow", Some(Told::Pin(2, 0))));
        assert_eq!(found(&speeds, 10), ("ordinary logic", None));
        // One light among several nets says nothing of the rest.
        assert_eq!(found(&Speeds::new(&b, &joined[2..]), 10).1, None);
    }

    #[test]
    fn what_the_user_says_goes_before_all() {
        let b = with_nets(&[("", 0), ("LED", 0)]);
        let speeds = Speeds::new(&b, &[]);
        let signal = Signal::of(&b, NetId(1));
        assert_eq!(speeds.of(signal, &Signals::default()).edge(), None);
        let said = Signals {
            edges: vec![Rise {
                net: "LED".into(),
                seconds: 1e-10,
            }],
            ..Signals::default()
        };
        let speed = speeds.of(signal, &said);
        assert_eq!(
            (speed.kind, speed.edge()),
            (Kind::Slow, Some(Edge::from_10_to_90(1e-10)))
        );
    }
}
