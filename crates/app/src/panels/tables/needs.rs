//! The table of what the circuit needs of its layout: one row for each need, with what the board makes of it.

use ecad_model::Severity;
use ecad_needs::{Measured, Sure};

use crate::panels::tables::{
    cells::{Cell, Tone},
    columns::{Column, Table, col, num},
};

pub(super) const OF_NEEDS: &[Column] = &[
    col("Need", 0.),
    num("Actual", 11.),
    col("Needs", 15.),
    col("Why", 28.),
    col("Source", 21.),
];

impl Table<'_> {
    pub(super) fn need_cell(&self, row: usize, column: usize) -> Option<Cell> {
        let one = self.needs?.get(row)?;
        let muted = if one.is_wrong { Tone::Muted } else { Tone::Plain };
        let plain = |text: String| Cell {
            text,
            tone: muted,
            ..Default::default()
        };
        let [actual, needs] = one.figures(self.unit);
        Some(match column {
            0 => Cell {
                mark: one.is_missed().then_some(Severity::Warning),
                tag: match one.need.sure {
                    _ if one.is_wrong => Some("Not needed"),
                    Sure::Unsure => Some("Not certain"),
                    _ => None,
                },
                ..plain(one.name.clone())
            },
            1 => Cell {
                number: Some(size(&one.judged.measured)),
                tone: if one.is_missed() { Tone::Bad } else { muted },
                ..plain(actual)
            },
            2 => plain(needs),
            3 => plain(one.need.reason.clone()),
            _ => plain(one.source()),
        })
    }
}

/// What the figures are sorted by.
fn size(measured: &Measured) -> f64 {
    match measured {
        Measured::Gap(gap) | Measured::Outside(gap) => *gap,
        Measured::Loop { area, .. } => *area,
        Measured::Order { in_order: true, .. } | Measured::Sides { same: true } => 0.,
        Measured::Order { .. } | Measured::Sides { .. } => 1.,
        Measured::Missing => f64::MAX,
    }
}
