//! The findings that a project accepts, as its file has them, and writing them and the severities back.
//!
//! The words and their order are ported from KiCad's `pcbnew/pcb_marker.cpp` and its names of layers from
//! `common/layer_id.cpp`. Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;

use ecad_model::{Board, CheckSettings, Exclusion, LayerId, Nm, Point, Severity, Whose};
use serde_json::{Value, json};

use crate::json_text::Step::Key;
use crate::json_text::{JsonText, Step};
use crate::project::open_project;
use crate::write::{name_exclusions, project_settings, write_board};
use crate::{Error, LoadedBoard};

/// Stands where a finding is about one thing only.
pub(crate) const NOBODY: &str = "00000000-0000-0000-0000-000000000000";
/// What KiCad calls the place of a missing connection, `MARKER_RATSNEST`.
const RATSNEST: u32 = 4;

/// What the checks are of, and so where the project file has their settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChecksOf {
    Board,
    Schematic,
}

impl ChecksOf {
    fn severities(self) -> &'static [Step<'static>] {
        match self {
            Self::Board => &[Key("board"), Key("design_settings"), Key("rule_severities")],
            Self::Schematic => &[Key("erc"), Key("rule_severities")],
        }
    }

    fn exclusions(self) -> &'static [Step<'static>] {
        match self {
            Self::Board => &[Key("board"), Key("design_settings"), Key("drc_exclusions")],
            Self::Schematic => &[Key("erc"), Key("erc_exclusions")],
        }
    }
}

/// An accepted finding as the project has it, with the uuids of its items.
pub(super) struct Accepted {
    written: Arc<str>,
    kind: Arc<str>,
    at: Point,
    pub items: Vec<String>,
    comment: Arc<str>,
}

impl Accepted {
    /// `kind|x|y|uuid|uuid`, and other things as well for some kinds. A finding about one item has a uuid of zeros in
    /// second place.
    fn new(text: &str, comment: &str) -> Option<Self> {
        let parts: Vec<&str> = text.split('|').collect();
        let coordinate = |n: usize| parts.get(n)?.parse::<Nm>().ok();
        let uuids = match parts[0] {
            "copper_sliver" | "generic_warning" | "generic_error" => 3..4,
            "unconnected_items" if parts.len() > 6 => 5..7,
            _ => 3..5,
        };
        let is_item = |uuid: &&&str| uuid.contains(|c| !matches!(c, '0' | '-'));
        let items = parts.iter().enumerate().filter(|(n, _)| uuids.contains(n));
        Some(Self {
            written: text.into(),
            kind: parts[0].into(),
            at: Point::new(coordinate(1)?, coordinate(2)?),
            items: items
                .map(|(_, uuid)| uuid)
                .filter(is_item)
                .map(|u| (*u).to_owned())
                .collect(),
            comment: comment.into(),
        })
    }

    pub fn found(&self, by_uuid: &HashMap<String, Whose>) -> Exclusion {
        let item = |uuid: &String| by_uuid.get(uuid).copied().unwrap_or_default();
        Exclusion {
            kind: self.kind.clone(),
            at: self.at,
            layer: None,
            items: self.items.iter().map(item).collect(),
            told: "".into(),
            comment: self.comment.clone(),
            written: Some(self.written.clone()),
        }
    }
}

pub(super) fn accepted(json: &Value) -> Vec<Accepted> {
    let list = json["board"]["design_settings"]["drc_exclusions"].as_array();
    let entry = |e: &Value| Accepted::new(text_of(e)?, e[1].as_str().unwrap_or(""));
    list.into_iter().flatten().filter_map(entry).collect()
}

/// An entry is a text alone, or with a comment.
pub(super) fn text_of(entry: &Value) -> Option<&str> {
    entry.as_str().or_else(|| entry[0].as_str())
}

impl LoadedBoard {
    /// What a project file says of the checks of this board. One that cannot be read says nothing.
    pub fn check_settings_in(&self, project: &Path) -> CheckSettings {
        let text = std::fs::read(project).unwrap_or_default();
        let json: Value = serde_json::from_slice(&text).unwrap_or_default();
        CheckSettings {
            severities: super::severities(&json["board"]["design_settings"]["rule_severities"]),
            exclusions: super::items::find_accepted(self.tree.root(), &accepted(&json)),
        }
    }

