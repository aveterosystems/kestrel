//! How much pad has to show round a lead, so that the solder joint can form and be seen.
//!
//! The tables are those of IPC-7351B, "Generic Requirements for Surface Mount Design and Land Pattern Standard", as
//! KiCad's footprint generator has them (`src/kilibs/config/ipc_configs/ipc_7351b.yaml` and
//! `ipc7351B_2terminal.yaml`). Copyright The KiCad Librarian Team. GPL-3.0-or-later.
//!
//! Two are from elsewhere. That for MELF, which the generator doesn't have, is table 3-7 of IPC-7351, and that for
//! leads folded under the body is table 3-11 there: the generator makes those fillets smaller than the table without
//! saying why.

use serde::{Deserialize, Serialize};

/// How much copper there is round the leads, which is a choice between a strong joint and little space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Density {
    /// Level A: the largest pads, for boards that shake or are soldered by hand.
    Most,
    /// Level B, which most boards are made with.
    #[default]
    Nominal,
    /// Level C: the smallest pads, for boards without room.
    Least,
}

impl Density {
    pub const ALL: [Self; 3] = [Self::Most, Self::Nominal, Self::Least];

    pub fn level(self) -> char {
        match self {
            Self::Most => 'A',
            Self::Nominal => 'B',
            Self::Least => 'C',
        }
    }
}

/// What one table asks for at one level. All in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Goals {
    /// Beyond the outer end of the lead.
    pub toe: f64,
    /// Beyond its inner end.
    pub heel: f64,
    /// Beyond each side.
    pub side: f64,
    /// Round body and pads, for the courtyard.
    pub courtyard: f64,
    /// What toe, heel and side are rounded to.
    pub round: [f64; 3],
    pub table: &'static str,
}

impl Goals {
    /// Which table was used, and what it asks for.
    pub fn said(&self, density: Density) -> String {
        format!(
            "{}, level {}: toe {}, heel {}, side {} mm.",
            self.table,
            density.level(),
            self.toe,
            self.heel,
            self.side
        )
    }
}

/// The tables, by the kind of lead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Table {
    GullWing,
    /// Up to a pitch of 0.625 mm.
    FineGullWing,
    FlatLead,
    NoLead,
    /// The leads end short of the edge of the body.
    PulledBack,
    Chip,
    /// Shorter than 1.6 mm.
    SmallChip,
    Melf,
    Folded,
}

impl Table {
    /// Toe, heel, side and courtyard for the levels A, B and C, and what the first three are rounded to.
    fn figures(self) -> (&'static str, [[f64; 4]; 3], [f64; 3]) {
        const FINE: [f64; 3] = [0.05; 3];
        match self {
            Self::GullWing => (
                "IPC-7351B table 3-2",
                [
                    [0.55, 0.45, 0.05, 0.5],
                    [0.35, 0.35, 0.03, 0.25],
                    [0.15, 0.25, 0.01, 0.1],
                ],
                FINE,
            ),
            Self::FineGullWing => (
                "IPC-7351B table 3-3",
                [
                    [0.55, 0.45, 0.01, 0.5],
                    [0.35, 0.35, -0.02, 0.25],
                    [0.15, 0.25, -0.04, 0.1],
                ],
                FINE,
            ),
            Self::FlatLead => (
                "IPC-7352 table 3-15",
                [[0.3, 0., 0.05, 0.2], [0.2, 0., 0., 0.15], [0.1, 0., 0., 0.1]],
                FINE,
            ),
            Self::NoLead => (
                "IPC-7351B table 3-15",
                [[0.4, 0., -0.04, 0.5], [0.3, 0., -0.04, 0.25], [0.2, 0., -0.04, 0.1]],
                FINE,
            ),
            Self::PulledBack => (
                "IPC-7351B table 3-18",
                [[0.05, 0.05, 0.05, 0.5], [0., 0., 0., 0.25], [-0.05, -0.05, -0.05, 0.1]],
                FINE,
            ),
            Self::Chip => (
                "IPC-7351B table 3-5",
                [[0.55, 0., 0.05, 0.5], [0.35, 0., 0., 0.25], [0.15, 0., -0.05, 0.1]],
                FINE,
            ),
            Self::SmallChip => (
                "IPC-7351B table 3-6",
                [[0.3, 0., 0.05, 0.2], [0.2, 0., 0., 0.15], [0.1, 0., -0.05, 0.1]],
                [0.02; 3],
            ),
            Self::Melf => (
                "IPC-7351 table 3-7",
                [[0.6, 0.2, 0.1, 0.5], [0.4, 0.1, 0.05, 0.25], [0.2, 0.02, 0.01, 0.1]],
                FINE,
            ),
            Self::Folded => (
                "IPC-7351 table 3-11",
                [[0.8, 0.25, 0.01, 0.5], [0.5, 0.15, -0.05, 0.25], [0.2, 0.07, -0.1, 0.1]],
                FINE,
            ),
        }
    }

    pub fn goals(self, density: Density) -> Goals {
        let (table, levels, round) = self.figures();
        let [toe, heel, side, courtyard] = levels[density as usize];
        Goals {
            toe,
            heel,
            side,
            courtyard,
            round,
            table,
        }
    }
}
