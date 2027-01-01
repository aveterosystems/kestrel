//! The table of what looks unfinished on the board though no rule forbids it: one row for each thing to mend.

use ecad_check::finish::{Fault, turn};

use crate::panels::tables::{
    cells::Cell,
    columns::{Column, Table, col, num},
};

pub(super) const OF_FINISH: &[Column] = &[
    col("Part", 14.),
    col("Problem", 0.),
    col("Fix", 38.),
    num("Too long or off by", 16.),
];

impl Table<'_> {
    pub(super) fn unfinished_cell(&self, row: usize, column: usize) -> Option<Cell> {
        let one = self.unfinished?.get(row)?;
        let (problem, fix, by) = match one.what {
            Fault::Turned { saves, .. } => ("The wrong way round", "Turn by 180°".to_owned(), saves),
            Fault::Facing { quarters, saves, .. } => {
                let fix = format!("Turn by {} with the small parts at its pins", turn(quarters));
                ("Doesn't face what it goes to", fix, saves)
            }
            Fault::OutOfLine { by, .. } => ("Out of line", "Line them up".to_owned(), by),
        };
        let text = |text: String| Cell {
            text,
            ..Cell::default()
        };
        Some(match column {
            0 => {
                let parts = one
                    .parts()
                    .iter()
                    .filter_map(|part| self.design.board.footprints.get(*part));
                text(parts.map(|part| part.reference()).collect::<Vec<_>>().join(", "))
            }
            1 => text(problem.to_owned()),
            2 => text(fix),
            _ => Cell {
                number: Some(by as f64),
                ..text(self.unit.show(by as f64, 2))
            },
        })
    }
}
