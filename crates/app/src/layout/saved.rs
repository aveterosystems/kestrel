//! The layouts that come with the app, and reading one from the settings file.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::{
    layout::{Layout, Panel, Side, TableTab},
    settings::{take, take_list},
};

impl Default for Layout {
    fn default() -> Self {
        use Panel::*;
        Self {
            zones: [vec![Browse], vec![Props, Simulation, History], vec![Tables]],
            tabs: [Simulation].into(),
            front: vec![],
            hidden: [History].into(),
            fold: BTreeSet::new(),
            grow: BTreeMap::new(),
            // The two sides are the same width, so the middle sits in the middle.
            size: [270., 270., 246.],
            off: [false; 3],
            split: 0.5,
            stack: false,
            swap: false,
            compact: false,
            dock: None,
            twin: false,
            hidden_tools: BTreeSet::new(),
            tool_names: false,
            left_out: BTreeSet::new(),
        }
    }
}

pub(crate) const BUILT_IN: [&str; 4] = ["Standard", "Routing", "Review", "Focus"];

pub(crate) fn built_in(name: &str) -> Layout {
    use Panel::*;
    let base = Layout::default();
    match name {
        "Routing" => Layout {
            zones: [vec![Props, Simulation], vec![Browse, History], vec![Tables]],
            hidden: [Browse, History].into(),
            ..base
        },
        "Review" => Layout {
            zones: [vec![Browse], vec![Props, Simulation, History], vec![Tables]],
            hidden: [History].into(),
            dock: Some(TableTab::Drc),
            ..base
        },
        "Focus" => Layout {
            off: [true, true, false],
            ..base
        },
        _ => base,
    }
}

impl Layout {
    /// Reads a saved layout, keeping what makes sense and filling in the rest, so an older or
    /// damaged one still opens.
    pub(crate) fn read(value: &Value) -> Self {
        let mut l = Self::default();
        if let Some(zones) = value.get("zones").and_then(Value::as_array) {
            l.zones = Default::default();
            for (to, from) in l.zones.iter_mut().zip(zones) {
                take_list(from, to);
            }
        }
        let set = |key: &str, to: &mut BTreeSet<Panel>| {
            if let Some(list) = value.get(key) {
                let mut found = vec![];
                take_list(list, &mut found);
                *to = found.into_iter().collect();
            }
        };
        set("tabs", &mut l.tabs);
        set("hidden", &mut l.hidden);
        set("fold", &mut l.fold);
        if let Some(list) = value.get("front") {
            take_list(list, &mut l.front);
        }
        take(value, "grow", &mut l.grow);
        take(value, "size", &mut l.size);
        take(value, "off", &mut l.off);
        take(value, "split", &mut l.split);
        take(value, "stack", &mut l.stack);
        take(value, "swap", &mut l.swap);
        take(value, "compact", &mut l.compact);
        take(value, "dock", &mut l.dock);
        take(value, "twin", &mut l.twin);
        take(value, "hidden_tools", &mut l.hidden_tools);
        take(value, "tool_names", &mut l.tool_names);
        take(value, "left_out", &mut l.left_out);
        // The tables tab once called Parts is now the bill of materials.
        if l.left_out.remove("tables Parts") {
            l.left_out.insert("tables Bill of materials".into());
        }
        // Nets, tracks and vias are now one list, left out only if all three were.
        let lists = ["tables Nets", "tables Tracks", "tables Vias"].map(|key| l.left_out.remove(key));
        if lists.iter().all(|out| *out) {
            l.left_out.insert("tables List".into());
        }

        let mut seen = BTreeSet::new();
        for z in &mut l.zones {
            z.retain(|p| seen.insert(*p));
        }
        for p in Panel::ALL {
            if seen.insert(p) {
                l.zones[Side::Right as usize].push(p);
                l.hidden.insert(p);
            }
        }
        // Nothing sits before the first panel of a side, so it has nothing to be a tab of.
        for lead in l.zones.iter().filter_map(|z| z.first()) {
            l.tabs.remove(lead);
        }
        l.hidden.remove(&Panel::Tables);
        l.grow.retain(|_, g| g.is_finite() && *g > 0.);
        for (i, (lo, hi)) in [(190., 460.), (230., 520.), (110., 2000.)].into_iter().enumerate() {
            l.size[i] = l.size[i].clamp(lo, hi);
        }
        l.split = l.split.clamp(0.15, 0.85);
        l
    }
}
