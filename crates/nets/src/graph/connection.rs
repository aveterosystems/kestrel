//! A name, and what it is made of.
//!
//! Ported from KiCad: eeschema/sch_connection.cpp, SCH_CONNECTION.
//! Copyright (C) 2018 CERN
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! Author: Jon Evans <jon@craftyjon.com>

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use ecad_model::Schematic;

use crate::bus::{self, Bus};
use crate::names::escape;

/// What the names of buses in braces stand for.
pub(super) type Aliases<'a> = HashMap<&'a str, &'a [Arc<str>]>;

pub(super) fn aliases(schematic: &Schematic) -> Aliases<'_> {
    let all = schematic.sheets.iter().flat_map(|s| s.bus_aliases.iter());
    all.map(|a| (&*a.name, &a.members[..])).collect()
}

/// What a bus such as `USB{DP DM}` carries, as it is called on its sheet. `None` for anything else,
/// buses that are only numbered among it.
pub fn bus_group(schematic: &Schematic, label: &str) -> Option<Vec<String>> {
    let mut connection = Connection::new(0, &"/".into(), true);
    connection.set(&escape(label), &aliases(schematic), 0);
    (connection.kind == Kind::Group).then(|| connection.local_nets())
}

/// A member of a bus, or a member of a member.
pub(super) type Place = (usize, Option<usize>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Net,
    /// `D[0..7]`
    Vector,
    /// `USB{DP DM}`
    Group,
}

#[derive(Clone, Debug)]
pub(super) struct Connection {
    pub kind: Kind,
    /// The sheet that gave the name.
    pub sheet: usize,
    path: Rc<str>,
    /// Whether the name belongs to its sheet and so starts with its path.
    pathed: bool,
    name: String,
    prefix: String,
    pub suffix: String,
    /// What the thing is called on its own sheet, whatever name it took on since.
    local: String,
    local_prefix: String,
    pub bus_prefix: String,
    /// The place in a vector.
    index: Option<usize>,
    pub members: Vec<Connection>,
    /// Without the path of its sheet.
    pub short: String,
    pub full: String,
}

impl Connection {
    pub fn new(sheet: usize, path: &Rc<str>, pathed: bool) -> Self {
        Self {
            kind: Kind::Net,
            sheet,
            path: path.clone(),
            pathed,
            name: String::new(),
            prefix: String::new(),
            suffix: String::new(),
            local: String::new(),
            local_prefix: String::new(),
            bus_prefix: String::new(),
            index: None,
            members: vec![],
            short: String::new(),
            full: String::new(),
        }
    }

    /// A net on a sheet that only a bus label there speaks of.
    pub fn carried(sheet: usize, path: &Rc<str>, name: String) -> Self {
        let mut carried = Self::new(sheet, path, true);
        carried.name = name;
        carried.renew();
        carried
    }

    pub fn is_bus(&self) -> bool {
        self.kind != Kind::Net
    }

    /// Puts the names together again after one of their parts changed.
    pub fn renew(&mut self) {
        self.short = format!("{}{}{}", self.prefix, self.name, self.suffix);
        self.full = if self.pathed {
            format!("{}{}", self.path, self.short)
        } else {
            self.short.clone()
        };
    }

    pub fn whole_local(&self) -> String {
        format!("{}{}{}", self.local_prefix, self.local, self.suffix)
    }

    /// Names it as a label does, `depth` buses deep.
    pub fn set(&mut self, label: &str, aliases: &Aliases, depth: u32) {
        self.name = label.to_owned();
        self.local = label.to_owned();
        self.local_prefix = self.prefix.clone();
        self.members.clear();
        self.kind = Kind::Net;
        // Buses inside buses inside buses only come from damaged files.
        match bus::parse(label).filter(|_| depth < 4) {
            None => {}
            Some(Bus::Vector(names)) => self.set_vector(names),
            Some(Bus::Group(prefix, names)) => self.set_group(prefix, names, aliases, depth),
        }
        self.renew();
    }

    fn set_vector(&mut self, names: Vec<String>) {
        self.kind = Kind::Vector;
        for (i, name) in names.into_iter().enumerate() {
            let mut member = Self::new(self.sheet, &self.path, self.pathed);
            member.prefix = self.prefix.clone();
            member.local_prefix = self.prefix.clone();
            member.local = name.clone();
            member.name = name;
            member.index = Some(i);
            member.renew();
            self.members.push(member);
        }
    }

