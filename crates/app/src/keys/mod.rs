//! Shortcuts: which keys run which command, pairs of keys, and changing them.
//!
//! - `sets`: the keys of Altium Designer, OrCAD and KiCad
//! - `names`: how a key is written here, on screen and for the system
//! - `press`: what happens when a key is pressed in the window

mod names;
pub(crate) mod press;
mod sets;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap};

use crate::commands::{COMMANDS, Command, Place, index};

pub(crate) use names::{chord, show, stroke};
pub(crate) use sets::KeySet;

/// The keys of every command, worked out from a set and the user's own changes.
pub(crate) struct Keys {
    set: KeySet,
    own: BTreeMap<String, String>,
    of: Vec<Vec<String>>,
}

/// What a key press leads to.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Press {
    Run(&'static str),
    /// The first keys of several: show what can follow.
    Wait(String),
    /// A pair that was started is given up.
    Cancel,
    Nothing,
}

/// What a change of shortcut did.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Changed {
    Set,
    Cleared,
    /// Commands left with no keys at all.
    Lost(Vec<&'static str>),
    /// The first key already does something alone, so the pair cannot be typed.
    Blocked,
}

impl Keys {
    pub(crate) fn new(set: KeySet, own: BTreeMap<String, String>) -> Self {
        let mut keys = Self { set, own, of: vec![] };
        keys.work_out();
        keys
    }

    pub(crate) fn own(&self) -> &BTreeMap<String, String> {
        &self.own
    }

    fn asked(&self, command: &Command) -> impl Iterator<Item = String> + use<> {
        let set = self
            .set
            .changes()
            .iter()
            .find(|(id, _)| *id == command.id)
            .map_or(command.keys, |(_, k)| k);
        let text = self.own.get(command.id).cloned().unwrap_or_else(|| set.to_owned());
        text.split('|')
            .filter(|k| !k.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>()
            .into_iter()
    }

    /// A pair such as R I cannot be typed when R alone already does something in the same place,
    /// so it is not offered.
    fn work_out(&mut self) {
        let asked: Vec<Vec<String>> = COMMANDS.iter().map(|c| self.asked(c).collect()).collect();
        let mut single: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, keys) in asked.iter().enumerate() {
            for k in keys.iter().filter(|k| !k.contains(' ')) {
                single.entry(k).or_default().push(i);
            }
        }
        let free = |i: usize, k: &String| {
            let Some((first, _)) = k.split_once(' ') else {
                return true;
            };
            let takers = single.get(first).into_iter().flatten();
            !takers.into_iter().any(|&j| j != i && COMMANDS[i].meets(&COMMANDS[j]))
        };
        self.of = asked
            .iter()
            .enumerate()
            .map(|(i, keys)| keys.iter().filter(|k| free(i, k)).cloned().collect())
            .collect();
    }

    pub(crate) fn of(&self, id: &str) -> &[String] {
        index(id).map_or(&[], |i| &self.of[i])
    }

    /// The first shortcut of a command as it is written on this system, or nothing.
    pub(crate) fn text(&self, id: &str) -> String {
        self.of(id).first().map(|k| show(k)).unwrap_or_default()
    }

    /// What a key does, given the one held before it and which commands apply here.
    pub(crate) fn press(&self, held: Option<&str>, chord: &str, here: impl Fn(&Command) -> bool) -> Press {
        if held.is_some() && chord == "Escape" {
            return Press::Cancel;
        }
        let find = |keys: &str| {
            let hit = |(c, of): &(&Command, &Vec<String>)| of.iter().any(|k| k == keys) && here(c);
            // `min_by_key` takes the first of those that are alike.
            let hits = COMMANDS.iter().zip(&self.of).filter(hit);
            hits.min_by_key(|(c, _)| c.place != Place::Assembly).map(|(c, _)| c.id)
        };
        if let Some(so_far) = held.map(|h| format!("{h} {chord}")) {
            if let Some(id) = find(&so_far) {
                return Press::Run(id);
            }
            if !self.after(&so_far, &here).is_empty() {
                return Press::Wait(so_far);
            }
        }
        if let Some(id) = find(chord) {
            return Press::Run(id);
        }
        if self.after(chord, &here).is_empty() {
            return if held.is_some() { Press::Cancel } else { Press::Nothing };
        }
        Press::Wait(chord.to_owned())
    }

    /// Everything that can follow the first keys of a shortcut.
    pub(crate) fn after(&self, first: &str, here: impl Fn(&Command) -> bool) -> Vec<(String, &'static Command)> {
        let rest = |k: &String| Some(k.strip_prefix(first)?.strip_prefix(' ')?.to_owned());
        COMMANDS
            .iter()
            .zip(&self.of)
            .filter(|(c, _)| here(c))
            .flat_map(|(c, of)| of.iter().filter_map(rest).map(move |k| (k, c)))
            .collect()
    }

    /// Gives a command new keys, taking them from any other that would be in the way.
    pub(crate) fn set(&mut self, id: &'static str, keys: &str) -> Changed {
        let Some(me) = index(id) else { return Changed::Set };
        let had: Vec<usize> = (0..COMMANDS.len())
            .filter(|&i| i != me && COMMANDS[i].ready && !self.of[i].is_empty())
            .collect();
        for (i, c) in COMMANDS.iter().enumerate() {
            if i == me || keys.is_empty() || !c.meets(&COMMANDS[me]) {
                continue;
            }
            let now: Vec<String> = self.asked(c).collect();
            if now.iter().any(|k| k == keys) {
                let left: Vec<String> = now.into_iter().filter(|k| k != keys).collect();
                self.own.insert(c.id.to_owned(), left.join("|"));
            }
        }
        self.own.insert(id.to_owned(), keys.to_owned());
        self.work_out();
        let lost: Vec<_> = had
            .into_iter()
            .filter(|&i| self.of[i].is_empty())
            .map(|i| COMMANDS[i].title)
            .collect();
        if keys.contains(' ') && self.of[me].is_empty() {
            Changed::Blocked
        } else if !lost.is_empty() {
            Changed::Lost(lost)
        } else if keys.is_empty() {
            Changed::Cleared
        } else {
            Changed::Set
        }
    }

    pub(crate) fn reset(&mut self, id: &str) {
        self.own.remove(id);
        self.work_out();
    }

    pub(crate) fn reset_all(&mut self) {
        self.own.clear();
        self.work_out();
    }

    /// The shortcuts of one key the system can handle itself, so its menus show them. A plain
    /// letter is left out, as it would be taken from someone typing.
    pub(crate) fn native(&self) -> Vec<(&'static str, String)> {
        let safe = |k: &&String| {
            !k.contains(' ')
                && (k.starts_with("Ctrl+")
                    || k.starts_with("Alt+")
                    || k.trim_start_matches("Shift+").len() > 1 && k.trim_start_matches("Shift+").starts_with('F'))
        };
        // The system shows the last one it was given, and the first is the one we want shown.
        let mut all = vec![];
        // Those for a track on its way mean something else at any other time.
        for (c, of) in COMMANDS
            .iter()
            .zip(&self.of)
            .filter(|(c, _)| !matches!(c.place, Place::Routing | Place::Tuning))
        {
            all.extend(of.iter().filter(safe).rev().map(|k| (c.id, stroke(k))));
        }
        all
    }
}
