//! The settings a board takes from the `.kicad_pro` file next to it: net classes and limits.
//!
//! How nets find their classes is ported from KiCad's `common/project/net_settings.cpp`.
//! Copyright (C) 2020 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use ecad_model::{BusAlias, Limits, NetClass, Nm};
use regex::Regex;
use serde_json::Value;

use crate::{Error, format::clamp_mm};

/// Longer buses than this in a pattern are taken as plain text, so a slip cannot fill the memory.
const LONGEST_BUS: u64 = 4096;

#[derive(Debug, Default)]
pub(crate) struct Project {
    /// The default class is first.
    pub classes: Vec<NetClass>,
    /// The lower of two numbers wins.
    priorities: Vec<i64>,
    patterns: Vec<(Pattern, Arc<str>)>,
    assigned: HashMap<String, Vec<Arc<str>>>,
    pub limits: Limits,
    pub bus_aliases: Vec<BusAlias>,
}

#[derive(Debug)]
struct Pattern {
    text: String,
    /// The text as a regular expression and as a wildcard. A net may match either.
    rules: Vec<Regex>,
}

impl Pattern {
    fn new(text: String) -> Self {
        let wildcard = regex::escape(&text).replace(r"\*", ".*").replace(r"\?", ".");
        // Text with nothing special in it only matches itself.
        let special = |c: char| ".*+?^${}()|[]/\\".contains(c);
        let rules = match text.contains(special) {
            true => [text.as_str(), wildcard.as_str()]
                .iter()
                .filter_map(|r| Regex::new(&format!("^(?:{r})$")).ok())
                .collect(),
            false => Vec::new(),
        };
        Self { text, rules }
    }

    fn matches(&self, net: &str) -> bool {
        self.text == net || self.rules.iter().any(|r| r.is_match(net))
    }
}

/// `D[0..7]` as `D0` to `D7` and `{A B}` as `A` and `B`. Anything else is itself.
fn bus_members(pattern: &str, depth: usize, out: &mut Vec<String>) {
    let vector = || {
        let (prefix, rest) = pattern.split_once('[')?;
        let (range, suffix) = rest.split_once(']')?;
        let (a, b) = range.split_once("..")?;
        let (a, b) = (a.parse::<u64>().ok()?, b.parse::<u64>().ok()?);
        let plain = !pattern.contains(' ') && !suffix.contains(['[', ']']) && a.abs_diff(b) < LONGEST_BUS;
        plain.then(|| (a.min(b)..=a.max(b)).map(move |n| format!("{prefix}{n}{suffix}")))
    };
    let group = || {
        let (prefix, members) = pattern.strip_suffix('}')?.split_once('{')?;
        // These mark overbars and raised or lowered text, not a bus.
        (!prefix.ends_with(['~', '^', '_', '$']) && !prefix.contains(' ')).then_some(members)
    };
    if let Some(members) = vector() {
        out.extend(members);
    } else if let Some(members) = group().filter(|_| depth < 8) {
        members.split_whitespace().for_each(|m| bus_members(m, depth + 1, out));
    } else {
        out.push(pattern.to_owned());
    }
}

fn length(of: &Value, key: &str) -> Option<Nm> {
    of.get(key)?.as_f64().map(clamp_mm)
}

fn list<'a>(of: &'a Value, key: &str) -> &'a [Value] {
    of.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn words(of: &Value) -> Vec<Arc<str>> {
    match of {
        Value::String(one) if !one.is_empty() => vec![one.as_str().into()],
        Value::Array(many) => many.iter().filter_map(Value::as_str).map(Arc::from).collect(),
        _ => Vec::new(),
    }
}

impl Project {
    /// `None` when there is no such file.
    pub fn read(path: &Path) -> Result<Option<Self>, Error> {
        let text = match std::fs::read(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(Error::file(path, e)),
        };
        let json: Value = serde_json::from_slice(&text).map_err(|e| Error::file(path, e.into()))?;
        Ok(Some(Self::new(&json)))
    }

    fn new(json: &Value) -> Self {
        let nets = &json["net_settings"];
        let rules = &json["board"]["design_settings"]["rules"];
        let mut project = Self {
            limits: Limits {
                clearance: length(rules, "min_clearance"),
                track_width: length(rules, "min_track_width"),
                via_size: length(rules, "min_via_diameter"),
                annular_ring: length(rules, "min_via_annular_width"),
                hole: length(rules, "min_through_hole_diameter"),
                hole_to_hole: length(rules, "min_hole_to_hole"),
                hole_clearance: length(rules, "min_hole_clearance"),
                edge_clearance: length(rules, "min_copper_edge_clearance"),
                ..Default::default()
            },
            ..Default::default()
        };
        project.add_class(NetClass {
            name: "Default".into(),
            ..Default::default()
        });
        for (n, class) in list(nets, "classes").iter().enumerate() {
            let Some(name) = class.get("name").and_then(Value::as_str) else {
                continue;
            };
            let class_values = NetClass {
                name: name.into(),
                clearance: length(class, "clearance"),
                track_width: length(class, "track_width"),
                via_size: length(class, "via_diameter"),
                via_drill: length(class, "via_drill"),
                pair_width: length(class, "diff_pair_width"),
                pair_gap: length(class, "diff_pair_gap"),
            };
            let at = project.add_class(class_values);
            // Before classes had a priority, the order in the file was it.
            project.priorities[at] = class.get("priority").and_then(Value::as_i64).unwrap_or(n as i64);
            for net in words(&class["nets"]) {
                project.add_pattern(&net, name);
            }
        }
        for entry in list(nets, "netclass_patterns") {
            if let (Some(pattern), Some(class)) = (entry["pattern"].as_str(), entry["netclass"].as_str()) {
                project.add_pattern(pattern, class);
            }
        }
        for (net, classes) in nets["netclass_assignments"].as_object().into_iter().flatten() {
            project.assigned.insert(net.clone(), words(classes));
        }
        for (name, members) in json["schematic"]["bus_aliases"].as_object().into_iter().flatten() {
            project.bus_aliases.push(BusAlias {
                name: name.as_str().into(),
                members: words(members),
            });
        }
        project
    }

