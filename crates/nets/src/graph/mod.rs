//! Finds what is joined, and names it.
//!
//! - `touching` finds what meets on one sheet, and `drivers` what could name it.
//! - `connection` is a name and what it is made of. `subgraph` is what is joined on one sheet.
//! - `one_sheet` joins what has the same name there, and `numbering` keeps other names apart.
//! - `sheets` carries names from sheet to sheet, and `buses` between a bus and its wires.
//! - `sets` is a small tool for finding what belongs together.
//!
//! Ported from KiCad: eeschema/connection_graph.cpp and eeschema/sch_connection.cpp, and the
//! default names of pins from eeschema/sch_pin.cpp.
//! Copyright (C) 2018 CERN
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Author: Jon Evans <jon@craftyjon.com>

mod buses;
mod connection;
mod drivers;
mod numbering;
mod one_sheet;
mod sets;
mod sheets;
mod subgraph;
mod touching;

use std::collections::HashMap;
use std::rc::Rc;

use ecad_model::Schematic;

use connection::{Aliases, Connection};
use subgraph::{Driver, Subgraph};

use crate::Item;
use crate::page::Page;

/// Things on one use of a sheet that are joined.
pub(crate) struct Group {
    pub instance: usize,
    pub items: Vec<Item>,
    /// Empty when nothing gives it a name.
    pub name: String,
    /// The names of the nets a bus carries.
    pub members: Vec<String>,
}

pub(crate) fn build(schematic: &Schematic) -> Vec<Group> {
    let mut graph = Graph::new(schematic);
    let mut nameless = vec![];
    for instance in 0..schematic.instances.len() {
        if let Some(page) = Page::new(schematic, instance) {
            graph.read(page, &mut nameless);
        }
    }
    graph.index_names();
    graph.add_bus_members();
    graph.join_names();
    graph.join_sheets();
    graph.join_buses();
    graph.finish(nameless)
}

struct Graph<'a> {
    schematic: &'a Schematic,
    aliases: Aliases<'a>,
    /// The path of names to every use of a sheet.
    paths: Vec<Rc<str>>,
    /// By sheet use and the uuid of a child sheet.
    below: HashMap<(usize, &'a str), usize>,
    subgraphs: Vec<Subgraph>,
    by_name: HashMap<String, Vec<usize>>,
    by_sheet: Vec<Vec<usize>>,
}

impl<'a> Graph<'a> {
    fn new(schematic: &'a Schematic) -> Self {
        let mut aliases = Aliases::new();
        for alias in schematic.sheets.iter().flat_map(|s| s.bus_aliases.iter()) {
            aliases.insert(&alias.name, &alias.members);
        }
        let paths = (0..schematic.instances.len())
            .map(|i| Page::new(schematic, i).map_or_else(|| "/".into(), |p| p.path().into()));
        let mut below = HashMap::new();
        for (i, at) in schematic.instances.iter().enumerate() {
            if let Some(parent) = at.parent {
                below.insert((parent, at.path.rsplit('/').next().unwrap_or("")), i);
            }
        }
        Self {
            schematic,
            aliases,
            paths: paths.collect(),
            below,
            subgraphs: vec![],
            by_name: HashMap::new(),
            by_sheet: vec![],
        }
    }

    /// Takes in what is joined on one use of a sheet. What has no name goes to `nameless`.
    fn read(&mut self, page: Page<'a>, nameless: &mut Vec<Group>) {
        for items in touching::groups(page) {
            let subgraph = self.subgraph(page, items);
            if subgraph.driver.is_some() {
                self.subgraphs.push(subgraph);
            } else {
                nameless.push(Group {
                    instance: page.instance,
                    items: subgraph.items,
                    name: String::new(),
                    members: vec![],
                });
            }
        }
    }

    /// What `i` has become part of.
    fn owner(&self, mut i: usize) -> usize {
        while let Some(next) = self.subgraphs[i].absorbed_by {
            i = next;
        }
        i
    }

    fn rename(&mut self, i: usize, to: &Connection) {
        let connection = &mut self.subgraphs[i].connection;
        let was = std::mem::take(&mut connection.full);
        connection.take_name(to);
        let now = connection.full.clone();
        if now != was {
            if let Some(all) = self.by_name.get_mut(&was) {
                all.retain(|&s| s != i);
            }
            self.by_name.entry(now).or_default().push(i);
        }
    }

    fn finish(mut self, nameless: Vec<Group>) -> Vec<Group> {
        for s in &mut self.subgraphs {
            // A pin all by itself is not connected, whatever else it is called.
            if !s.strong
                && let [Driver { alone: Some(name), .. }] = &s.drivers[..]
            {
                s.connection.set(name, &self.aliases, 0);
            }
        }
        // What is part of another has given its items away.
        let named = self.subgraphs.into_iter().filter(|s| !s.items.is_empty()).map(|s| {
            let mut members = vec![];
            s.connection.nets(&mut members);
            Group {
                instance: s.sheet,
                items: s.items,
                name: s.connection.full,
                members,
            }
        });
        named.chain(nameless).collect()
    }
}
