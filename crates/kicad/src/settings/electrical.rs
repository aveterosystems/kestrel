//! The part of a project file that the electrical checks go by.
//!
//! The keys are those of KiCad's `eeschema/erc/erc_settings.cpp` and `eeschema/schematic_settings.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::path::Path;

use ecad_model::{ErcExclusion, ErcSettings, Nm, PinMatrix, Point, Severity};
use serde_json::Value;

use super::{read_if_there, severities, variables};
use crate::Error;

/// A thousandth of an inch.
const MIL: f64 = 25_400.0;

/// KiCad keeps places on a sheet in steps of this.
const STEP: Nm = 100;

/// Reads what the project of a schematic asks of it. A project file that does not exist, or is not
/// JSON, gives the usual settings: `load_schematic` reports the latter.
pub fn load_erc_settings(schematic: &Path) -> Result<ErcSettings, Error> {
    let project = read_if_there(&schematic.with_extension("kicad_pro"))?;
    let project = project.and_then(|p| serde_json::from_slice(&p).ok());
    Ok(from_project(&project.unwrap_or_default()))
}

fn from_project(json: &Value) -> ErcSettings {
    let usual = ErcSettings::default();
    let erc = &json["erc"];
    let grid = json["schematic"]["connection_grid_size"].as_f64();
    let grid = grid.filter(|g| (0.1..=10_000.0).contains(g));
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let class = |c: &Value| Some(c["name"].as_str()?.into());
    ErcSettings {
        severities: severities(&erc["rule_severities"]),
        exclusions: list(&erc["erc_exclusions"]).iter().filter_map(exclusion).collect(),
        pins: matrix(&erc["pin_map"]).map(Box::new),
        grid: grid.map_or(usual.grid, |g| (g * MIL).round() as Nm),
        variables: variables(&json["text_variables"]),
        net_classes: list(&json["net_settings"]["classes"])
            .iter()
            .filter_map(class)
            .collect(),
    }
}

/// `kind|x|y|item|item|sheet|sheet of the first|sheet of the second`, alone or with a comment.
fn exclusion(entry: &Value) -> Option<ErcExclusion> {
    let text = entry.as_str().or_else(|| entry[0].as_str())?;
    let parts: Vec<&str> = text.split('|').collect();
    let coordinate = |n: usize| parts.get(n)?.parse::<Nm>().ok()?.checked_mul(STEP);
    // The text of a finding about a variable stands before the paths, and may hold bars itself.
    let sheet = parts.len().checked_sub(3).filter(|&n| n >= 5).map_or("", |n| parts[n]);
    Some(ErcExclusion {
        kind: parts[0].into(),
        at: Point::new(coordinate(1)?, coordinate(2)?),
        sheet: sheet.into(),
        comment: entry[1].as_str().unwrap_or("").into(),
    })
}

fn matrix(rows: &Value) -> Option<PinMatrix> {
    let severity = |n: &Value| match n.as_i64()? {
        0 => Some(Severity::Ignore),
        1 => Some(Severity::Warning),
        2 => Some(Severity::Error),
        _ => None,
    };
    let row = |r: &Value| -> Option<[Severity; 12]> {
        let row: Option<Vec<Severity>> = r.as_array()?.iter().map(severity).collect();
        row?.try_into().ok()
    };
    let rows: Option<Vec<_>> = rows.as_array()?.iter().map(row).collect();
    rows?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_says_how_strict_it_is() {
        let row = "[0,1,2,0,0,0,0,0,0,0,0,2]";
        let rows = [row; 12].join(",");
        let json = format!(
            r#"{{
                "erc": {{
                    "erc_exclusions": [
                        ["pin_not_connected|1333500|-10|u1|u2|/top/one|/top/one|", "fine"],
                        "generic-warning|1|2|u1|a|b|/top||", "broken|x"
                    ],
                    "pin_map": [{rows}],
                    "rule_severities": {{"label_dangling": "warning", "wire_dangling": "ignore"}}
                }},
                "net_settings": {{"classes": [{{"name": "Default"}}, {{"name": "Fast"}}]}},
                "schematic": {{"connection_grid_size": 25.0}},
                "text_variables": {{"BOARD": "One"}}
            }}"#
        );
        let s = from_project(&serde_json::from_str(&json).unwrap());
        assert_eq!(s.severities["label_dangling"], Severity::Warning);
        assert_eq!(
            s.pins.as_ref().unwrap()[3][..3],
            [Severity::Ignore, Severity::Warning, Severity::Error]
        );
        assert_eq!(
            (s.grid, s.net_classes.len(), &*s.variables["BOARD"]),
            (635_000, 2, "One")
        );
        assert_eq!(s.exclusions.len(), 2);
        let first = &s.exclusions[0];
        assert_eq!(
            (first.at, &*first.sheet, &*first.comment),
            (Point::new(133_350_000, -1000), "/top/one", "fine")
        );
        assert_eq!(&*s.exclusions[1].sheet, "/top");
    }

    #[test]
    fn a_damaged_project_gives_the_usual_settings() {
        let json =
            r#"{"erc": {"pin_map": [[0, 1], 7], "erc_exclusions": 3}, "schematic": {"connection_grid_size": 0}}"#;
        let s = from_project(&serde_json::from_str(json).unwrap());
        assert!(s.pins.is_none() && s.exclusions.is_empty());
        assert_eq!(s.grid, 1_270_000);
    }
}
