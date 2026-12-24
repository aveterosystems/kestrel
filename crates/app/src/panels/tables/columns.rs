//! Which columns each table has.

use crate::{
    design::{Design, connections::Connections},
    layout::TableTab,
    panels::tables::found::{Found, OF_BOARD, OF_SCHEMATIC},
    settings::Unit,
};

/// The heading of a column, and how it is laid out.
pub(crate) struct Column {
    pub title: &'static str,
    /// Share of the width in per cent. The rest is split between those without one.
    pub width: Option<f32>,
    pub right: bool,
}

/// One table over one design.
#[derive(Clone, Copy)]
pub(super) struct Table<'a> {
    pub design: &'a Design,
    /// `None` until it is worked out.
    pub connections: Option<&'a Connections>,
    pub tab: TableTab,
    /// Parts with one row for each value and footprint.
    pub grouped: bool,
    /// Only the nets that have connections left to route.
    pub to_route: bool,
    /// What the checks found: those of the schematic for its own table, and those of the board for all others.
    /// `None` until they have run.
    pub found: Option<Found<'a>>,
    pub unit: Unit,
}

pub(super) const TABS: [(TableTab, &str); 8] = [
    (TableTab::Drc, "Board checks"),
    (TableTab::Erc, "Schematic checks"),
    (TableTab::Nets, "Nets"),
    (TableTab::Rules, "Rules"),
    (TableTab::Parts, "Parts"),
    (TableTab::Tracks, "Tracks"),
    (TableTab::Stack, "Layer stack"),
    (TableTab::Vias, "Vias"),
];

impl Table<'_> {
    pub(crate) fn columns(&self) -> &'static [Column] {
        match self.tab {
            TableTab::Nets => {
                &const {
                    [
                        col("Net", 0.),
                        col("Class", 10.),
                        num("Pins", 7.),
                        num("Vias", 7.),
                        col("Layers", 10.),
                        num("Length", 9.),
                        num("Width", 12.),
                        num("Carries", 9.),
                        num("To route", 9.),
                        num("Checks", 9.),
                    ]
                }
            }
            TableTab::Parts if self.grouped => {
                &const {
                    [
                        num("Qty", 7.),
                        col("Parts", 24.),
                        col("Value", 18.),
                        col("Footprint", 22.),
                        col("Description", 0.),
                    ]
                }
            }
            TableTab::Parts => {
                &const {
                    [
                        col("Part", 10.),
                        col("Value", 22.),
                        col("Footprint", 0.),
                        col("Sheet", 14.),
                        num("Pads", 9.),
                    ]
                }
            }
            TableTab::Tracks => {
                &const {
                    [
                        col("Net", 0.),
                        col("Layer", 14.),
                        num("Width", 13.),
                        num("Length", 13.),
                        num("Resistance", 16.),
                        num("Max current", 16.),
                    ]
                }
            }
            TableTab::Stack => {
                &const {
                    [
                        col("Layer", 20.),
                        col("Material", 0.),
                        num("Thickness, µm", 15.),
                        num("εr", 12.),
                        num("50 Ω width", 14.),
                        num("45 Ω width", 14.),
                    ]
                }
            }
            TableTab::Vias => {
                &const {
                    [
                        col("Net", 0.),
                        num("Diameter", 18.),
                        num("Hole", 18.),
                        num("Position", 24.),
                    ]
                }
            }
            TableTab::Drc => OF_BOARD,
            TableTab::Erc => OF_SCHEMATIC,
            TableTab::Rules => &[],
        }
    }

    pub(crate) fn len(&self) -> usize {
        let design = self.design;
        match self.tab {
            TableTab::Nets => design.facts.net_list.len(),
            TableTab::Parts if self.grouped => design.facts.bom.len(),
            TableTab::Parts => design.facts.part_list.len(),
            TableTab::Tracks => design.board.tracks.len(),
            TableTab::Stack => design.board.stackup.len(),
            TableTab::Vias => design.board.vias.len(),
            TableTab::Drc | TableTab::Erc => self.found.map_or(0, |found| found.findings.all.len()),
            TableTab::Rules => 0,
        }
    }
}

pub(super) const fn col(title: &'static str, width: f32) -> Column {
    Column {
        title,
        width: if width > 0. { Some(width) } else { None },
        right: false,
    }
}

pub(super) const fn num(title: &'static str, width: f32) -> Column {
    Column {
        right: true,
        ..col(title, width)
    }
}
