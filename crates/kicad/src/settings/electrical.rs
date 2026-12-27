//! The part of a project file that the electrical checks go by.
//!
//! The keys are those of KiCad's `eeschema/erc/erc_settings.cpp` and `eeschema/schematic_settings.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::path::Path;

use ecad_model::{ErcSettings, Nm, PinMatrix, Severity};
use serde_json::Value;

use super::read_if_there;
use crate::Error;

/// A thousandth of an inch.
const MIL: f64 = 25_400.0;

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
        pins: matrix(&erc["pin_map"]).map(Box::new),
        grid: grid.map_or(usual.grid, |g| (g * MIL).round() as Nm),
        net_classes: list(&json["net_settings"]["classes"])
            .iter()
            .filter_map(class)
            .collect(),
    }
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
                    "pin_map": [{rows}]
                }},
                "net_settings": {{"classes": [{{"name": "Default"}}, {{"name": "Fast"}}]}},
                "schematic": {{"connection_grid_size": 25.0}}
            }}"#
        );
        let s = from_project(&serde_json::from_str(&json).unwrap());
        assert_eq!(
            s.pins.as_ref().unwrap()[3][..3],
            [Severity::Ignore, Severity::Warning, Severity::Error]
        );
        assert_eq!((s.grid, s.net_classes.len()), (635_000, 2));
    }

    #[test]
    fn a_damaged_project_gives_the_usual_settings() {
        let json = r#"{"erc": {"pin_map": [[0, 1], 7]}, "schematic": {"connection_grid_size": 0}}"#;
        let s = from_project(&serde_json::from_str(json).unwrap());
        assert!(s.pins.is_none());
        assert_eq!(s.grid, 1_270_000);
    }
}
