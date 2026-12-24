//! Putting a network together: the mesh first, then the holes, pads and parts on top.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_model::{Board, NetId, Rect};
use rayon::prelude::*;

use super::contacts::Contact;
use super::network::{Ends, Network, Sheeted};
use super::pin_set::{Job, PinSet};
use super::ties::{Tie, pad_ties, resistor};
use super::{FINEST, NOTHING, SIZES};
use crate::control::Control;
use crate::copper::{self, Outlines};
use crate::equations::Entry;
use crate::holes::{Hole, holes, ring_ties};
use crate::mesh::{Hint, Key, Sheet, Sizes, Xy};
use crate::setup::Setup;
use crate::stack::Stack;
use crate::{Failure, Problem};

/// The copper of each net on each layer, kept from one mesh to the next.
pub(crate) type CopperCache = HashMap<(NetId, usize), Arc<Outlines>>;

/// Squares to split, by net and layer.
pub(crate) type Splits = HashMap<(NetId, usize), HashSet<Key>>;

impl Network {
    pub(crate) fn new(
        board: &Board,
        setup: &Setup,
        job: &Job,
        cache: &mut CopperCache,
        splits: &Splits,
        sizes: Sizes,
        control: &Control,
    ) -> Result<Self, Failure> {
        let stack = Stack::new(board, setup).map_err(Failure::Problems)?;
        let (mut pins, nets) = PinSet::new(board, &stack, setup, job).map_err(Failure::Problems)?;

        control.now("Reading the copper")?;
        let pairs: Vec<(NetId, usize)> = nets
            .iter()
            .flat_map(|&n| (0..stack.copper.len()).map(move |l| (n, l)))
            .collect();
        read_copper(board, &stack, &pairs, cache);

        control.now("Fitting squares to the copper")?;
        let holes = holes(board, &stack, |n| nets.binary_search(&n).is_ok());
        let (sheets, size) = lay_squares(&pairs, |net, layer| {
            let hints = hints(&holes, &pins.contacts, net, layer, sizes);
            let split = splits.get(&(net, layer));
            Sheet::new(&cache[&(net, layer)], sizes, &hints, split.unwrap_or(&HashSet::new()))
        });
        control.check()?;
        for c in pins.contacts.iter_mut().filter(|c| c.through) {
            c.hole = holes.iter().position(|h| !h.via && h.net == c.net && h.at == c.at);
        }

        let mut network = Self {
            setup: setup.shape(),
            stack,
            sheets,
            holes,
            contacts: pins.contacts,
            sources: pins.sources,
            loads: pins.loads,
            size,
            ties: vec![],
            inside: vec![],
            dead: vec![],
        };
        network.tie_holes();
        network.tie_contacts();
        network.tie_parts(setup, job);
        if network.size > u32::MAX as usize / 32 {
            return Err(Failure::Problems(vec![Problem::new(
                "This is too much copper to solve at this accuracy. Ask for less accuracy.",
            )]));
        }
        network.find_circuits(board, setup)?;
        Ok(network)
    }

    fn sheet(&self, net: NetId, layer: usize) -> Option<&Sheeted> {
        self.sheets.iter().find(|s| (s.net, s.layer) == (net, layer))
    }

    /// Gives each hole a value on every layer whose copper touches it.
    fn tie_holes(&mut self) {
        let touching: Vec<Vec<(usize, Vec<Entry>)>> = self
            .holes
            .par_iter()
            .map(|h| {
                let on = |layer: usize| {
                    let s = self.sheet(h.net, layer)?;
                    Some((layer, ring_ties(&s.sheet, s.first, h, 1.0)?))
                };
                h.layers.clone().filter_map(on).collect()
            })
            .collect();
        let held: HashSet<usize> = self.contacts.iter().filter_map(|c| c.hole).collect();
        for (i, (hole, ties)) in self.holes.iter_mut().zip(touching).enumerate() {
            // A hole that touches one layer changes nothing, unless a pin is soldered into it.
            if ties.len() < 2 && !held.contains(&i) {
                continue;
            }
            for (layer, entries) in ties {
                let node = self.size;
                self.size += 1;
                hole.nodes.push((layer, node));
                let real = |i: u32| if i == u32::MAX { node as u32 } else { i };
                self.ties.push(Tie {
                    layer,
                    at: hole.middle(),
                    copper: true,
                    entries: entries.into_iter().map(|(a, b, g)| (real(a), real(b), g)).collect(),
                });
            }
        }
    }

    /// Gives each pad or probe a value, tied to the copper under it or to its hole.
    fn tie_contacts(&mut self) {
        for i in 0..self.contacts.len() {
            self.contacts[i].node = self.size;
            self.size += 1;
            let c = &self.contacts[i];
            let ties: Vec<(usize, Vec<Entry>)> = match c.hole {
                // The pin and its solder fill the hole, so the pin meets every layer directly.
                Some(h) => {
                    let nodes = self.holes[h].nodes.iter();
                    nodes
                        .map(|&(layer, node)| {
                            let mut entries = Vec::new();
                            resistor(&mut entries, c.node, node, NOTHING);
                            (layer, entries)
                        })
                        .collect()
                }
                None => {
                    let on = |&layer: &usize| {
                        let s = self.sheet(c.net, layer)?;
                        Some((layer, pad_ties(&s.sheet, s.first, c, self.setup.copper.joint)))
                    };
                    c.layers.iter().filter_map(on).collect()
                }
            };
            let at = place(c);
            self.ties.extend(ties.into_iter().map(|(layer, entries)| Tie {
                layer,
                at,
                copper: false,
                entries,
            }));
        }
    }