    /// What a board that belongs to the file `old` says of its checks, for the numbers that things have in this one.
    pub fn check_settings_from(&self, old: &Self, board: &Board) -> Result<Option<Arc<CheckSettings>>, Error> {
        let Some(settings) = board.check_settings.as_deref() else {
            return Ok(None);
        };
        let named = match settings.exclusions.iter().all(|e| e.written.is_some()) {
            true => None,
            // Writing a large board takes a while.
            false => name_exclusions(old, board, &write_board(old, board)?)?,
        };
        Ok(Some(Arc::new(self.renumbered(named.as_ref().unwrap_or(settings)))))
    }

    fn renumbered(&self, settings: &CheckSettings) -> CheckSettings {
        let named = settings.exclusions.iter();
        let named: Vec<Accepted> = named
            .filter_map(|e| Accepted::new(e.written.as_ref()?, &e.comment))
            .collect();
        CheckSettings {
            severities: settings.severities.clone(),
            exclusions: super::items::find_accepted(self.tree.root(), &named),
        }
    }
}

/// How the project file says an exclusion about things with these uuids.
pub(crate) fn exclusion_text(exclusion: &Exclusion, uuids: &[String], board: &Board) -> String {
    let uuid = |n: usize| uuids.get(n).map_or(NOBODY, |uuid| uuid);
    let (first, second) = (uuid(0), uuid(1));
    let layer = |id: Option<LayerId>| {
        let layer = id.and_then(|id| board.layers.get(id.0 as usize));
        layer.map_or("F.Cu", |layer| shown_name(&layer.name)).to_owned()
    };
    let layer = layer(exclusion.layer);
    let rest = match &*exclusion.kind {
        "copper_sliver" | "generic_warning" | "generic_error" => format!("{first}|{layer}"),
        "unconnected_items" => format!("{layer}|{RATSNEST}|{first}|{second}"),
        "starved_thermal" => format!("{first}|{second}|{layer}"),
        _ => format!("{first}|{second}"),
    };
    format!("{}|{}|{}|{rest}", exclusion.kind, exclusion.at.x, exclusion.at.y)
}

/// What KiCad shows a layer as, where that is not its fixed name.
fn shown_name(name: &str) -> &str {
    match name {
        "F.SilkS" => "F.Silkscreen",
        "B.SilkS" => "B.Silkscreen",
        "F.Adhes" => "F.Adhesive",
        "B.Adhes" => "B.Adhesive",
        "F.CrtYd" => "F.Courtyard",
        "B.CrtYd" => "B.Courtyard",
        "Dwgs.User" => "User.Drawings",
        "Cmts.User" => "User.Comments",
        "Eco1.User" => "User.Eco1",
        "Eco2.User" => "User.Eco2",
        other => other,
    }
}

/// The text of a project file that says of its checks what `new` does. `old` is what the file says now, and all else in
/// it stays. `text` is what it is to hold already, if that is not what is on disk. `None` when nothing is different.
pub fn check_settings_text(
    path: &Path,
    of: ChecksOf,
    text: Option<String>,
    old: &CheckSettings,
    new: &CheckSettings,
) -> Result<Option<String>, Error> {
    if old == new {
        return Ok(None);
    }
    let whole = |text: String| JsonText::new(text).map_err(|e| Error::file(path, e.into()));
    let mut file = match text {
        Some(text) => whole(text)?,
        None => match open_project(path)? {
            Some(file) => file,
            None => whole(project_settings(
                &path.file_stem().unwrap_or_default().to_string_lossy(),
            ))?,
        },
    };
    severities(&mut file, of, old, new);
    if old.exclusions != new.exclusions {
        exclusions(&mut file, of, old, new);
    }
    Ok(Some(file.into_text()))
}

fn severities(file: &mut JsonText, of: ChecksOf, old: &CheckSettings, new: &CheckSettings) {
    let kinds: BTreeSet<&Arc<str>> = old.severities.keys().chain(new.severities.keys()).collect();
    for kind in kinds {
        let (was, is) = (old.severities.get(kind), new.severities.get(kind));
        let path = [of.severities(), &[Key(kind)]].concat();
        match is {
            _ if was == is => {}
            Some(severity) => file.set(&path, &word_of(*severity).into()),
            None => file.remove(&path),
        }
    }
}

fn word_of(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Ignore | Severity::Excluded => "ignore",
    }
}