    /// Adds a class, or gives new values to the one with its name.
    pub fn add_class(&mut self, class: NetClass) -> usize {
        let at = self.classes.iter().position(|c| c.name == class.name);
        let at = at.unwrap_or_else(|| {
            self.classes.push(NetClass::default());
            self.priorities.push(i64::MAX - 1);
            self.classes.len() - 1
        });
        self.classes[at] = class;
        at
    }

    pub fn assign(&mut self, net: &str, class: &str) {
        self.assigned.entry(net.to_owned()).or_default().push(class.into());
    }

    fn add_pattern(&mut self, pattern: &str, class: &str) {
        let mut members = Vec::new();
        bus_members(pattern, 0, &mut members);
        let class: Arc<str> = class.into();
        self.patterns
            .extend(members.into_iter().map(|m| (Pattern::new(m), class.clone())));
    }

    /// The class of a net, as a place in `classes`. A net in several gets a class made of them,
    /// where the first in order of priority to give a value wins.
    pub fn class_of(&mut self, net: &str) -> u32 {
        if net.is_empty() {
            return 0;
        }
        let assigned = self.assigned.get(net).into_iter().flatten();
        let matched = self
            .patterns
            .iter()
            .filter(|(p, _)| p.matches(net))
            .map(|(_, class)| class);
        let names: Vec<Arc<str>> = assigned.chain(matched).cloned().collect();
        let mut found: Vec<usize> = Vec::new();
        for name in names {
            let known = self.classes.iter().position(|c| c.name == name);
            let at = known.unwrap_or_else(|| {
                let class = NetClass {
                    name,
                    ..Default::default()
                };
                self.add_class(class)
            });
            if !found.contains(&at) {
                found.push(at);
            }
        }
        // The default class comes last whatever its number says.
        found.sort_by_key(|&c| (c == 0, self.priorities[c], self.classes[c].name.clone()));
        match found[..] {
            [] => 0,
            [one] => one as u32,
            _ => {
                let parts: Vec<&NetClass> = found.iter().map(|&c| &self.classes[c]).collect();
                let first = |value: fn(&NetClass) -> Option<Nm>| parts.iter().find_map(|c| value(c));
                let class = NetClass {
                    name: parts.iter().map(|c| &*c.name).collect::<Vec<_>>().join(", ").into(),
                    clearance: first(|c| c.clearance),
                    track_width: first(|c| c.track_width),
                    via_size: first(|c| c.via_size),
                    via_drill: first(|c| c.via_drill),
                    pair_width: first(|c| c.pair_width),
                    pair_gap: first(|c| c.pair_gap),
                };
                self.add_class(class) as u32
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_model::mm;

    fn project() -> Project {
        let json = r#"{
            "board": {"design_settings": {"rules": {"min_clearance": 0.1, "min_hole_to_hole": 0.25}}},
            "net_settings": {
                "classes": [
                    {"name": "Default", "clearance": 0.2, "track_width": 0.25, "priority": 2147483647},
                    {"name": "Slow", "track_width": 0.5, "clearance": 0.3, "priority": 2},
                    {"name": "Fast", "track_width": 0.1, "priority": 1}
                ],
                "netclass_assignments": {"/CLK": ["Slow"], "/OLD": "Fast", "/NEW": ["Unknown"]},
                "netclass_patterns": [
                    {"pattern": "/CL?", "netclass": "Fast"},
                    {"pattern": "/D[0..3]", "netclass": "Fast"},
                    {"pattern": "/USB_(P|N)", "netclass": "Slow"},
                    {"pattern": "/a.b", "netclass": "Slow"}
                ]
            }
        }"#;
        Project::new(&serde_json::from_str(json).unwrap())
    }

    #[test]
    fn nets_find_their_classes() {
        let mut p = project();
        let mut class = |net: &str| {
            let c = p.class_of(net) as usize;
            p.classes[c].name.to_string()
        };
        for (net, want) in [
            ("", "Default"),
            ("/D3", "Fast"),
            ("/D4", "Default"),
            ("/USB_P", "Slow"),
            ("/USB_PN", "Default"),
            ("X/USB_P", "Default"),
            ("/axb", "Slow"),
            ("/OLD", "Fast"),
            ("/NEW", "Unknown"),
            ("/CLK", "Fast, Slow"),
        ] {
            assert_eq!(class(net), want, "{net}");
        }
        let both = p.class_of("/CLK") as usize;
        let both = p.classes[both].clone();
        assert_eq!((both.track_width, both.clearance), (Some(mm(0.1)), Some(mm(0.3))));
        assert_eq!(p.classes[0].track_width, Some(mm(0.25)));
        assert_eq!(
            (p.limits.clearance, p.limits.hole_to_hole),
            (Some(mm(0.1)), Some(mm(0.25)))
        );
    }

    #[test]
    fn a_huge_bus_is_not_written_out() {
        let mut out = Vec::new();
        bus_members("D[0..99999999999]", 0, &mut out);
        bus_members("{A{B C} ~{X}}", 0, &mut out);
        assert_eq!(out[0], "D[0..99999999999]");
        assert!(out.len() < 8);
    }
}
