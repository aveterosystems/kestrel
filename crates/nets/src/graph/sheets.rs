//! Carries names across sheets, from global names and through sheet pins.
//!
//! Ported from KiCad: eeschema/connection_graph.cpp.
//! Copyright (C) 2018 CERN
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Author: Jon Evans <jon@craftyjon.com>

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use super::Graph;
use super::buses::Renamed;
use super::sets::{apart, root_of};
use super::subgraph::Rank;

impl Graph<'_> {
    pub(super) fn join_sheets(&mut self) {
        let live: Vec<usize> = (0..self.subgraphs.len())
            .filter(|&i| self.subgraphs[i].absorbed_by.is_none())
            .collect();
        let global: Vec<usize> = live.iter().copied().filter(|&i| !self.subgraphs[i].local).collect();
        self.join_global_names(&global);
        for &i in &live {
            if self.subgraphs[i].dirty {
                self.spread_second_names(i, &global);
                self.propagate(i, false);
            }
        }
        for &i in &live {
            if self.subgraphs[i].dirty {
                self.propagate(i, true);
            }
        }
    }

    /// Names that meet anywhere are one net, however many steps apart they are.
    fn join_global_names(&mut self, global: &[usize]) {
        let mut parents = apart(self.subgraphs.len());
        let mut called: HashMap<&str, usize> = HashMap::new();
        for &i in global {
            let names = self.subgraphs[i].drivers.iter().filter(|d| d.rank >= Rank::GlobalPower);
            for driver in names {
                let first = *called.entry(&driver.name).or_insert(i);
                let (a, b) = (root_of(&mut parents, first), root_of(&mut parents, i));
                if a != b {
                    let key = |i: usize| (Reverse(self.subgraphs[i].rank()), &self.subgraphs[i].connection.full);
                    let (win, lose) = if key(a) < key(b) { (a, b) } else { (b, a) };
                    parents[lose] = win;
                }
            }
        }
        for &i in global {
            let best = &self.subgraphs[root_of(&mut parents, i)].connection;
            if self.subgraphs[i].connection.full != best.full {
                self.rename(i, &best.clone());
            }
        }
    }

    /// Something with several global names gives its own to whatever has one of the others.
    fn spread_second_names(&mut self, i: usize, global: &[usize]) {
        if self.subgraphs[i].local || !self.subgraphs[i].several {
            return;
        }
        for d in 0..self.subgraphs[i].drivers.len() {
            let s = &self.subgraphs[i];
            let (name, everywhere) = (&s.drivers[d].name, s.drivers[d].rank >= Rank::GlobalPower);
            if s.driver == Some(d) || *name == s.connection.full {
                continue;
            }
            let same: Vec<usize> = global
                .iter()
                .copied()
                .filter(|&o| o != i && (everywhere || self.subgraphs[o].sheet == s.sheet))
                .filter(|&o| self.subgraphs[o].drivers.iter().any(|d| d.name == *name))
                .collect();
            for o in same {
                self.rename(o, &self.subgraphs[i].connection.clone());
                self.subgraphs[o].dirty = false;
                self.propagate(o, false);
            }
        }
    }

    /// Finds everything one name reaches up and down the sheets, and settles on the best.
    pub(super) fn propagate(&mut self, i: usize, force: bool) {
        let mut renamed = vec![];
        if self.subgraphs[i].connection.is_bus() {
            self.tell_members(i, force, &mut renamed);
        }
        let s = &self.subgraphs[i];
        if s.up.is_empty() && s.down.is_empty() {
            self.subgraphs[i].dirty = false;
            return;
        }
        // Seen from above or below soon enough.
        if !force && !s.up.is_empty() && !s.down.is_empty() {
            return;
        }
        let reached = self.reached_from(i);
        for &r in &reached {
            self.subgraphs[r].dirty = false;
        }
        let best = self.best_named(&reached);
        let bus = self.subgraphs[best].connection.is_bus();
        for &r in &reached {
            if r != best {
                self.rename(r, &self.subgraphs[best].connection.clone());
            }
            if bus {
                self.tell_members(r, force, &mut renamed);
            }
        }
        if bus {
            self.tell_other_sheets(&reached, force, renamed);
        }
    }

    /// Everything joined to `i` through pins of sheets, itself first.
    fn reached_from(&self, i: usize) -> Vec<usize> {
        let mut seen = HashSet::from([i]);
        let mut found = vec![i];
        let mut n = 0;
        while let Some(&at) = found.get(n) {
            n += 1;
            let s = &self.subgraphs[at];
            for (below, name) in &s.down {
                for &o in &self.by_sheet[*below] {
                    let other = &self.subgraphs[o];
                    if other.strong && other.up.contains(name) && seen.insert(o) {
                        found.push(o);
                    }
                }
            }
            let parent = self.schematic.instances[s.sheet].parent.filter(|_| !s.up.is_empty());
            for &o in parent.map_or(&[][..], |p| &self.by_sheet[p]) {
                let other = &self.subgraphs[o];
                let mut pins = other.down.iter();
                let pin = pins.any(|(below, name)| *below == s.sheet && s.up.contains(name));
                if pin && other.connection.kind == s.connection.kind && seen.insert(o) {
                    found.push(o);
                }
            }
        }
        found
    }

    /// The one whose name all of them take. The first wins if its name is global.
    fn best_named(&self, reached: &[usize]) -> usize {
        let depth = |i: usize| self.paths[self.subgraphs[i].sheet].matches('/').count();
        let mut best = reached[0];
        if self.subgraphs[best].rank() >= Rank::GlobalPower {
            return best;
        }
        for &r in &reached[1..] {
            let (new, old) = (&self.subgraphs[r], &self.subgraphs[best]);
            let (rank, highest) = (new.rank(), old.rank());
            let (strong, was) = (rank >= Rank::Hierarchical, highest >= Rank::Hierarchical);
            let better = rank >= Rank::GlobalPower
                || (!was && strong)
                || (rank > highest && strong)
                || (rank == highest && strong && depth(r) < depth(best))
                || (rank == highest && depth(r) <= depth(best) && new.connection.full < old.connection.full);
            if better {
                best = r;
            }
        }
        best
    }

    /// A wire of the bus may have got a better name on the way, which the other sheets need too.
    fn tell_other_sheets(&mut self, reached: &[usize], force: bool, renamed: Renamed) {
        for (bus, place) in renamed {
            let Some(member) = self.subgraphs[bus].connection.at(place).cloned() else {
                continue;
            };
            for &r in reached {
                let connection = &mut self.subgraphs[r].connection;
                let same = connection.member(&member);
                if let Some(m) = same.and_then(|p| connection.at_mut(p)) {
                    m.take_name(&member);
                    // What this renames in turn is not told again.
                    self.tell_members(r, force, &mut vec![]);
                }
            }
        }
    }
}
