//! What the things of accepted findings are called in the file that a board is written to.

use std::collections::HashSet;

use ecad_model::*;

use super::groups::name;
use super::template::numbers;
use super::uuid::{Uuids, uuid_text};
use crate::board::read_footprint;
use crate::settings::exclusion_text;
use crate::{Error, LoadedBoard, Tree};

/// Says of every exclusion of the board how the project file has it, by the uuids in `made`, which is the file that
/// [`write_board`](super::write_board) gives for `edited`. One about something that has no name there is left out.
/// `None` when the board says nothing of its checks.
pub fn name_exclusions(loaded: &LoadedBoard, edited: &Board, made: &Tree) -> Result<Option<CheckSettings>, Error> {
    let Some(settings) = edited.check_settings.as_deref() else {
        return Ok(None);
    };
    if settings.exclusions.iter().all(|e| e.written.is_some()) {
        return Ok(Some(settings.clone()));
    }
    // Read anew, as the tree knows what was added only as text.
    let made = &Tree::parse(made.to_bytes().into_owned())?;
    let written = Written {
        loaded,
        edited,
        made,
        names: made.root().args().filter_map(name).collect(),
    };
    let named = settings.exclusions.iter().filter_map(|exclusion| {
        let mut exclusion = exclusion.clone();
        if exclusion.written.is_none() {
            let uuids: Option<Vec<String>> = exclusion.items.iter().map(|&item| written.uuid(item)).collect();
            exclusion.written = Some(exclusion_text(&exclusion, &uuids?, edited).into());
        }
        Some(exclusion)
    });
    Ok(Some(CheckSettings {
        severities: settings.severities.clone(),
        exclusions: named.collect(),
    }))
}

impl LoadedBoard {
    /// Whether something on a board from this file has a uuid there, or gets one when it is written. Pads have none in
    /// files from before KiCad 6, and then the project file can't say what an accepted finding is about.
    pub fn has_uuid(&self, item: Whose) -> bool {
        let read = |src: &u32| *src < MADE;
        match (item.src.filter(read), item.part) {
            (Some(src), part) if part.as_ref().is_none_or(read) => self.tree.node(src).and_then(name).is_some(),
            _ => true,
        }
    }
}

struct Written<'a> {
    loaded: &'a LoadedBoard,
    edited: &'a Board,
    made: &'a Tree,
    /// Those of everything that stands on the board by itself.
    names: HashSet<String>,
}

impl Written<'_> {
    fn uuid(&self, item: Whose) -> Option<String> {
        let Some(part) = item.part else {
            return self.on_board(item.src?);
        };
        let own = self.on_board(part)?;
        let part = self.edited.footprints.iter().find(|f| f.src == Some(part))?;
        let is_part = |node: &crate::Node| matches!(node.head(), b"footprint" | b"module");
        let mut parts = self.made.root().args().filter(is_part);
        let node = parts.find(|node| name(*node).as_ref() == Some(&own))?;
        // What is in a part never changes places, so what is written has everything where the board does.
        let written = read_footprint(node, self.made.version(), &self.edited.layers)?;
        let (own, written) = (numbers(part), numbers(&written));
        let place = own.iter().position(|src| src.is_some() && *src == item.src)?;
        let node = written.get(place).copied().filter(|_| own.len() == written.len())??;
        name(self.made.node(node)?)
    }

    fn on_board(&self, src: u32) -> Option<String> {
        let area = self.edited.zones.iter().find(|zone| zone.src == Some(src));
        let given = || Uuids::of(&self.loaded.tree).make(src, 0);
        let own = match src < MADE {
            true => self.loaded.tree.node(src).and_then(name),
            false => area.map(|zone| uuid_text(zone.uuid)),
        };
        Some(own.unwrap_or_else(given)).filter(|name| self.names.contains(name))
    }
}
