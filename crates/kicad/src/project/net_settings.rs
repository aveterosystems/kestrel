//! What a project file says about nets, read.
//!
//! The words are those of KiCad's `common/project/net_settings.cpp`.
//! Copyright (C) 2020 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::path::Path;
use std::sync::Arc;

use ecad_model::{ClassPattern, ClassSettings, NetClass, NetSettings};
use serde_json::Value;

use super::{Project, length, list, words};
use crate::colours::colour_of_text;
use crate::values::new_overbars;

/// The version since which nets are given to classes by patterns.
pub(super) const PATTERNS: i64 = 3;
/// The version since which classes have priorities, and a net may be given to several.
pub(super) const PRIORITIES: i64 = 4;
/// The newest version that is known.
pub(super) const NEWEST: i64 = 5;

/// Reads what a project file says about nets, for a schematic whose board is not there. There is only the default class
/// if there is no such file or it cannot be read, which [`load_schematic`](crate::load_schematic) notes.
pub fn read_net_settings(path: &Path) -> NetSettings {
    let project = Project::read(path);
    project.ok().flatten().unwrap_or_default().nets
}

/// Which version of KiCad's `net_settings` a file has. A file without any is taken to be the newest that is known.
pub(super) fn version_of(json: &Value) -> i64 {
    json["meta"]["version"].as_i64().unwrap_or(NEWEST)
}

/// Reads the `net_settings` of a project file.
pub(super) fn read(json: &Value) -> NetSettings {
    let mut nets = NetSettings::default();
    let version = version_of(json);
    for (n, entry) in list(json, "classes").iter().enumerate() {
        let Some(name) = entry.get("name").and_then(Value::as_str) else {
            continue;
        };
        let class = class_from(entry, name, n, version);
        match nets.classes.iter_mut().find(|known| *known.values.name == *name) {
            Some(known) => *known = ClassSettings { id: known.id, ..class },
            None => nets.classes.push(class),
        }
    }
    nets.patterns = if version < PATTERNS {
        members_in_classes(json, version)
    } else {
        let word = |entry: &Value, key: &str| entry[key].as_str().map(Arc::from);
        let given = |entry| {
            Some(ClassPattern {
                pattern: word(entry, "pattern")?,
                class: word(entry, "netclass")?,
            })
        };
        list(json, "netclass_patterns").iter().filter_map(given).collect()
    };
    for (net, classes) in json["netclass_assignments"].as_object().into_iter().flatten() {
        nets.assigned.insert(net.as_str().into(), words(classes));
    }
    for (net, colour) in json["net_colors"].as_object().into_iter().flatten() {
        if let Some(colour) = colour_in(colour) {
            nets.colours.insert(Arc::from(net.as_str()), colour);
        }
    }
    nets
}

/// Until there were patterns, each class listed its nets. KiCad reads nothing else in such a file.
fn members_in_classes(json: &Value, version: i64) -> Vec<ClassPattern> {
    let mut all = Vec::new();
    for entry in list(json, "classes") {
        let Some(class) = entry.get("name").and_then(Value::as_str) else {
            continue;
        };
        all.extend(words(&entry["nets"]).into_iter().map(|net| ClassPattern {
            pattern: if version < 1 { new_overbars(&net).into() } else { net },
            class: class.into(),
        }));
    }
    all
}

/// `n` is where the class stands in the file, which was its priority before it had a number for that.
fn class_from(entry: &Value, name: &str, n: usize, version: i64) -> ClassSettings {
    let priority = entry.get("priority").and_then(Value::as_i64);
    ClassSettings {
        // The default class has the first number, wherever it stands.
        id: n as u32 + 1,
        values: NetClass {
            name: name.into(),
            clearance: length(entry, "clearance"),
            track_width: length(entry, "track_width"),
            via_size: length(entry, "via_diameter"),
            via_drill: length(entry, "via_drill"),
            pair_width: length(entry, "diff_pair_width"),
            pair_gap: length(entry, "diff_pair_gap"),
        },
        priority: priority.filter(|_| version >= PRIORITIES).unwrap_or(n as i64),
        board_colour: colour_in(&entry["pcb_color"]),
        sheet_colour: colour_in(&entry["schematic_color"]),
    }
}

fn colour_in(value: &Value) -> Option<u32> {
    colour_of_text(value.as_str()?)
}
