//! How wires show that they cross without being joined.
//!
//! The sizes are those of KiCad's eeschema/schematic_settings.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use crate::Nm;

/// The size of the arc with which a wire hops over another. It holds for all sheets of a project, and stands in the
/// project file by its place in [`WireHops::ALL`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WireHops {
    /// Wires cross as plain lines.
    #[default]
    Off,
    Smallest,
    Small,
    Medium,
    Large,
    Largest,
}

impl WireHops {
    pub const ALL: [Self; 6] = [
        Self::Off,
        Self::Smallest,
        Self::Small,
        Self::Medium,
        Self::Large,
        Self::Largest,
    ];

    /// The radius of the arc. Zero when there is none.
    pub fn radius(self) -> Nm {
        // The usual line of 6 mil, times 1.7, 4, 6, 9 and 12.
        match self {
            Self::Off => 0,
            Self::Smallest => 259_080,
            Self::Small => 609_600,
            Self::Medium => 914_400,
            Self::Large => 1_371_600,
            Self::Largest => 1_828_800,
        }
    }
}
