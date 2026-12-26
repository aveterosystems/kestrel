//! What a project says about its nets: the classes, which nets are in them, and the colours nets are shown in.
//!
//! - this file: the settings themselves, which are what an edit changes, and the colour a net is shown in
//! - `classes`: which classes a net is in, why, and the one class made of them
//! - `patterns`: the names a class can be given to
//!
//! A board holds what follows from them as well: [`Board::classes`] and the class of each of its nets.
//! [`Board::settle_classes`] works that out again.
//!
//! How nets find their classes and colours is ported from KiCad's `common/project/net_settings.cpp`.
//! Copyright (C) 2020 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

mod classes;
mod patterns;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use super::{Board, MADE, NetClass};

pub use classes::{Member, NetClasses, Why};

/// The class that every net without another is in.
pub const DEFAULT_CLASS: &str = "Default";

/// The classes of a project, who is in them, and the colours of single nets.
#[derive(Clone, Debug, PartialEq)]
pub struct NetSettings {
    /// The default class is first.
    pub classes: Vec<ClassSettings>,
    /// Names of nets, or patterns of them, each with the class they are given to.
    pub patterns: Vec<ClassPattern>,
    /// The classes that labels on the schematic give to nets.
    pub assigned: BTreeMap<Arc<str>, Vec<Arc<str>>>,
    /// The colours of single nets, as `0xRRGGBB`.
    pub colours: BTreeMap<Arc<str>, u32>,
}

/// A class as the project has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClassSettings {
    /// Tells it from the others whatever it is called, so that its place in the file is found again. The default class
    /// has 0.
    pub id: u32,
    pub values: NetClass,
    /// Of the classes of one net, the one with the lowest number that has a value gives it.
    pub priority: i64,
    /// What its copper and ratsnest lines are shown in, as `0xRRGGBB`.
    pub board_colour: Option<u32>,
    /// What its wires are shown in.
    pub sheet_colour: Option<u32>,
}

/// A name or pattern of nets that are in a class.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassPattern {
    pub pattern: Arc<str>,
    pub class: Arc<str>,
}

impl ClassSettings {
    /// A class that is in no file yet, with a number no other has.
    pub fn new(values: NetClass, priority: i64) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(MADE);
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            values,
            priority,
            ..Default::default()
        }
    }
}

impl Default for NetSettings {
    /// One class for all, which asks for nothing.
    fn default() -> Self {
        let values = NetClass {
            name: DEFAULT_CLASS.into(),
            ..Default::default()
        };
        Self {
            classes: vec![ClassSettings {
                values,
                priority: i32::MAX.into(),
                ..Default::default()
            }],
            patterns: Vec::new(),
            assigned: BTreeMap::new(),
            colours: BTreeMap::new(),
        }
    }
}

impl NetSettings {
    /// The class with exactly this name.
    pub fn class(&self, name: &str) -> Option<&ClassSettings> {
        self.classes.iter().find(|class| *class.values.name == *name)
    }

    /// Gives each class the number it has in other settings under the same name, so that both speak of the same ones.
    pub fn number_like(&mut self, others: &Self) {
        for class in &mut self.classes {
            let known = others.class(&class.values.name).map(|other| other.id);
            class.id = known.unwrap_or_else(|| ClassSettings::new(NetClass::default(), 0).id);
        }
    }

    /// The colour of a net on the board: its own, or else that of its class. `class` may be one made of several.
    pub fn board_colour(&self, net: &str, class: &str) -> Option<u32> {
        self.colour(net, class, |class| class.board_colour)
    }

    /// The colour of a net on the schematic. KiCad shows only that of the class there.
    pub fn sheet_colour(&self, net: &str, class: &str) -> Option<u32> {
        self.colour(net, class, |class| class.sheet_colour)
    }

    /// Whether any net can have a colour at all.
    pub fn has_colours(&self) -> bool {
        let has_one = |class: &ClassSettings| class.board_colour.is_some() || class.sheet_colour.is_some();
        !self.colours.is_empty() || self.classes.iter().any(has_one)
    }

    fn colour(&self, net: &str, class: &str, of: fn(&ClassSettings) -> Option<u32>) -> Option<u32> {
        // Like KiCad, the default class gives no colour, whatever the file says.
        let given = |name: &str| self.class(name).filter(|_| name != DEFAULT_CLASS).and_then(of);
        let own = self.colours.get(net).copied();
        own.or_else(|| given(class))
            .or_else(|| class.split(classes::BETWEEN).find_map(given))
    }
}

impl Board {
    /// Works out the classes, and that of each net, from what the project says about nets.
    pub fn settle_classes(&mut self) {
        let mut classes = NetClasses::new(self.net_settings.clone());
        let mut nets = (*self.nets).clone();
        for net in &mut nets {
            net.class = classes.place_of(&net.name);
        }
        self.classes = Arc::new(classes.into_values());
        self.nets = Arc::new(nets);
    }
}
