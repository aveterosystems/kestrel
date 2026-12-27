//! The least that anything on the board may have, whichever net it is of.

use crate::Nm;

/// Limits for the whole board. `None` means the file does not say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Limits {
    pub clearance: Option<Nm>,
    pub track_width: Option<Nm>,
    pub via_size: Option<Nm>,
    pub annular_ring: Option<Nm>,
    pub hole: Option<Nm>,
    pub hole_to_hole: Option<Nm>,
    pub hole_clearance: Option<Nm>,
    pub edge_clearance: Option<Nm>,
    pub mask_margin: Nm,
    pub mask_min_width: Nm,
    pub paste_margin: Nm,
    pub paste_ratio: f64,
}

/// One of the lengths of [`Limits`] that the project keeps, and that a board maker names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Limit {
    Clearance,
    TrackWidth,
    ViaSize,
    AnnularRing,
    Hole,
    HoleToHole,
    HoleToCopper,
    CopperToEdge,
}

impl Limit {
    /// In the order they are listed.
    pub const ALL: [Self; 8] = [
        Self::Clearance,
        Self::TrackWidth,
        Self::ViaSize,
        Self::AnnularRing,
        Self::Hole,
        Self::HoleToHole,
        Self::HoleToCopper,
        Self::CopperToEdge,
    ];

    /// Such as "Hole to copper".
    pub fn title(self) -> &'static str {
        match self {
            Self::Clearance => "Clearance",
            Self::TrackWidth => "Track width",
            Self::ViaSize => "Via size",
            Self::AnnularRing => "Annular ring",
            Self::Hole => "Hole",
            Self::HoleToHole => "Hole to hole",
            Self::HoleToCopper => "Hole to copper",
            Self::CopperToEdge => "Copper to edge",
        }
    }

    pub fn of(self, limits: &Limits) -> Option<Nm> {
        match self {
            Self::Clearance => limits.clearance,
            Self::TrackWidth => limits.track_width,
            Self::ViaSize => limits.via_size,
            Self::AnnularRing => limits.annular_ring,
            Self::Hole => limits.hole,
            Self::HoleToHole => limits.hole_to_hole,
            Self::HoleToCopper => limits.hole_clearance,
            Self::CopperToEdge => limits.edge_clearance,
        }
    }

    pub fn set(self, limits: &mut Limits, to: Option<Nm>) {
        *match self {
            Self::Clearance => &mut limits.clearance,
            Self::TrackWidth => &mut limits.track_width,
            Self::ViaSize => &mut limits.via_size,
            Self::AnnularRing => &mut limits.annular_ring,
            Self::Hole => &mut limits.hole,
            Self::HoleToHole => &mut limits.hole_to_hole,
            Self::HoleToCopper => &mut limits.hole_clearance,
            Self::CopperToEdge => &mut limits.edge_clearance,
        } = to;
    }
}

impl Limits {
    /// These, with each [`Limit`] as `other` has it. Solder mask and paste stay.
    pub fn with(&self, other: &Self) -> Self {
        let mut limits = self.clone();
        for limit in Limit::ALL {
            limit.set(&mut limits, limit.of(other));
        }
        limits
    }
}
