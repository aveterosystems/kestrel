//! What is said of the texts on the silkscreen once they are placed.

use std::collections::BTreeSet;

use ecad_model::Board;
use ecad_place::Names;

use super::captions::Planned;
use super::references::Changed;
use super::wanted::Wanted;
use crate::{
    Place,
    names::by_name,
    words::{counted, listed},
};

/// How many are named in one line.
const NAMED: usize = 12;

pub(super) struct Said<'a> {
    pub board: &'a Board,
    pub names: &'a Names,
    pub references: &'a Changed,
    pub wanted: &'a Wanted,
    pub planned: &'a [Planned<'a>],
    /// How many texts were written, and how many of ours taken away for them or for good.
    pub written: usize,
    pub removed: usize,
}

impl Said<'_> {
    /// What was done, or why nothing was.
    pub fn what(&self) -> String {
        // One that is shown at the place it has counts as well.
        let moved = self.names.places.iter().map(|place| place.part);
        let placed: BTreeSet<u32> = moved.chain(self.references.shown.iter().copied()).collect();
        let placed = [(self.written, "text"), (placed.len(), "reference")];
        let placed: Vec<String> = placed
            .iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, one)| counted(*n, one))
            .collect();
        let hidden = self.references.hidden.len();
        let mut done = Vec::new();
        if !placed.is_empty() {
            done.push(format!("Placed {}.", placed.join(" and ")));
        } else if self.removed > 0 {
            done.push(format!("Removed {}.", counted(self.removed, "text")));
        }
        if hidden > 0 {
            done.push(format!("Hid {}.", counted(hidden, "reference")));
        }
        if !done.is_empty() {
            return done.join(" ");
        }
        let is_clear = self.names.unclear.is_empty() && self.names.no_room.is_empty();
        match (self.names.looked_at + self.planned.len(), is_clear) {
            (0, _) => "Nothing to place. The references are hidden, locked or not on the silkscreen.".into(),
            (_, true) => "The silkscreen is clear already.".into(),
            _ => "Nothing to improve.".into(),
        }
    }

    /// What it couldn't do, and what somebody has to say.
    pub fn left(&self) -> Vec<String> {
        let references = |parts: &[u32]| {
            parts
                .iter()
                .map(|&part| self.reference(part as usize))
                .collect::<Vec<_>>()
        };
        let no_room = self
            .names
            .no_room
            .iter()
            .map(|&n| self.subject(&self.planned[n]))
            .collect();
        let unknown = self.wanted.unknown.iter().map(|&part| self.reference(part)).collect();
        let lines = [
            ("No room for the text of", no_room),
            ("No clear place for the reference of", references(&self.names.unclear)),
            ("Locked", references(&self.names.locked)),
            ("Nothing says what these are for. Give texts for", unknown),
        ];
        let line = |(what, mut all): (&str, Vec<String>)| {
            all.sort_by(|a, b| by_name(a, b));
            all.dedup();
            (!all.is_empty()).then(|| format!("{what}: {}.", listed(all, NAMED)))
        };
        lines.into_iter().filter_map(line).collect()
    }

    /// The same as places on the board.
    pub fn places(&self) -> Vec<Place> {
        let at = |part: usize, text: String| Place::new(text, self.board.footprints[part].place.at, None);
        let no_room = self.names.no_room.iter().filter_map(|&n| {
            let planned = &self.planned[n];
            let part = planned.entries[0].marking.part()?;
            Some(at(part, format!("No room for the text of {}", self.subject(planned))))
        });
        let unclear = self.names.unclear.iter().map(|&part| part as usize);
        let unclear = unclear.map(|part| at(part, format!("No clear place for {}", self.reference(part))));
        let unknown = self.wanted.unknown.iter();
        let unknown = unknown.map(|&part| at(part, format!("Type what {} is for", self.reference(part))));
        no_room.chain(unclear).chain(unknown).collect()
    }

    fn reference(&self, part: usize) -> String {
        self.board.footprints[part].reference().to_owned()
    }

    /// A row of pins goes by its part.
    fn subject(&self, planned: &Planned) -> String {
        let marking = &planned.entries[0].marking;
        match (planned.entries.len(), marking.part()) {
            (2.., Some(part)) => format!("{} pins", self.reference(part)),
            _ => marking.name(self.board),
        }
    }
}
