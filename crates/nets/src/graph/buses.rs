//! Brings buses and the wires that carry their members to one name.
//!
//! Ported from KiCad: eeschema/connection_graph.cpp.
//! Copyright (C) 2018 CERN
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Author: Jon Evans <jon@craftyjon.com>

use super::Graph;
use super::connection::{Connection, Place};
use super::subgraph::{Rank, Subgraph};
use crate::Item;

/// Members that took the name of a wire: the bus, and the member's place in it.
pub(super) type Renamed = Vec<(usize, Place)>;

impl Graph<'_> {
    /// Every net a bus label carries is there on that sheet, wire or no wire.
    pub(super) fn add_bus_members(&mut self) {
        for i in 0..self.subgraphs.len() {
            let s = &self.subgraphs[i];
            let label = s.driver.is_some_and(|d| matches!(s.drivers[d].item, Item::Label(_)));
            if !label {
                continue;
            }
            let sheet = s.sheet;
            let nets = s.connection.members.iter().filter(|m| !m.is_bus());
            for name in nets.map(Connection::whole_local).collect::<Vec<_>>() {
                let carried = Connection::carried(sheet, &self.paths[sheet], name.clone());
                self.by_name.entry(name).or_default().push(self.subgraphs.len());
                self.subgraphs.push(Subgraph {
                    strong: true,
                    ..Subgraph::new(carried)
                });
            }
        }
    }

    /// Brings what a bus carries and the wires of those names on its sheet to one name.
    pub(super) fn tell_members(&mut self, bus: usize, force: bool, renamed: &mut Renamed) {
        let mut all = self.subgraphs[bus].neighbours.clone();
        // The first of several names on one wire wins, so their order must not be chance.
        all.sort_by(|a, b| a.0.full.cmp(&b.0.full));
        for (key, wires) in all {
            for wire in wires {
                let wire = self.owner(wire);
                let Some(place) = self.place_in_bus(bus, &key, wire) else {
                    continue;
                };
                let member = self.subgraphs[bus].connection.at(place).cloned();
                let Some(member) = member.filter(|m| self.differs(bus, wire, m)) else {
                    continue;
                };
                if self.subgraphs[wire].rank() < Rank::GlobalPower {
                    self.rename(wire, &member);
                    self.subgraphs[wire].dirty = true;
                    self.propagate(wire, force);
                }
                let name = self.subgraphs[wire].connection.clone();
                if name.full != member.full
                    && let Some(m) = self.subgraphs[bus].connection.at_mut(place)
                {
                    m.take_name(&name);
                    if !renamed.contains(&(bus, place)) {
                        renamed.push((bus, place));
                    }
                }
            }
        }
    }

    /// Which member of the bus the wire is.
    fn place_in_bus(&self, bus: usize, key: &Connection, wire: usize) -> Option<Place> {
        let bus = &self.subgraphs[bus].connection;
        bus.member(key).or_else(|| {
            // It may go by another of its names in the bus above.
            let s = &self.subgraphs[wire];
            let mut names = s.drivers.iter().filter(|_| s.several);
            names.find_map(|d| bus.member(&self.named_by(s.sheet, d)?))
        })
    }

    /// Whether the wire and the member have yet to agree on a name.
    fn differs(&self, bus: usize, wire: usize, member: &Connection) -> bool {
        let bus = &self.subgraphs[bus].connection;
        let name = &self.subgraphs[wire].connection;
        if name.full == member.full || name.is_bus() {
            return false;
        }
        let named_elsewhere = name.sheet != self.subgraphs[wire].sheet
            && (name.sheet != bus.sheet || bus.members.iter().any(|m| m.full == name.full));
        !named_elsewhere
    }

    /// A wire on two buses ties the names in both.
    pub(super) fn join_buses(&mut self) {
        for i in 0..self.subgraphs.len() {
            let s = &self.subgraphs[i];
            if s.absorbed_by.is_some() || s.buses.len() < 2 || s.connection.is_bus() {
                continue;
            }
            let connection = s.connection.clone();
            for (key, buses) in s.buses.clone() {
                for bus in buses {
                    for same in self.on_every_sheet(self.owner(bus)) {
                        self.rename_member(same, &key, &connection);
                    }
                }
            }
        }
    }

    /// A bus is there once for every sheet it is on.
    fn on_every_sheet(&self, bus: usize) -> Vec<usize> {
        let name = &self.subgraphs[bus].connection.full;
        let mut same = vec![bus];
        for &o in self.by_name.get(name).into_iter().flatten() {
            let o = self.owner(o);
            let other = &self.subgraphs[o].connection;
            if other.is_bus() && other.full == *name && !same.contains(&o) {
                same.push(o);
            }
        }
        same
    }

    /// Gives one member of a bus another name, and with it every wire of the old name.
    fn rename_member(&mut self, bus: usize, key: &Connection, to: &Connection) {
        let connection = &self.subgraphs[bus].connection;
        let Some(place) = connection.member(key) else { return };
        let old = connection.at(place).map(|m| m.full.clone());
        let Some(old) = old.filter(|name| *name != to.full) else {
            return;
        };
        let mut wires: Vec<usize> = vec![];
        for (member, on) in &self.subgraphs[bus].neighbours {
            if connection.member(member) == Some(place) {
                wires.extend(on.iter().filter(|&&n| self.subgraphs[n].rank() < Rank::GlobalPower));
            }
        }
        wires.extend(self.by_name.get(&old).into_iter().flatten());
        if let Some(member) = self.subgraphs[bus].connection.at_mut(place) {
            member.take_name(to);
        }
        for wire in wires {
            self.rename(self.owner(wire), to);
        }
    }
}
