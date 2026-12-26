//! The table of copper areas. Rule areas have no copper, and teardrops belong to their tracks, so neither is in it.

use ecad_model::Zone;

use crate::panels::tables::{
    cells::{Cell, net_name, number, text},
    columns::{Column, Table, col, num},
};

pub(super) const OF_AREAS: &[Column] = &[
    col("Net", 0.),
    col("Name", 22.),
    col("Layers", 16.),
    num("Priority", 13.),
    num("Clearance", 14.),
    num("Min width", 14.),
];

pub(super) fn is_listed(zone: &Zone) -> bool {
    zone.keepout.is_none() && !zone.teardrop
}

impl Table<'_> {
    pub(super) fn area_cell(&self, row: usize, column: usize) -> Option<Cell> {
        let (design, unit) = (self.design, self.unit);
        let zone = design.board.zones.get(row)?;
        Some(match column {
            0 => net_name(design, zone.net),
            1 => text(zone.name.as_deref().unwrap_or_default()),
            2 => {
                let copper = design.facts.copper.iter().copied();
                let swatches: Vec<_> = copper.filter(|&layer| zone.layers.contains(layer)).collect();
                let one = (swatches.len() == 1).then(|| design.layer_name(swatches[0]).to_owned());
                Cell {
                    text: one.unwrap_or_default(),
                    number: swatches.first().and_then(|&l| design.copper_at(l)).map(|at| at as f64),
                    swatches,
                    ..Default::default()
                }
            }
            3 => number(zone.priority.into(), zone.priority.to_string()),
            4 => number(zone.clearance as f64, unit.show(zone.clearance as f64, 3)),
            _ => number(zone.min_width as f64, unit.show(zone.min_width as f64, 3)),
        })
    }
}