    fn set_group(&mut self, prefix: String, names: Vec<String>, aliases: &Aliases, depth: u32) {
        self.kind = Kind::Group;
        let dotted = if prefix.is_empty() {
            String::new()
        } else {
            format!("{prefix}.")
        };
        self.bus_prefix = prefix;
        for name in names {
            let alias = aliases
                .get(name.as_str())
                .map(|a| a.iter().map(|m| escape(m)).collect());
            for name in alias.unwrap_or_else(|| vec![name]) {
                let mut member = Self::new(self.sheet, &self.path, self.pathed);
                member.prefix = dotted.clone();
                member.set(&name, aliases, depth + 1);
                self.members.push(member);
            }
        }
    }

    /// Takes on another name, and keeps what the thing was called here.
    pub fn take_name(&mut self, from: &Connection) {
        let was = self.kind;
        self.kind = from.kind;
        self.sheet = from.sheet;
        self.path = from.path.clone();
        self.pathed = from.pathed;
        self.name = from.name.clone();
        if self.local.is_empty() {
            self.local = from.local.clone();
            self.local_prefix = from.prefix.clone();
        }
        self.prefix = from.prefix.clone();
        self.suffix = from.suffix.clone();
        if from.is_bus() {
            self.take_members(was, from);
        }
        self.renew();
    }

    fn take_members(&mut self, was: Kind, from: &Connection) {
        if was != from.kind || self.members.is_empty() {
            self.members = from.members.clone();
        } else if was == Kind::Vector {
            for (member, other) in self.members.iter_mut().zip(&from.members) {
                member.take_name(other);
            }
        } else {
            for member in &mut self.members {
                if let Some(other) = from.members.iter().find(|o| o.local == member.local) {
                    member.take_name(other);
                }
            }
        }
    }

    /// The member of this bus that something called `wanted` on its own sheet is.
    pub fn member(&self, wanted: &Connection) -> Option<Place> {
        match self.kind {
            Kind::Net => None,
            // Members of a vector match by place, as each sheet may call them otherwise.
            Kind::Vector => {
                let i = self.members.iter().position(|m| m.index == wanted.index)?;
                Some((i, None))
            }
            Kind::Group => self
                .member_by_name(&wanted.local)
                .or_else(|| self.places().nth(wanted.index?)),
        }
    }

    /// The first member of a group with this name, or else the last vector that has one inside.
    fn member_by_name(&self, local: &str) -> Option<Place> {
        let mut found = None;
        for (i, member) in self.members.iter().enumerate() {
            if member.kind == Kind::Vector {
                let inside = member.members.iter().position(|n| n.local == local);
                found = inside.map(|j| (i, Some(j))).or(found);
            } else if member.local == local {
                return Some((i, None));
            }
        }
        found
    }

    /// Every member of a group, with the members of its vectors in place of the vectors.
    fn places(&self) -> impl Iterator<Item = Place> {
        self.members.iter().enumerate().flat_map(|(i, m)| match m.kind {
            Kind::Vector => (0..m.members.len()).map(|j| (i, Some(j))).collect(),
            _ => vec![(i, None)],
        })
    }

    pub fn at(&self, (i, inside): Place) -> Option<&Connection> {
        let member = self.members.get(i)?;
        match inside {
            None => Some(member),
            Some(j) => member.members.get(j),
        }
    }

    pub fn at_mut(&mut self, (i, inside): Place) -> Option<&mut Connection> {
        let member = self.members.get_mut(i)?;
        match inside {
            None => Some(member),
            Some(j) => member.members.get_mut(j),
        }
    }

    /// What the nets in it are called on its sheet.
    pub fn local_nets(&self) -> Vec<String> {
        let nets = |member: &Self| {
            if member.is_bus() {
                member.local_nets()
            } else {
                vec![member.whole_local()]
            }
        };
        self.members.iter().flat_map(nets).collect()
    }

    /// Every net in it, through buses inside buses.
    pub fn nets(&self, out: &mut Vec<String>) {
        for member in &self.members {
            if member.is_bus() {
                member.nets(out)
            } else {
                out.push(member.full.clone())
            }
        }
    }
}