    /// Joins the pins of each source and load inside the part, and gives the sources their own
    /// resistance.
    fn tie_parts(&mut self, setup: &Setup, job: &Job) {
        for (i, source) in setup.sources.iter().enumerate().take(self.sources.len()) {
            self.sources[i].joined = Some(self.join(&self.sources[i].clone(), source.pin_ohms));
        }
        for i in 0..self.loads.len() {
            let ends = self.loads[i].clone();
            let ohms = match job {
                Job::Setup => setup.loads[i].pin_ohms,
                // One pin on each side needs nothing to join it.
                Job::Between(..) => (ends.from.len().max(ends.to.len()) > 1).then_some(0.0),
            };
            if let Some(ohms) = ohms {
                self.loads[i].joined = Some(self.join(&ends, ohms));
            }
        }
        for (s, ends) in setup.sources.iter().zip(&self.sources) {
            match ends.joined {
                Some((a, Some(b))) => resistor(&mut self.inside, a, b, s.ohms),
                Some((a, None)) => self.inside.push((a as u32, a as u32, 1.0 / s.ohms.max(NOTHING))),
                None => {}
            }
        }
    }

    fn join(&mut self, ends: &Ends, ohms: f64) -> (usize, Option<usize>) {
        let from = self.join_pins(&ends.from, ohms);
        (from, (!ends.to.is_empty()).then(|| self.join_pins(&ends.to, ohms)))
    }

    /// One new value that all these pins lead to.
    fn join_pins(&mut self, pins: &[usize], ohms: f64) -> usize {
        let node = self.size;
        self.size += 1;
        for c in pins.iter().map(|&c| &self.contacts[c]) {
            let mut entries = Vec::new();
            resistor(&mut entries, c.node, node, ohms);
            self.ties.push(Tie {
                layer: c.layers[0],
                at: place(c),
                copper: false,
                entries,
            });
        }
        node
    }
}

/// One mesh for each net and layer that has copper, numbered one after the other, and how many
/// values they have in all.
fn lay_squares(pairs: &[(NetId, usize)], mesh: impl Fn(NetId, usize) -> Sheet + Sync) -> (Vec<Sheeted>, usize) {
    let mut sheets: Vec<Sheeted> = pairs
        .par_iter()
        .map(|&(net, layer)| Sheeted {
            net,
            layer,
            sheet: Arc::new(mesh(net, layer)),
            first: 0,
        })
        .collect();
    sheets.retain(|s| !s.sheet.cells.is_empty());
    let mut size = 0;
    for s in &mut sheets {
        s.first = size;
        size += s.sheet.free;
    }
    (sheets, size)
}

fn place(c: &Contact) -> Xy {
    [c.at.x as f64, c.at.y as f64]
}

/// Reads the copper that is not in the cache yet, once for each net and layer.
fn read_copper(board: &Board, stack: &Stack, pairs: &[(NetId, usize)], cache: &mut CopperCache) {
    let missing: Vec<_> = pairs.iter().filter(|p| !cache.contains_key(*p)).copied().collect();
    let made: Vec<_> = missing
        .into_par_iter()
        .map(|(n, l)| ((n, l), Arc::new(copper::on_layer(board, stack.copper[l].id, Some(n)))))
        .collect();
    cache.extend(made);
}

/// Where the mesh of one net on one layer has to start out fine: around holes and pads.
fn hints(holes: &[Hole], contacts: &[Contact], net: NetId, layer: usize, sizes: Sizes) -> Vec<Hint> {
    let mut hints: Vec<Hint> = Vec::new();
    for h in holes.iter().filter(|h| h.net == net && h.layers.contains(&layer)) {
        let r = h.circle();
        let far = [r + h.slot.x.abs() as f64, r + h.slot.y.abs() as f64];
        let at = h.middle();
        hints.push(Hint {
            min: [at[0] - far[0], at[1] - far[1]],
            max: [at[0] + far[0], at[1] + far[1]],
            side: r * sizes.largest / SIZES.largest,
        });
    }
    let soldered_on = contacts.iter().filter(|c| c.net == net && !c.through);
    for c in soldered_on.filter(|c| c.layers.contains(&layer)) {
        let r = Rect::around(c.outlines.iter().flatten().copied());
        let (min, max) = ([r.min.x as f64, r.min.y as f64], [r.max.x as f64, r.max.y as f64]);
        let short = (max[0] - min[0]).min(max[1] - min[1]);
        let side = (short / 2.0 * sizes.largest / SIZES.largest).max(FINEST);
        hints.push(Hint { min, max, side });
    }
    hints
}
