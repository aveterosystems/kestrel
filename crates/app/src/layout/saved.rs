//! The layouts that come with the app, and reading one from the settings file.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::{
    layout::{Layout, Panel, Side, TableTab},
    settings::{take, take_list},
};

/// Goes up when the standard layout changes.
const VERSION: u64 = 3;

impl Default for Layout {
    /// Every panel on the right, one under the other, so that the drawing has the rest of the window.
    fn default() -> Self {
        use Panel::*;
        Self {
            zones: [
                vec![],
                vec![Browse, Props, Simulation, History, Versions, Assistant],
                vec![Tables],
            ],
            tabs: BTreeSet::new(),
            front: vec![],
            hidden: [History, Versions].into(),
            fold: [Simulation, Assistant].into(),
            fold_simulating: [Browse, Props, Assistant].into(),
            simulating: false,
            assistant: false,
            crowded: false,
            grow: BTreeMap::new(),
            // The two sides are the same width, so with both the middle sits in the middle.
            size: [270., 270., 296.],
            off: [false; 3],
            split: 0.5,
            stack: false,
            swap: false,
            compact: false,
            dock: None,
            twin: false,
            hidden_tools: BTreeSet::new(),
            last_tools: BTreeSet::new(),
            tool_names: true,
            left_out: BTreeSet::new(),
            sections: BTreeMap::new(),
            version: VERSION,
        }
    }
}

pub(crate) const BUILT_IN: [&str; 5] = ["Standard", "Two sides", "Routing", "Review", "Focus"];

pub(crate) fn built_in(name: &str) -> Layout {
    use Panel::*;
    let base = Layout::default();
    match name {
        "Two sides" => Layout {
            zones: [
                vec![Browse],
                vec![Props, Simulation, History, Versions, Assistant],
                vec![Tables],
            ],
            tabs: [Simulation].into(),
            fold: [Assistant].into(),
            fold_simulating: [Assistant].into(),
            ..base
        },
        "Routing" => Layout {
            hidden: [Browse, History, Versions].into(),
            ..base
        },
        "Review" => Layout {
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

/// A layout as one of an older version reads now: the Assistant panel came with version 3.
pub(super) fn before_assistant(name: &str) -> Layout {
    let mut layout = built_in(name);
    layout.hidden.insert(Panel::Assistant);
    layout.fold.remove(&Panel::Assistant);
    layout.fold_simulating.remove(&Panel::Assistant);
    layout
}

impl Layout {
    /// Reads the layout that was on show. One that is still the standard layout of an older version becomes that of
    /// this one; anything the user has arranged stays as it is.
    pub(crate) fn read_last(value: &Value) -> Self {
        let mut l = Self::read(value);
        let version = value.get("version").and_then(Value::as_u64).unwrap_or(1);
        let mut old = before_assistant("Two sides");
        let arranged = |l: &Self| {
            (
                l.zones.clone(),
                l.tabs.clone(),
                l.hidden.clone(),
                l.fold.clone(),
                l.grow.clone(),
            )
        };
        if version < 2 && arranged(&l) == arranged(&old) {
            let new = Self::default();
            (l.zones, l.tabs, l.hidden) = (new.zones, new.tabs, new.hidden);
            (l.fold, l.fold_simulating) = (new.fold, new.fold_simulating);
            l.tool_names = true;
            // Whoever had closed the left side did not want its panel open.
            if std::mem::take(&mut l.off[Side::Left as usize]) {
                l.fold.insert(Panel::Browse);
            }
        }
        for name in BUILT_IN {
            old = before_assistant(name);
            if version < 3 && arranged(&l) == arranged(&old) {
                let new = built_in(name);
                (l.hidden, l.fold, l.fold_simulating) = (new.hidden, new.fold, new.fold_simulating);
            }
        }
        l
    }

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
        // One of before simulating had folds of its own had the same ones in every view.
        l.fold_simulating = l.fold.clone();
        set("fold_simulating", &mut l.fold_simulating);
        take(value, "crowded", &mut l.crowded);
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
        take(value, "last_tools", &mut l.last_tools);
        take(value, "tool_names", &mut l.tool_names);
        take(value, "left_out", &mut l.left_out);
        take(value, "sections", &mut l.sections);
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
