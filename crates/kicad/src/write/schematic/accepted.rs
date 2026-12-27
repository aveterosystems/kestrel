//! What the things of accepted findings are called in the files that a schematic is written to.

use std::collections::HashSet;

use ecad_model::*;

use super::super::uuid::Uuids;
use super::blank;
use crate::settings::{listed_pins, sheet_exclusion_text};
use crate::values::first_text;
use crate::{Error, LoadedSchematic, Node, SheetFile, Tree};

/// Says of every exclusion of the schematic how the project file has it, by the uuids in `made`, which are the files
/// that [`write_schematic`](super::write_schematic) gives for `edited`. One about something that has no name there is
/// left out.
pub fn name_sheet_exclusions(
    loaded: &LoadedSchematic,
    edited: &Schematic,
    made: &[SheetFile],
) -> Result<CheckSettings, Error> {
    let settings = &edited.check_settings;
    let is_new = |exclusion: &&Exclusion| exclusion.written.is_none();
    let new: HashSet<u32> = settings
        .exclusions
        .iter()
        .filter(is_new)
        .flat_map(|e| e.items.iter().map(|i| i.sheet))
        .collect();
    let mut files = Vec::new();
    for n in new {
        if let Some(sheet) = edited.sheets.get(n as usize) {
            files.push((n, Written::of(loaded, sheet, made)?));
        }
    }
    let uuid = |item: &Whose| files.iter().find(|(n, _)| *n == item.sheet)?.1.uuid(item);
    let named = settings.exclusions.iter().filter_map(|exclusion| {
        let mut exclusion = exclusion.clone();
        if exclusion.written.is_none() {
            let uuids: Option<Vec<String>> = exclusion.items.iter().map(uuid).collect();
            exclusion.written = Some(sheet_exclusion_text(&exclusion, &uuids?).into());
        }
        Some(exclusion)
    });
    Ok(CheckSettings {
        severities: settings.severities.clone(),
        exclusions: named.collect(),
    })
}

impl LoadedSchematic {
    /// Whether something in a schematic from these files has a uuid there, or gets one when it is written. Files from
    /// before KiCad 6 have none, and then the project file can't say what an accepted finding is about.
    pub fn has_uuid(&self, edited: &Schematic, item: &Whose) -> bool {
        let (Some(src), Some(sheet)) = (item.src, edited.sheets.get(item.sheet as usize)) else {
            return false;
        };
        let whole = item.part.unwrap_or(src);
        let Some(file) = sheet.origin.and_then(|n| self.files.get(n as usize)) else {
            return true;
        };
        if whole >= MADE {
            return true;
        }
        let Some(node) = file.tree.node(whole) else {
            return false;
        };
        let symbol = sheet.symbols.iter().find(|symbol| symbol.src == item.part);
        match symbol.filter(|_| item.part.is_some()) {
            Some(symbol) => {
                let mut pins = listed_pins(node, sheet, symbol).into_iter();
                pins.any(|(place, pin)| place == src && name(pin).is_some())
            }
            None => name(node).is_some(),
        }
    }
}

/// A sheet and the file it is written to.
struct Written<'a> {
    sheet: &'a Sheet,
    /// Its file as it was read, if it is from one.
    before: Option<&'a Tree>,
    uuids: Uuids,
    after: Tree,
}

impl<'a> Written<'a> {
    fn of(loaded: &'a LoadedSchematic, sheet: &'a std::sync::Arc<Sheet>, made: &[SheetFile]) -> Result<Self, Error> {
        let before = sheet
            .origin
            .and_then(|n| loaded.files.get(n as usize))
            .map(|file| &file.tree);
        let path = super::path_of(loaded, sheet)?;
        let after = match made.iter().find(|file| file.path == path) {
            // Read anew, as the tree knows what was added only as text.
            Some(file) => Tree::parse(file.tree.to_bytes().into_owned())?,
            None => before.ok_or(super::UNSAVED)?.clone(),
        };
        let uuids = match before {
            Some(tree) => Uuids::of(tree),
            None => Uuids::of(&blank(sheet, after.version())?),
        };
        Ok(Self {
            sheet,
            before,
            uuids,
            after,
        })
    }

    fn uuid(&self, item: &Whose) -> Option<String> {
        let src = item.src?;
        if let Some(whole) = item.part {
            let node = self.node(&self.own(whole)?)?;
            let symbol = self.sheet.symbols.iter().find(|symbol| symbol.src == Some(whole));
            let pin = match symbol {
                Some(symbol) => {
                    listed_pins(node, self.sheet, symbol)
                        .into_iter()
                        .find(|pin| pin.0 == src)?
                        .1
                }
                None => node.all("pin").nth(src as usize)?,
            };
            return name(pin);
        }
        let own = self.own(src)?;
        // Pins of sheets have a number, and stand in the sheet.
        let is_there = |own: &String| {
            let inside = self.after.root().all("sheet").flat_map(|sheet| sheet.all("pin"));
            self.node(own).is_some() || inside.filter_map(name).any(|name| name == *own)
        };
        Some(own).filter(is_there)
    }

    fn own(&self, src: u32) -> Option<String> {
        let symbol = self.sheet.symbols.iter().find(|symbol| symbol.src == Some(src));
        let child = self.sheet.children.iter().find(|child| child.src == Some(src));
        let known = symbol.map(|s| &s.uuid).or(child.map(|c| &c.uuid));
        match known {
            Some(uuid) => Some(uuid.to_string()),
            None if src < MADE => self.before?.node(src).and_then(name),
            None => Some(self.uuids.make(src, 0)),
        }
    }

    fn node(&self, uuid: &str) -> Option<Node<'_>> {
        let mut all = self.after.root().args().filter(|node| node.is_list());
        all.find(|node| name(*node).is_some_and(|name| name == uuid))
    }
}

fn name(node: Node) -> Option<String> {
    node.get("uuid").map(|uuid| first_text(uuid).to_string())
}
