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
    /// Which files to make.
    pub contents: Contents,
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
    /// The parts list has the parts that are not fitted, marked as such.
    pub list_not_fitted: bool,
    /// What was left out when the board was read, in plain words. Each becomes a finding.
    pub not_read: Vec<String>,
}

/// Which files are in a set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contents {
    /// What a board maker needs: Gerber files with their job file, drill files and their maps.
    pub board: bool,
    pub positions: bool,
    pub parts: bool,
}

impl Contents {
    pub const ALL: Self = Self {
        board: true,
        positions: true,
        parts: true,
    };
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
            contents: Contents::ALL,
            created: SystemTime::now(),
            layers: LayerSet(u128::MAX),
            origin: Point::ZERO,
            decimals: 6,
            tent_top: true,
            tent_bottom: true,
            cut_silk: false,
            columns: Column::USUAL.to_vec(),
            list_not_fitted: true,
            not_read: vec![],
        }
    }
}
