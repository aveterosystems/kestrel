//! What is joined on one sheet, and which of its names it goes by.
//!
//! Ported from KiCad: eeschema/connection_graph.cpp, CONNECTION_SUBGRAPH.
//! Copyright (C) 2018 CERN
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Author: Jon Evans <jon@craftyjon.com>

use std::cmp::Ordering;
use std::collections::HashSet;
use std::rc::Rc;

use super::connection::{Aliases, Connection};
use crate::Item;

/// How much a name counts, the least first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Rank {
    None,
    Pin,
    SheetPin,
    Hierarchical,
    Local,
    /// A power symbol that only counts on its own sheet.
    LocalPower,
    GlobalPower,
    Global,
}

/// Something that can give a net its name.
#[derive(Clone)]
pub(super) struct Driver {
    pub item: Item,
    pub rank: Rank,
    pub name: String,
    /// The name if nothing else is on the net.
    pub alone: Option<String>,
    /// Goes before others of its rank: outputs of sheets, and pins of power symbols.
    pub first: bool,
    /// What a bus label carries, once it has named a bus.
    pub carries: Option<HashSet<String>>,
}

impl Driver {
    pub fn new(item: Item, rank: Rank, name: String) -> Self {
        Self {
            item,
            rank,
            name,
            alone: None,
            first: false,
            carries: None,
        }
    }

    /// Which of two of the same rank comes first.
    fn compare(&self, other: &Self) -> Ordering {
        let wider = match (&self.carries, &other.carries) {
            (Some(a), Some(b)) => b.is_subset(a).cmp(&a.is_subset(b)).reverse(),
            _ => Ordering::Equal,
        };
        let made_up = |d: &Self| d.name.contains("-Pad");
        wider
            .then(other.first.cmp(&self.first))
            .then(made_up(self).cmp(&made_up(other)))
            .then_with(|| self.name.cmp(&other.name))
    }
}

/// Nets that a bus carries, or buses that carry a net: the member, and the subgraphs it is on.
pub(super) type Links = Vec<(Rc<Connection>, Vec<usize>)>;

/// Notes that `subgraph` is on `member`, once.
pub(super) fn link(links: &mut Links, member: &Rc<Connection>, subgraph: usize) {
    match links.iter_mut().find(|(m, _)| Rc::ptr_eq(m, member)) {
        Some((_, all)) if all.contains(&subgraph) => {}
        Some((_, all)) => all.push(subgraph),
        None => links.push((member.clone(), vec![subgraph])),
    }
}

pub(super) struct Subgraph {
    pub sheet: usize,
    pub items: Vec<Item>,
    pub drivers: Vec<Driver>,
    /// A place in `drivers`.
    pub driver: Option<usize>,
    /// Means nothing once it is part of another.
    pub connection: Connection,
    /// Whether it can be joined by name.
    pub strong: bool,
    /// Whether it is a pin of a child sheet that shares its name with something it does not touch.
    pub numbered: bool,
    /// Whether more than one name could join it to others.
    pub several: bool,
    /// Whether its name stays within its sheet.
    pub local: bool,
    /// Whether the other sheets have yet to be told of its name.
    pub dirty: bool,
    pub absorbed_by: Option<usize>,
    /// Pins of child sheets: the child's place, and the name.
    pub down: Vec<(usize, String)>,
    /// Names on hierarchical labels.
    pub up: Vec<String>,
    /// For a bus, what it carries and who that is on this sheet.
    pub neighbours: Links,
    /// The other way around.
    pub buses: Links,
}

impl Subgraph {
    /// Nothing yet, on the sheet of `connection`.
    pub fn new(connection: Connection) -> Self {
        Self {
            sheet: connection.sheet,
            items: vec![],
            drivers: vec![],
            driver: None,
            connection,
            strong: false,
            numbered: false,
            several: false,
            local: false,
            dirty: true,
            absorbed_by: None,
            down: vec![],
            up: vec![],
            neighbours: vec![],
            buses: vec![],
        }
    }

    pub fn rank(&self) -> Rank {
        self.driver.map_or(Rank::None, |d| self.drivers[d].rank)
    }

    /// Those that could have named it but did not.
    pub fn other_drivers(&self) -> impl Iterator<Item = &Driver> {
        let others = self.drivers.iter().enumerate();
        others.filter(|(d, _)| Some(*d) != self.driver).map(|(_, d)| d)
    }

    /// Chooses who names it.
    pub fn resolve(&mut self, path: &Rc<str>, aliases: &Aliases) {
        let before = self.driver.map(|d| self.drivers[d].item);
        let Some(best) = self.drivers.iter().map(|d| d.rank).max() else {
            return;
        };
        self.several = self.several || self.drivers.iter().filter(|d| d.rank >= Rank::Hierarchical).count() > 1;
        if best >= Rank::Hierarchical {
            self.strong = true;
            self.drivers.retain(|d| d.rank >= Rank::Hierarchical);
        }
        self.local = best < Rank::GlobalPower;
        let all = self.drivers.iter().enumerate().filter(|(_, d)| d.rank == best);
        let Some((chosen, driver)) = all.min_by(|a, b| a.1.compare(b.1)) else {
            return;
        };
        let pathed = matches!(
            driver.rank,
            Rank::SheetPin | Rank::Hierarchical | Rank::Local | Rank::LocalPower
        );
        let mut connection = Connection::new(self.sheet, path, pathed);
        if before == Some(driver.item) {
            connection.suffix = self.connection.suffix.clone();
        }
        connection.set(&driver.name, aliases, 0);
        let carries = connection
            .is_bus()
            .then(|| connection.members.iter().map(Connection::whole_local).collect());
        self.drivers[chosen].carries = carries;
        self.driver = Some(chosen);
        self.connection = connection;
    }
}
