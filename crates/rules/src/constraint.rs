//! The things a rule can ask for.

/// One kind of demand. What its numbers mean is said with each; lengths are in nanometres.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Constraint {
    /// Between copper of different nets.
    Clearance,
    /// Along the surface of the board.
    Creepage,
    /// Between a hole and copper of another net.
    HoleClearance,
    /// Between the walls of two holes.
    HoleToHole,
    /// Between copper and the edge of the board.
    EdgeClearance,
    HoleSize,
    CourtyardClearance,
    SilkClearance,
    TextHeight,
    TextThickness,
    TrackWidth,
    /// Degrees.
    TrackAngle,
    TrackSegmentLength,
    /// The copper left around a hole.
    AnnularWidth,
    /// The narrowest place in the copper of a net.
    ConnectionWidth,
    ViaDiameter,
    ViaDangling,
    /// How a zone joins a pad. Ask [`Rules::join`](crate::Rules::join).
    ZoneConnection,
    SpokeGap,
    SpokeWidth,
    /// A count.
    MinimumSpokes,
    MaskExpansion,
    MaskSliver,
    PasteMargin,
    /// Thousandths of the size of the pad.
    PasteRatio,
    /// Whether something may be there at all. Ask [`Rules::forbidden`](crate::Rules::forbidden).
    Disallow,
    /// Nanometres, or attoseconds when the answer says so.
    Length,
    /// Nanometres, or attoseconds when the answer says so.
    Skew,
    PairGap,
    PairUncoupled,
    /// A count.
    ViaCount,
    /// Between any two things, whatever their nets.
    PhysicalClearance,
    PhysicalHoleClearance,
    BridgedMask,
    Assertion,
}

impl Constraint {
    pub(crate) const COUNT: usize = Self::Assertion as usize + 1;

    /// From the word that rule files use, today's or an older one.
    pub(crate) fn named(word: &str) -> Option<Self> {
        Some(match word {
            "clearance" => Self::Clearance,
            "creepage" => Self::Creepage,
            "hole_clearance" => Self::HoleClearance,
            "hole_to_hole" => Self::HoleToHole,
            "edge_clearance" => Self::EdgeClearance,
            "hole_size" | "hole" => Self::HoleSize,
            "courtyard_clearance" => Self::CourtyardClearance,
            "silk_clearance" => Self::SilkClearance,
            "text_height" => Self::TextHeight,
            "text_thickness" => Self::TextThickness,
            "track_width" => Self::TrackWidth,
            "track_angle" => Self::TrackAngle,
            "track_segment_length" => Self::TrackSegmentLength,
            "annular_width" => Self::AnnularWidth,
            "connection_width" => Self::ConnectionWidth,
            "via_diameter" => Self::ViaDiameter,
            "via_dangling" => Self::ViaDangling,
            "zone_connection" => Self::ZoneConnection,
            "thermal_relief_gap" => Self::SpokeGap,
            "thermal_spoke_width" => Self::SpokeWidth,
            "min_resolved_spokes" => Self::MinimumSpokes,
            "solder_mask_expansion" => Self::MaskExpansion,
            "solder_mask_sliver" => Self::MaskSliver,
            "solder_paste_abs_margin" => Self::PasteMargin,
            "solder_paste_rel_margin" => Self::PasteRatio,
            "disallow" => Self::Disallow,
            "length" => Self::Length,
            "skew" => Self::Skew,
            "diff_pair_gap" => Self::PairGap,
            "diff_pair_uncoupled" => Self::PairUncoupled,
            "via_count" => Self::ViaCount,
            "physical_clearance" | "mechanical_clearance" => Self::PhysicalClearance,
            "physical_hole_clearance" | "mechanical_hole_clearance" => Self::PhysicalHoleClearance,
            "bridged_mask" => Self::BridgedMask,
            "assertion" => Self::Assertion,
            _ => return None,
        })
    }

    /// Whether it is a distance that must be kept between two things.
    pub(crate) fn is_distance(self) -> bool {
        matches!(
            self,
            Self::Clearance
                | Self::HoleClearance
                | Self::EdgeClearance
                | Self::CourtyardClearance
                | Self::SilkClearance
                | Self::PhysicalClearance
                | Self::PhysicalHoleClearance
        )
    }
}
