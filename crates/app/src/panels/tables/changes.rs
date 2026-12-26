//! The table of what differs from an earlier version: one row for each thing added, removed or changed.

use ecad_compare::{How, Place};

use crate::panels::tables::{
    cells::{Cell, Tone},
    columns::{Column, Table, col},
};

pub(super) const OF_CHANGES: &[Column] = &[
    col("Change", 11.),
    col("Kind", 10.),
    col("Name", 24.),
    col("What changed", 0.),
    col("In", 10.),
];

impl Table<'_> {
    pub(super) fn change_cell(&self, row: usize, column: usize) -> Option<Cell> {
        let difference = self.changes?.get(row)?;
        let plain = |text: String| Cell {
            text,
            ..Default::default()
        };
        Some(match column {
            0 => Cell {
                tone: match difference.how {
                    How::Added => Tone::Good,
                    How::Removed => Tone::Bad,
                    How::Changed => Tone::Warning,
                },
                number: Some(difference.how as u8 as f64),
                ..plain(difference.how.word().to_owned())
            },
            1 => Cell {
                number: Some(difference.kind as u8 as f64),
                ..plain(difference.kind.title().to_owned())
            },
            2 => plain(difference.name.clone()),
            3 => plain(difference.what.clone()),
            _ => plain(
                match difference.place {
                    Place::Board { .. } => "Board",
                    Place::Sheet { .. } => "Schematic",
                    Place::Net(_) if self.design.has_board => "Board",
                    Place::Net(_) => "Schematic",
                }
                .to_owned(),
            ),
        })
    }
}
