//! Writing supplies, loads and warm parts into the solver's setup.

use std::{cell::LazyCell, collections::HashSet};

use ecad_model::{Board, NetId, PadKind, Schematic};
use ecad_needs::{Circuit, Rail};
use ecad_nets::{is_ground, net_short};
use ecad_sim::{Basis, Demand, Load, PartHeat, Pins, Setup, Supply};

use super::Subject;

/// The setup with what the design suggests filled in where the user has said nothing. A figure that is set to another one
/// counts as the user's, until [`Subject::set_basis`](super::Subject::set_basis) says where it is from.
pub struct Supplies<'a> {
    pub board: &'a Board,
    pub schematic: &'a Schematic,
    pub setup: &'a mut Setup,
}

impl Supplies<'_> {
    fn name(&self, net: NetId) -> String {
        let n = self.board.nets.get(net.0 as usize);
        n.map_or(String::new(), |n| n.name.to_string())
    }

    fn reference(&self, part: usize) -> String {
        let footprint = self.board.footprints.get(part);
        footprint.map_or(String::new(), |f| f.reference().to_owned())
    }

    fn pins(&self, part: usize, net: NetId) -> Pins {
        Pins {
            part: self.reference(part),
            net: self.name(net),
            pads: vec![],
        }
    }

    /// Says what feeds a net, and at what voltage.
    pub fn feed(&mut self, net: NetId, part: usize, volts: f64) {
        let pins = self.pins(part, net);
        match self.setup.sources.iter_mut().find(|s| s.from.net == pins.net) {
            Some(s) => {
                if (s.volts, &s.from.part) != (volts, &pins.part) {
                    s.basis = Basis::default();
                }
                s.volts = volts;
                if s.from.part != pins.part {
                    (s.from, s.to) = (pins, None);
                }
            }
            None => self.setup.sources.push(Supply {
                name: net_short(&pins.net),
                volts,
                from: pins,
                ..Default::default()
            }),
        }
        // A part cannot take back what it gives through the same pins.
        let s = self.pins(part, net);
        self.setup.loads.retain(|l| l.from != s);
        self.join(net);
    }

    /// Says what a part takes from a net. Without a figure it is left out.
    pub fn draw(&mut self, rail: &Rail, part: usize, draws: Option<Demand>) {
        let pins = self.pins(part, rail.net);
        let at = |l: &Load| l.from.net == pins.net && l.from.part == pins.part;
        let Some(draws) = draws else {
            self.setup.loads.retain(|l| !at(l));
            self.join(rail.net);
            return;
        };
        match self.setup.loads.iter_mut().find(|l| at(l)) {
            Some(l) if l.draws == draws => {}
            Some(l) => (l.draws, l.basis) = (draws, Basis::default()),
            None => self.setup.loads.push(Load {
                name: pins.part.clone(),
                draws,
                from: pins.clone(),
                ..Default::default()
            }),
        }
        let fed = self.setup.sources.iter().any(|s| s.from.net == pins.net);
        if let (false, Some(source), Some(volts)) = (fed, rail.source, rail.volts) {
            self.feed(rail.net, source, volts);
            Subject::Supply(pins.net).set_basis(self.setup, Basis::Design);
        }
        self.join(rail.net);
    }

    /// Says how much heat a part gives off. Without a figure it is left out.
    pub fn warm(&mut self, part: usize, watts: Option<f64>) {
        let name = self.reference(part);
        let Some(watts) = watts else {
            self.setup.parts.retain(|p| p.part != name);
            return;
        };
        match self.setup.parts.iter_mut().find(|p| p.part == name) {
            Some(p) if p.watts == watts => {}
            Some(p) => (p.watts, p.basis) = (watts, Basis::default()),
            None => self.setup.parts.push(PartHeat {
                part: name,
                watts,
                ..Default::default()
            }),
        }
    }

    /// The solver follows the current back only if every part on the net says where it leaves, so either all of them
    /// use one ground they share, or none does.
    fn join(&mut self, net: NetId) {
        let (board, schematic) = (self.board, self.schematic);
        let name = self.name(net);
        let place = |part: &str| board.footprints.iter().position(|f| f.reference() == part);
        let grounds = |part: &str| -> Vec<&str> {
            let part = place(part).and_then(|at| board.footprints.get(at));
            let pads = part.into_iter().flat_map(|f| &f.pads);
            let nets = pads.filter(|p| p.kind != PadKind::Unplated).filter_map(|p| {
                let n = board.nets.get(p.net.0 as usize)?;
                is_ground(&n.name).then_some(&*n.name)
            });
            nets.collect()
        };
        let circuit = LazyCell::new(|| Circuit::read(board, schematic));
        let s = &mut *self.setup;
        let mut ends: Vec<(String, &mut Option<Pins>)> = vec![];
        let sources = s.sources.iter_mut().filter(|s| s.from.net == name);
        ends.extend(sources.map(|s| {
            let part = place(&s.from.part)
                .and_then(|p| circuit.regulator(p, net))
                .and_then(|p| board.footprints.get(p));
            let part = part.map_or(s.from.part.clone(), |f| f.reference().to_owned());
            (part, &mut s.to)
        }));
        let loads = s.loads.iter_mut().filter(|l| l.from.net == name);
        ends.extend(loads.map(|l| (l.from.part.clone(), &mut l.to)));
        let every: Vec<HashSet<&str>> = ends.iter().map(|e| grounds(&e.0).into_iter().collect()).collect();
        let mut shared: Vec<&str> = ends.first().map_or(vec![], |e| grounds(&e.0));
        shared.retain(|g| every.iter().all(|e| e.contains(g)));
        // The one the source has the most pins on.
        let count = |g: &str| shared.iter().filter(|s| **s == g).count();
        let ground = shared.iter().copied().max_by_key(|g| count(g));
        for (part, to) in ends {
            match ground {
                None => *to = None,
                Some(g) if to.as_ref().is_some_and(|t| t.net == g && t.part == part) => {}
                Some(g) => {
                    *to = Some(Pins {
                        part,
                        net: g.to_owned(),
                        pads: vec![],
                    });
                }
            }
        }
    }
}
