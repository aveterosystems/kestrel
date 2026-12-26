//! What a project asks of a board beyond the model's `Board`: custom rules, severities, accepted
//! findings and the settings of single pads, vias and footprints.
//!
//! This file reads the project and rule files. `items` reads the board's own tree, `strays` finds in it
//! what is on layers that the board does not have, `component_classes` reads which parts get a class by what
//! they are, `teardrops` what the board setup says of teardrops, and `electrical` what the project asks of its schematic.
//!
//! The keys are those of KiCad's `pcbnew/board_design_settings.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

mod component_classes;
mod electrical;
mod items;
mod strays;
mod teardrops;

pub use electrical::load_erc_settings;
pub(crate) use items::footprint as footprint_details;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use ecad_model::{
    DesignSettings, Exclusion, MicroViaClass, MoreLimits, Nm, Point, ProfileLayer, Severity, TuningProfile,
};
use serde_json::Value;

use crate::format::clamp_mm;
use crate::{Error, LoadedBoard};

/// Reads the settings that go with a board, which has to be loaded already. Files that do not exist
/// give the usual settings.
pub fn load_settings(board: &Path, loaded: &LoadedBoard) -> Result<DesignSettings, Error> {
    let project = read_if_there(&board.with_extension("kicad_pro"))?;
    // `load_board` has already reported a project file that is not JSON, and goes on without it.
    let project: Value = project
        .and_then(|p| serde_json::from_slice(&p).ok())
        .unwrap_or_default();
    let rules = read_if_there(&board.with_extension("kicad_dru"))?;
    let mut settings = from_project(&project);
    settings.custom_rules = rules.map(|r| String::from_utf8_lossy(&r).into());
    items::read(loaded, &mut settings, &accepted(&project));
    settings.strays = strays::find(&loaded.tree, &loaded.board);
    Ok(settings)
}

fn read_if_there(path: &Path) -> Result<Option<Vec<u8>>, Error> {
    match std::fs::read(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::file(path, e)),
    }
}

fn from_project(json: &Value) -> DesignSettings {
    let design = &json["board"]["design_settings"];
    DesignSettings {
        severities: severities(&design["rule_severities"]),
        limits: limits(&design["rules"]),
        micro_vias: micro_vias(&json["net_settings"]["classes"]),
        fillets_go_outside: design["zones_allow_external_fillets"].as_bool().unwrap_or(false),
        class_rules: component_classes::class_rules(&json["component_class_settings"]),
        tuning_profiles: tuning_profiles(json),
        teardrops: teardrops::teardrop_setup(design),
        ..Default::default()
    }
}

fn severities(json: &Value) -> HashMap<Arc<str>, Severity> {
    let severity = |name: &Value| match name.as_str()? {
        "error" => Some(Severity::Error),
        "warning" => Some(Severity::Warning),
        "ignore" => Some(Severity::Ignore),
        _ => None,
    };
    let all = json.as_object().into_iter().flatten();
    all.filter_map(|(kind, name)| Some((kind.as_str().into(), severity(name)?)))
        .collect()
}

fn limits(rules: &Value) -> MoreLimits {
    let length = |key: &str| rules[key].as_f64().map(clamp_mm);
    MoreLimits {
        connection_width: length("min_connection"),
        micro_via_size: length("min_microvia_diameter"),
        micro_via_drill: length("min_microvia_drill"),
        silk_clearance: length("min_silk_clearance"),
        text_height: length("min_text_height"),
        text_thickness: length("min_text_thickness"),
        mask_to_copper: length("solder_mask_to_copper_clearance"),
        spokes: rules["min_resolved_spokes"].as_i64(),
        count_via_height: rules["use_height_for_length_calcs"].as_bool(),
    }
}

fn micro_vias(classes: &Value) -> HashMap<Arc<str>, MicroViaClass> {
    let class = |c: &Value| {
        let length = |key: &str| c[key].as_f64().map(clamp_mm);
        let sizes = MicroViaClass {
            size: length("microvia_diameter"),
            drill: length("microvia_drill"),
        };
        Some((c["name"].as_str()?.into(), sizes))
    };
    classes.as_array().into_iter().flatten().filter_map(class).collect()
}

/// The profiles that net classes name. KiCad does not look at the one of the default class.
fn tuning_profiles(json: &Value) -> Vec<TuningProfile> {
    let profiles = json["tuning_profiles"]["tuning_profiles_impedance_geometric"].as_array();
    let named = |name: &str| {
        profiles?
            .iter()
            .find(|profile| profile["profile_name"].as_str() == Some(name))
    };
    let of_class = |class: &Value| {
        let name = class["tuning_profile"].as_str().filter(|name| !name.is_empty())?;
        let class = class["name"].as_str().filter(|class| *class != "Default")?;
        let layers = named(name).and_then(|profile| profile["layer_entries"].as_array());
        let is_wide = |layer: &Value| layer["width"].as_f64().is_some_and(|width| width > 0.0);
        let in_time = named(name).is_some_and(|profile| profile["enable_time_domain_tuning"].as_bool() == Some(true));
        let layer = |layer: &Value| {
            let nanometres = |key: &str| layer[key].as_i64().unwrap_or(0).max(0);
            Some(ProfileLayer {
                name: layer["signal_layer"].as_str()?.into(),
                width: nanometres("width"),
                gap: nanometres("diff_pair_gap"),
                delay: if in_time { nanometres("delay") } else { 0 },
            })
        };
        let via_delay = named(name).and_then(|profile| profile["via_prop_delay"].as_i64());
        Some(TuningProfile {
            class: class.into(),
            name: name.into(),
            is_known: named(name).is_some(),
            has_widths: layers.is_some_and(|layers| layers.iter().any(is_wide)),
            layers: layers.into_iter().flatten().filter_map(layer).collect(),
            via_delay: via_delay.filter(|_| in_time).unwrap_or(0),
        })
    };
    let classes = json["net_settings"]["classes"].as_array();
    classes.into_iter().flatten().filter_map(of_class).collect()
}