/// What the file has and nobody here can read stays in it.
fn exclusions(file: &mut JsonText, of: ChecksOf, old: &CheckSettings, new: &CheckSettings) {
    let comments: HashMap<&str, &str> = new
        .exclusions
        .iter()
        .filter_map(|e| Some((&**e.written.as_ref()?, &*e.comment)))
        .collect();
    let whole: Value = serde_json::from_str(file.as_text()).unwrap_or_default();
    let there = of.exclusions().iter().fold(&whole, |json, step| match step {
        Key(key) => &json[key],
        _ => &Value::Null,
    });
    let mut list = there.as_array().cloned().unwrap_or_default();
    let is_gone = |text: &str| {
        let was = old.exclusions.iter().any(|e| e.written.as_deref() == Some(text));
        was && !comments.contains_key(text)
    };
    list.retain(|entry| !text_of(entry).is_some_and(is_gone));
    for entry in &mut list {
        let comment = text_of(entry).and_then(|text| Some((text.to_owned(), *comments.get(text)?)));
        if let Some((text, comment)) = comment.filter(|(_, now)| *now != entry[1].as_str().unwrap_or("")) {
            *entry = json!([text, comment]);
        }
    }
    let there: BTreeSet<String> = list.iter().filter_map(text_of).map(str::to_owned).collect();
    let texts = new.exclusions.iter().filter_map(|e| e.written.as_deref());
    let mut added: Vec<&str> = texts.filter(|text| !there.contains(*text)).collect();
    added.sort_unstable();
    added.dedup();
    list.extend(added.iter().map(|text| json!([text, comments[text]])));
    file.set(of.exclusions(), &Value::Array(list));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepted_findings_are_read_with_and_without_a_comment() {
        let json = json!({"board": {"design_settings": {"drc_exclusions": [
            "clearance|100|-200|aa-1|bb-2",
            ["annular_width|5|6|cc-3|00000000-0000-0000-0000-000000000000", "as agreed"],
            "unconnected_items|1|2|F.Cu|4|dd-4|ee-5",
            "unconnected_items|1|2|dd-4|ee-5",
            "copper_sliver|1|2|ff-6|B.Cu",
            "broken|x|y"
        ]}}});
        let found = accepted(&json);
        let items: Vec<String> = found.iter().map(|a| a.items.join(" ")).collect();
        assert_eq!(items, ["aa-1 bb-2", "cc-3", "dd-4 ee-5", "dd-4 ee-5", "ff-6"]);
        assert_eq!((found[0].at, &*found[1].comment), (Point::new(100, -200), "as agreed"));
    }

    #[test]
    fn only_what_is_different_is_written() {
        let text = r#"{
  "board": {
    "design_settings": {
      "drc_exclusions": [
        "clearance|1|2|aa|bb",
        ["silk_overlap|3|4|cc|dd", "logo"],
        7
      ],
      "rule_severities": {
        "clearance": "error",
        "text_height": "ignore"
      }
    }
  },
  "kept": [1,   2]
}
"#;
        let json: Value = serde_json::from_str(text).unwrap();
        let names = HashMap::new();
        let old = CheckSettings {
            severities: super::super::severities(&json["board"]["design_settings"]["rule_severities"]),
            exclusions: accepted(&json).iter().map(|a| a.found(&names)).collect(),
        };
        let path = Path::new("none.kicad_pro");
        let write =
            |new: &CheckSettings| check_settings_text(path, ChecksOf::Board, Some(text.into()), &old, new).unwrap();
        assert_eq!(write(&old), None);

        let mut new = old.clone();
        new.exclusions.remove(0);
        new.exclusions[0].comment = "the logo".into();
        new.exclusions.push(Exclusion {
            written: Some("clearance|5|6|ee|ff".into()),
            comment: "fine".into(),
            ..old.exclusions[0].clone()
        });
        new.severities.remove("text_height");
        new.severities.insert("clearance".into(), Severity::Warning);
        let written = write(&new).unwrap();
        assert!(written.contains("\"kept\": [1,   2]"), "{written}");
        let json: Value = serde_json::from_str(&written).unwrap();
        let design = &json["board"]["design_settings"];
        assert_eq!(
            design["drc_exclusions"],
            json!([
                ["silk_overlap|3|4|cc|dd", "the logo"],
                7,
                ["clearance|5|6|ee|ff", "fine"]
            ])
        );
        assert_eq!(design["rule_severities"], json!({"clearance": "warning"}));
    }
}
