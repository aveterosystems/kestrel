//! What a project accepts of its schematic, and how bad each kind of finding there is.
//!
//! The words and their order are ported from KiCad's `eeschema/sch_marker.cpp` and `eeschema/erc/erc_settings.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use ecad_model::{CheckSettings, Exclusion, Nm, PinDef, Point, Sheet, Symbol, Whose};
use serde_json::Value;

use super::accepted::{NOBODY, text_of};
use crate::values::first_text;
use crate::{LoadedSchematic, Node};

/// KiCad keeps places on a sheet in steps of this.
const STEP: Nm = 100;

impl LoadedSchematic {
    /// What a project file says of the checks of this schematic. One that cannot be read says nothing.
    pub fn check_settings_in(&self, project: &Path) -> CheckSettings {
        let text = std::fs::read(project).unwrap_or_default();
        let json: Value = serde_json::from_slice(&text).unwrap_or_default();
        self.check_settings_of(&json)
    }

    fn check_settings_of(&self, project: &Value) -> CheckSettings {
        let erc = &project["erc"];
        let list = erc["erc_exclusions"].as_array().into_iter().flatten();
        let accepted: Vec<(Exclusion, Vec<String>)> = list.filter_map(accepted).collect();
        let places = self.find(
            accepted
                .iter()
                .flat_map(|(_, uuids)| uuids)
                .map(String::as_str)
                .collect(),
        );
        let place = |uuid: &String| places.get(uuid).copied().unwrap_or_default();
        CheckSettings {
            severities: super::severities(&erc["rule_severities"]),
            exclusions: accepted
                .into_iter()
                .map(|(exclusion, uuids)| Exclusion {
                    items: uuids.iter().map(place).collect(),
                    ..exclusion
                })
                .collect(),
        }
    }

    /// Where the items with these uuids are. Most projects want none, and then nothing is searched.
    fn find(&self, wanted: HashSet<&str>) -> HashMap<String, Whose> {
        let mut found = HashMap::new();
        if wanted.is_empty() {
            return found;
        }
        for (n, (file, sheet)) in self.files.iter().zip(self.schematic.sheets.iter()).enumerate() {
            let mut keep = |node: Node, part: Option<u32>, src: u32| {
                let uuid = node.get("uuid").map(first_text);
                if let Some(uuid) = uuid.filter(|uuid| wanted.contains(&**uuid)) {
                    let place = Whose {
                        sheet: n as u32,
                        part,
                        src: Some(src),
                    };
                    found.insert(uuid.to_string(), place);
                }
            };
            for item in file.tree.root().args().filter(|node| node.is_list()) {
                keep(item, None, item.id());
                match item.head() {
                    b"sheet" => item.all("pin").for_each(|pin| keep(pin, None, pin.id())),
                    b"symbol" => {
                        let owner = sheet.symbols.iter().find(|symbol| symbol.src == Some(item.id()));
                        let pins = owner.map_or(vec![], |owner| listed_pins(item, sheet, owner));
                        pins.iter().for_each(|&(place, pin)| keep(pin, Some(item.id()), place));
                    }
                    _ => {}
                }
            }
        }
        found
    }
}

/// The pins that a file lists for a symbol, each with its place among those of the drawing.
pub(crate) fn listed_pins<'a>(node: Node<'a>, sheet: &Sheet, symbol: &Symbol) -> Vec<(u32, Node<'a>)> {
    let units = symbol
        .def
        .and_then(|def| sheet.library.get(def))
        .map_or(&[][..], |def| &def.units);
    let pins = units
        .iter()
        .flat_map(|unit| unit.pins.iter().map(move |pin| (unit.body, pin)));
    let drawn = pins
        .enumerate()
        .filter(|(_, (body, _))| [0, symbol.body].contains(body));
    let mut left: Vec<(u32, &PinDef)> = drawn.map(|(place, (_, pin))| (place as u32, pin)).collect();
    // Those with one number are in the order they are drawn in.
    let place = |node: Node<'a>| {
        let number = first_text(node);
        let at = left.iter().position(|(_, pin)| pin.number == number)?;
        Some((left.remove(at).0, node))
    };
    node.all("pin").filter_map(place).collect()
}

/// `kind|x|y|item|item|sheet|sheet of the first|sheet of the second`, alone or with a comment. A finding about a text in
/// something has the text in place of the second item, and that may hold bars itself. Older files have no sheets.
fn accepted(entry: &Value) -> Option<(Exclusion, Vec<String>)> {
    let text = text_of(entry)?;
    let parts: Vec<&str> = text.split('|').collect();
    let coordinate = |n: usize| parts.get(n)?.parse::<Nm>().ok()?.checked_mul(STEP);
    let lengths = |uuid: &str| uuid.split('-').map(str::len).collect::<Vec<_>>();
    let end = if lengths(parts.get(4)?) == lengths(NOBODY) {
        5
    } else {
        4
    };
    let uuids = parts[3..end].iter().filter(|uuid| **uuid != NOBODY);
    let exclusion = Exclusion {
        kind: parts[0].into(),
        at: Point::new(coordinate(1)?, coordinate(2)?),
        layer: None,
        items: vec![],
        told: parts[end..].join("|").into(),
        comment: entry[1].as_str().unwrap_or("").into(),
        written: Some(text.into()),
    };
    Some((exclusion, uuids.map(|uuid| (*uuid).to_owned()).collect()))
}

/// How the project file says an exclusion about things with these uuids.
pub(crate) fn sheet_exclusion_text(exclusion: &Exclusion, uuids: &[String]) -> String {
    let uuid = |n: usize| uuids.get(n).map_or(NOBODY, |uuid| uuid);
    // The text it is about stands before the three sheets.
    let has_text = exclusion.told.matches('|').count() > 2;
    let second = if has_text {
        String::new()
    } else {
        format!("{}|", uuid(1))
    };
    let (kind, at, told) = (&exclusion.kind, exclusion.at, &exclusion.told);
    format!("{kind}|{}|{}|{}|{second}{told}", at.x / STEP, at.y / STEP, uuid(0))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const ONE: &str = "11111111-1111-4111-8111-111111111111";
    const TWO: &str = "22222222-2222-4222-8222-222222222222";

    #[test]
    fn an_accepted_finding_is_read_and_said_in_the_same_words() {
        for (rest, uuids, told) in [
            (format!("{ONE}|{TWO}|/a|/a|/b"), 2, "/a|/a|/b"),
            (format!("{ONE}|{NOBODY}|/a||"), 1, "/a||"),
            (format!("{ONE}|${{A|B}}|/a||"), 1, "${A|B}|/a||"),
        ] {
            let text = format!("pin_to_pin|1333500|-10|{rest}");
            let (exclusion, found) = accepted(&json!([text, "fine"])).unwrap();
            assert_eq!(
                (found.len(), &*exclusion.told, &*exclusion.comment),
                (uuids, told, "fine")
            );
            assert_eq!(exclusion.at, Point::new(133_350_000, -1000));
            assert_eq!(sheet_exclusion_text(&exclusion, &found), text);
        }
    }

    #[test]
    fn what_is_damaged_is_left_out_and_what_is_old_has_no_sheets() {
        let old = format!("wire_dangling|1|2|{ONE}|{NOBODY}");
        assert_eq!(&*accepted(&json!(old)).unwrap().0.told, "");
        for text in ["broken|x", "", "wire_dangling|1|2"] {
            assert!(accepted(&json!(text)).is_none(), "{text}");
        }
        assert!(accepted(&json!(7)).is_none());
    }
}