/// An accepted finding as the project has it, with the uuids of its items.
struct Accepted {
    kind: Arc<str>,
    at: Point,
    items: Vec<String>,
    comment: Arc<str>,
}

impl Accepted {
    /// `kind|x|y|uuid|uuid`. A finding about one item has a uuid of zeros in second place.
    fn new(text: &str, comment: &str) -> Option<Self> {
        let mut parts = text.split('|');
        let kind = parts.next()?.into();
        let mut coordinate = || parts.next()?.parse::<Nm>().ok();
        let at = Point::new(coordinate()?, coordinate()?);
        let is_item = |uuid: &&str| uuid.contains(|c| !matches!(c, '0' | '-'));
        Some(Self {
            kind,
            at,
            items: parts.take(2).filter(is_item).map(str::to_owned).collect(),
            comment: comment.into(),
        })
    }

    fn found(&self, by_uuid: &HashMap<String, u32>) -> Exclusion {
        Exclusion {
            kind: self.kind.clone(),
            at: self.at,
            items: self.items.iter().map(|uuid| by_uuid.get(uuid).copied()).collect(),
            comment: self.comment.clone(),
        }
    }
}

fn accepted(json: &Value) -> Vec<Accepted> {
    let list = json["board"]["design_settings"]["drc_exclusions"].as_array();
    let entry = |e: &Value| {
        let text = e.as_str().or_else(|| e[0].as_str())?;
        Accepted::new(text, e[1].as_str().unwrap_or(""))
    };
    list.into_iter().flatten().filter_map(entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepted_findings_are_read_with_and_without_a_comment() {
        let json = serde_json::json!({"board": {"design_settings": {"drc_exclusions": [
            "clearance|100|-200|aa-1|bb-2",
            ["annular_width|5|6|cc-3|00000000-0000-0000-0000-000000000000", "as agreed"],
            "broken|x|y"
        ]}}});
        let found = accepted(&json);
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].at, found[0].items.len()), (Point::new(100, -200), 2));
        assert_eq!(
            (found[1].items.as_slice(), &*found[1].comment),
            (&["cc-3".to_owned()][..], "as agreed")
        );
    }

    #[test]
    fn classes_say_which_tuning_profile_they_want() {
        let json = serde_json::json!({
            "net_settings": {"classes": [{"name": "Default", "tuning_profile": "gone"}, {"name": "A", "tuning_profile": ""},
                {"name": "B", "tuning_profile": "thin"}, {"name": "C", "tuning_profile": "gone"}]},
            "tuning_profiles": {"tuning_profiles_impedance_geometric": [
                {"profile_name": "thin", "layer_entries": [{"width": 0}, {"width": 150000}]}]}
        });
        let found = from_project(&json).tuning_profiles;
        let told = found.iter().map(|p| (&*p.class, &*p.name, p.is_known, p.has_widths));
        assert_eq!(
            told.collect::<Vec<_>>(),
            [("B", "thin", true, true), ("C", "gone", false, false)]
        );
    }

    #[test]
    fn profiles_that_tune_in_time_give_their_delays() {
        let json = serde_json::json!({
            "net_settings": {"classes": [{"name": "A", "tuning_profile": "fast"}, {"name": "B", "tuning_profile": "slow"}]},
            "tuning_profiles": {"tuning_profiles_impedance_geometric": [
                {"profile_name": "fast", "enable_time_domain_tuning": true, "via_prop_delay": 7,
                    "layer_entries": [{"signal_layer": "F.Cu", "delay": 6000000}, {"signal_layer": "B.Cu", "delay": 0}]},
                {"profile_name": "slow", "layer_entries": [{"signal_layer": "F.Cu", "delay": 5}]}]}
        });
        let found = from_project(&json).tuning_profiles;
        let delays = |n: usize| found[n].layers.iter().map(|l| (&*l.name, l.delay)).collect::<Vec<_>>();
        assert_eq!(delays(0), [("F.Cu", 6_000_000), ("B.Cu", 0)]);
        assert_eq!(found[0].via_delay, 7);
        assert_eq!(delays(1), [("F.Cu", 0)]);
    }

    #[test]
    fn severities_and_limits_are_read() {
        let json = serde_json::json!({"board": {"design_settings": {
            "rule_severities": {"clearance": "ignore", "silk_overlap": "warning", "new_kind": "loud"},
            "rules": {"min_connection": 0.1, "min_resolved_spokes": 3}
        }}});
        let settings = from_project(&json);
        assert_eq!(settings.severities.get("clearance"), Some(&Severity::Ignore));
        assert_eq!(settings.severities.get("silk_overlap"), Some(&Severity::Warning));
        assert_eq!(settings.severities.get("new_kind"), None);
        assert_eq!(settings.limits.connection_width, Some(100_000));
        assert_eq!((settings.limits.spokes, settings.limits.text_height), (Some(3), None));
    }
}
