//! The kinds of finding by what they are about, for lists of them.
//!
//! The topics are those of KiCad's `pcbnew/drc/drc_item.cpp`, with our own kinds among them.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use super::Kind::{self, *};

/// Every kind whose severity a project can set, under the name of its topic.
pub const TOPICS: [(&str, &[Kind]); 6] = [
    (
        "Electrical",
        &[
            Unconnected,
            Short,
            TracksCrossing,
            Clearance,
            Creepage,
            DanglingVia,
            DanglingTrack,
            StarvedThermal,
            IsolatedCopper,
            ZonesIntersect,
        ],
    ),
    (
        "Manufacturing",
        &[
            EdgeClearance,
            HoleClearance,
            HoleToHole,
            HolesOnHoles,
            HoleSize,
            MicroViaHoleSize,
            ViaDiameter,
            AnnularWidth,
            ViaSpan,
            ViaInPad,
            NoThermalVias,
            StackedMicrovias,
            AspectRatio,
            BackDrill,
            PostMachinedLayer,
            TrackWidth,
            NeckDownLength,
            TrackAngle,
            TrackSegmentLength,
            OffCentreTrack,
            ConnectionWidth,
            CopperSliver,
            MaskBridge,
            InvalidOutline,
            DisabledLayer,
            NotAllowed,
        ],
    ),
    (
        "Parts",
        &[
            CourtyardsOverlap,
            MissingCourtyard,
            MalformedCourtyard,
            PlatedHoleInCourtyard,
            PlainHoleInCourtyard,
            PadStack,
            PadWithoutHole,
            Footprint,
            FootprintType,
            LibraryMissing,
            LibraryMismatch,
            UntestedNet,
            TestPointSpacing,
            TestPointNearPart,
        ],
    ),
    (
        "Match with the schematic",
        &[
            MissingFootprint,
            ExtraFootprint,
            DuplicateFootprints,
            NetConflict,
            SymbolMismatch,
            FieldMismatch,
            FilterMismatch,
        ],
    ),
    (
        "Signals",
        &[
            Length,
            Skew,
            ViaCount,
            PairGap,
            PairUncoupled,
            MissingTuningProfile,
            ReferenceGap,
            ReferenceChange,
            Crosstalk,
        ],
    ),
    (
        "Texts and silkscreen",
        &[
            SilkOverlap,
            SilkOverMask,
            SilkEdge,
            TextHeight,
            TextThickness,
            MirroredText,
            UnmirroredText,
            TextOnEdge,
            UnresolvedVariable,
        ],
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_one_topic() {
        // KiCad does not let a project change these: they are messages, or a pad that cannot be made.
        let fixed = [Assertion, Warning, Error, PadStackInvalid];
        for kind in Kind::ALL {
            let count = TOPICS.iter().flat_map(|topic| topic.1).filter(|k| *k == kind).count();
            let is_left_out = fixed.contains(kind) || Kind::NOT_BUILT.contains(kind);
            assert_eq!(count, usize::from(!is_left_out), "{kind:?}");
        }
    }
}
