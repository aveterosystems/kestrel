//! The table of holes: one row for each size, as a drill shop counts them.

use crate::panels::tables::{
    cells::{Cell, Tone, number, text},
    columns::{Column, Table, col, num},
};

pub(super) const OF_HOLES: &[Column] = &[
    num("Hole", 24.),
    col("Type", 0.),
    num("Vias", 16.),
    num("Pads", 16.),
    num("Total", 16.),
];

impl Table<'_> {
    pub(super) fn hole_cell(&self, row: usize, column: usize) -> Option<Cell> {
        let holes = self.design.facts.holes.get(row)?;
        let (width, height) = holes.size;
        let count = |n: usize| Cell {
            tone: if n == 0 { Tone::Muted } else { Tone::Plain },
            ..number(n as f64, n.to_string())
        };
        let size = match self.unit {
            _ if width <= 0 => "Not set".to_owned(),
            unit if width == height => unit.show(width as f64, 3),
            unit => format!("{} × {}", unit.show(width as f64, 3), unit.show(height as f64, 3)),
        };
        Some(match column {
            0 => number(width as f64, size),
            1 => text(if holes.plated { "Plated" } else { "Not plated" }),
            2 => count(holes.in_vias),
            3 => count(holes.in_pads),
            _ => count(holes.count()),
        })
    }
}
