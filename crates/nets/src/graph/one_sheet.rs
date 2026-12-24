//! Joins what has the same name on one sheet.
//!
//! Ported from KiCad: eeschema/connection_graph.cpp.
//! Copyright (C) 2018 CERN
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Author: Jon Evans <jon@craftyjon.com>

use std::rc::Rc;

use super::Graph;
use super::connection::Connection;
use super::subgraph::{Driver, Rank, Subgraph, link};
use super::touching::entry_between;

impl Graph<'_> {
    /// Joins by name, and gives names that would clash a number.
    pub(super) fn join_names(&mut self) {
        self.by_sheet = vec![vec![]; self.paths.len()];
        for (i, s) in self.subgraphs.iter().enumerate() {
            self.by_sheet[s.sheet].push(i);
        }
        let mut changed = vec![];
        for i in 0..self.subgraphs.len() {
            if self.subgraphs[i].absorbed_by.is_some() {
                continue;
            }
            if !self.subgraphs[i].strong {
                self.number(i);
            }
            if self.subgraphs[i].strong && self.gather(i) {
                changed.push(i);
            }
        }
        for i in changed {
            let s = &mut self.subgraphs[i];
            if s.absorbed_by.is_none() {
                s.resolve(&self.paths[s.sheet], &self.aliases);
            }
        }
        for on_sheet in &mut self.by_sheet {
            on_sheet.retain(|&i| self.subgraphs[i].absorbed_by.is_none());
        }
    }

    /// Takes in everything on the sheet with one of its names, and notes what a bus carries.
    fn gather(&mut self, i: usize) -> bool {
        let others: Vec<usize> = self.by_sheet[self.subgraphs[i].sheet]
            .iter()
            .copied()
            .filter(|&o| o != i && self.subgraphs[o].strong && self.subgraphs[o].absorbed_by.is_none())
            .collect();
        let connection = self.subgraphs[i].connection.clone();
        let (bus, kind) = (connection.is_bus(), connection.kind);
        let mut check = vec![Rc::new(connection)];
        check.extend(self.other_names(i));
        let mut took = false;
        let mut n = 0;
        while let Some(member) = check.get(n).cloned() {
            n += 1;
            check.extend(member.members.iter().cloned().map(Rc::new));
            for &o in &others {
                let other = &self.subgraphs[o];
                if other.absorbed_by.is_some() || !other.answers_to(&member.short) {
                    continue;
                }
                if bus && !other.connection.is_bus() {
                    // Its members are no more its own than its name is, unless their wires lead into it.
                    if self.subgraphs[i].numbered && !self.leads_into(o, i) {
                        continue;
                    }
                    link(&mut self.subgraphs[i].neighbours, &member, o);
                    link(&mut self.subgraphs[o].buses, &member, i);
                } else if other.connection.kind == kind {
                    check.extend(self.other_names(o));
                    self.absorb(i, o);
                    took = true;
                }
            }
        }
        took
    }

    /// Whether an entry joins the wire to the bus.
    fn leads_into(&self, wire: usize, bus: usize) -> bool {
        let (wire, bus) = (&self.subgraphs[wire], &self.subgraphs[bus]);
        let sheet = &self.schematic.sheets[self.schematic.instances[bus.sheet].sheet];
        entry_between(sheet, &wire.items, &bus.items)
    }

    /// The names it has besides the chosen one.
    fn other_names(&self, i: usize) -> Vec<Rc<Connection>> {
        let s = &self.subgraphs[i];
        s.other_drivers()
            .filter_map(|d| self.named_by(s.sheet, d))
            .filter(|c| c.kind == s.connection.kind && c.short != s.connection.short)
            .map(Rc::new)
            .collect()
    }

    /// What a label or power pin would be called on its own.
    pub(super) fn named_by(&self, sheet: usize, driver: &Driver) -> Option<Connection> {
        if driver.rank < Rank::Hierarchical {
            return None;
        }
        let mut connection = Connection::new(sheet, &self.paths[sheet], true);
        connection.set(&driver.name, &self.aliases, 0);
        Some(connection)
    }

    /// Makes `o` part of `i`.
    fn absorb(&mut self, i: usize, o: usize) {
        let sheet = self.subgraphs[o].sheet;
        let empty = Subgraph {
            absorbed_by: Some(i),
            dirty: false,
            ..Subgraph::new(Connection::new(sheet, &self.paths[sheet], false))
        };
        let other = std::mem::replace(&mut self.subgraphs[o], empty);
        let s = &mut self.subgraphs[i];
        s.items.extend(other.items);
        s.drivers.extend(other.drivers);
        s.down.extend(other.down);
        s.up.extend(other.up);
        s.neighbours.extend(other.neighbours);
        s.buses.extend(other.buses);
        s.several |= other.several;
    }
}

impl Subgraph {
    /// Whether this is one of its names. Pins of child sheets count only when they name it.
    fn answers_to(&self, name: &str) -> bool {
        let second = |d: &Driver| d.rank != Rank::SheetPin && d.name == name;
        self.connection.short == name || (self.several && self.other_drivers().any(second))
    }
}
