//! Sets of columns under a name: those that come with the app, and those the user saved.

use std::collections::BTreeMap;

use ecad_fab::Column;
use serde::Serialize;
use serde_json::Value;

use super::columns::ColumnSet;

/// The presets that come with the app.
pub(super) const BUILT_IN: [&str; 3] = ["Standard", "Purchasing", "Assembly"];

/// What is remembered of the bill of materials.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct BomSettings {
    /// The columns on show.
    pub now: ColumnSet,
    /// Presets the user saved.
    pub own: BTreeMap<String, ColumnSet>,
}

impl Default for BomSettings {
    fn default() -> Self {
        Self {
            now: standard(),
            own: BTreeMap::new(),
        }
    }
}

impl BomSettings {
    /// What can be read of saved settings. A damaged preset costs only itself.
    pub(crate) fn read(value: &Value) -> Self {
        let own = value.get("own").and_then(Value::as_object).into_iter().flatten();
        let good = |(name, set): (&String, &Value)| Some((name.clone(), ColumnSet::read(set)?));
        Self {
            now: value.get("now").and_then(ColumnSet::read).unwrap_or_else(standard),
            own: own.filter_map(good).filter(|(name, _)| !is_built_in(name)).collect(),
        }
    }

    pub(super) fn preset(&self, name: &str) -> Option<ColumnSet> {
        match name {
            "Standard" => Some(standard()),
            "Purchasing" => Some(purchasing()),
            "Assembly" => Some(assembly()),
            _ => self.own.get(name).cloned(),
        }
    }

    /// The name of the preset that is on show, if it is one.
    pub(crate) fn name(&self) -> Option<&str> {
        let own = self.own.iter().find(|(_, set)| set.lists_like(&self.now));
        own.map(|(name, _)| name.as_str()).or_else(|| {
            let is_shown = |name: &&str| self.preset(name).is_some_and(|set| set.lists_like(&self.now));
            BUILT_IN.into_iter().find(is_shown)
        })
    }
}

pub(super) fn is_built_in(name: &str) -> bool {
    BUILT_IN.iter().any(|own| own.eq_ignore_ascii_case(name))
}

fn standard() -> ColumnSet {
    let columns = [
        Column::Quantity,
        Column::References,
        Column::Value,
        Column::Footprint,
        Column::Description,
    ];
    ColumnSet::new(columns, true)
}

/// What to order and where. Of the suppliers only those that the design names are shown.
fn purchasing() -> ColumnSet {
    let numbers = [
        "Manufacturer",
        "MPN",
        "LCSC",
        "Digi-Key",
        "Mouser",
        "Farnell",
        "Arrow",
        "Supplier Part Number",
    ];
    let numbers = numbers.map(|name| Column::Property(name.to_owned()));
    let first = [Column::Quantity, Column::Value, Column::Footprint];
    let last = [Column::Description, Column::References];
    ColumnSet::new(first.into_iter().chain(numbers).chain(last), false)
}

fn assembly() -> ColumnSet {
    let columns = [
        Column::References,
        Column::Quantity,
        Column::Value,
        Column::Footprint,
        Column::DoNotFit,
    ];
    ColumnSet::new(columns, true)
}
