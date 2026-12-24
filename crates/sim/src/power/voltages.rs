//! The voltages a solve starts from, and the currents that drive it.

use std::collections::HashMap;

use ecad_model::NetId;

use super::NOTHING;
use super::network::{Ends, Network};
use crate::setup::Setup;

impl Network {
    /// Every net at the voltage its source gives, before any current flows. What is solved for is
    /// the drop from there, or small drops would drown in large voltages.
    pub(super) fn at_rest(&self, setup: &Setup) -> Vec<f64> {
        let level = self.levels(setup);
        let at = |net: NetId| level.get(&net).copied().unwrap_or(0.0);
        let mut x = vec![0.0; self.size];
        for s in &self.sheets {
            x[s.first..s.first + s.sheet.free].fill(at(s.net));
        }
        for h in &self.holes {
            h.nodes.iter().for_each(|n| x[n.1] = at(h.net));
        }
        for c in &self.contacts {
            x[c.node] = at(c.net);
        }
        for ends in self.sources.iter().chain(&self.loads) {
            if let Some((a, b)) = ends.joined {
                x[a] = ends.from.first().map_or(0.0, |&c| x[self.contacts[c].node]);
                if let Some(b) = b {
                    x[b] = ends.to.first().map_or(0.0, |&c| x[self.contacts[c].node]);
                }
            }
        }
        for (i, dead) in self.dead.iter().enumerate() {
            if *dead {
                x[i] = 0.0;
            }
        }
        x
    }

    /// The voltage of each net that the sources reach, one source after the next.
    fn levels(&self, setup: &Setup) -> HashMap<NetId, f64> {
        let mut level: HashMap<NetId, f64> = HashMap::new();
        for _ in 0..=setup.sources.len() {
            for (s, ends) in setup.sources.iter().zip(&self.sources) {
                let net = |c: Option<&usize>| c.map(|&c| self.contacts[c].net);
                let Some(a) = net(ends.from.first()) else { continue };
                let low = net(ends.to.first()).map(|b| match (level.get(&a), level.get(&b)) {
                    (Some(v), None) if s.volts == 0.0 => (b, *v),
                    (_, v) => (b, v.copied().unwrap_or(0.0)),
                });
                if s.volts == 0.0 && low.is_some_and(|l| !level.contains_key(&a) && l.1 == 0.0) {
                    continue;
                }
                let base = low.map_or(0.0, |l| l.1);
                if let Some((b, v)) = low {
                    level.entry(b).or_insert(v);
                }
                level.entry(a).or_insert(base + s.volts);
            }
        }
        level
    }

    /// Carries an answer over from another mesh of the same nets.
    pub(super) fn guess_from(&self, old: &Network, values: &[f64], x: &mut [f64]) {
        for s in &self.sheets {
            let Some(o) = old.sheets.iter().find(|o| (o.net, o.layer) == (s.net, s.layer)) else {
                continue;
            };
            let known = &values[o.first..o.first + o.sheet.free];
            s.sheet.carry(&o.sheet, known, &mut x[s.first..s.first + s.sheet.free]);
        }
        for h in &self.holes {
            for &(layer, node) in &h.nodes {
                let sheet = old.sheets.iter().find(|o| (o.net, o.layer) == (h.net, layer));
                let old_hole = old.holes.iter().find(|o| o.at == h.at && o.net == h.net);
                let same = old_hole.and_then(|o| o.nodes.iter().find(|n| n.0 == layer));
                if let (Some(_), Some(n)) = (sheet, same) {
                    x[node] = values[n.1];
                }
            }
        }
        // Everything after the holes is laid out the same way in both.
        let tail = self.size - self.contacts.first().map_or(self.size, |c| c.node);
        if old.contacts.len() == self.contacts.len() && old.size >= tail {
            let (from, to) = (old.size - tail, self.size - tail);
            x[to..].copy_from_slice(&values[from..]);
        }
    }

    /// Current pushed into every value. `amps` is what each load draws.
    pub(super) fn drive(&self, setup: &Setup, rest: &[f64], amps: &[f64]) -> Vec<f64> {
        let mut b = vec![0.0; self.size];
        for (s, ends) in setup.sources.iter().zip(&self.sources) {
            // Not zero only where two sources disagree about the same net.
            let i = (s.volts - self.across(ends, rest)) / s.ohms.max(NOTHING);
            if let Some((from, to)) = ends.joined {
                b[from] += i;
                if let Some(to) = to {
                    b[to] -= i;
                }
            }
        }
        for (ends, &amps) in self.loads.iter().zip(amps) {
            match ends.joined {
                Some((from, to)) => {
                    b[from] -= amps;
                    if let Some(to) = to {
                        b[to] += amps;
                    }
                }
                None => {
                    ends.from
                        .iter()
                        .for_each(|&c| b[self.contacts[c].node] -= amps / ends.from.len() as f64);
                    ends.to
                        .iter()
                        .for_each(|&c| b[self.contacts[c].node] += amps / ends.to.len() as f64);
                }
            }
        }
        b
    }

    /// Volts between the two sides of a source or load, at the parts' own ends.
    pub(super) fn across(&self, ends: &Ends, x: &[f64]) -> f64 {
        match ends.joined {
            Some((a, b)) => x[a] - b.map_or(0.0, |b| x[b]),
            None => {
                let mean = |pins: &[usize]| {
                    pins.iter().map(|&c| x[self.contacts[c].node]).sum::<f64>() / pins.len().max(1) as f64
                };
                mean(&ends.from) - mean(&ends.to)
            }
        }
    }
}
