//! What the caller chooses about the files.

use std::time::SystemTime;

use ecad_model::{LayerSet, Point};

use crate::assembly::Column;

/// How the files are made. [`Options::new`] gives what most board makers expect.
#[derive(Clone, Debug)]
pub struct Options {
    /// What every file name starts with, usually the name of the project.
    pub name: String,
    /// Which program the files say they come from.
    pub program: Program,
    /// The time written in the files.
    pub created: SystemTime,
    /// The layers to make Gerber files of. Layers the board does not have are passed over.
    pub layers: LayerSet,
    /// The place on the board that is 0, 0 in every file.
    pub origin: Point,
    /// How many decimals of a millimetre Gerber files have: 5, or 6, which is exact.
    pub decimals: u32,
    /// Vias are covered by the top mask.
    pub tent_top: bool,
    /// Vias are covered by the bottom mask.
    pub tent_bottom: bool,
    /// Silkscreen stays off the mask's openings.
    pub cut_silk: bool,
    /// The columns of the parts list.
    pub columns: Vec<Column>,
    /// What was left out when the board was read, in plain words. Each becomes a finding.
    pub not_read: Vec<String>,
}

/// The program that makes the files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub vendor: String,
    pub name: String,
    pub version: String,
}

impl Options {
    pub fn new(name: impl Into<String>, program: Program) -> Self {
        Self {
            name: name.into(),
            program,
            created: SystemTime::now(),
            layers: LayerSet(u128::MAX),
            origin: Point::ZERO,
            decimals: 6,
            tent_top: true,
            tent_bottom: true,
            cut_silk: false,
            columns: Column::USUAL.to_vec(),
            not_read: vec![],
        }
    }
}
