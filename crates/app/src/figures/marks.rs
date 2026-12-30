//! A small mark for each check, of what it looks for.

use ecad_check::{drc, erc};

use super::{Figure, Inks, NONE};
use crate::checks::Kind;

/// What a check looks for, as far as it can be drawn that small.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CheckMark {
    Gap,
    Crossing,
    Open,
    Via,
    Edge,
    Holes,
    Width,
    Parts,
    Area,
    Pad,
    Symbol,
    Length,
    Pair,
    Plane,
    Text,
    Library,
    Name,
}

/// The mark of a kind of finding.
pub(crate) fn mark_of(kind: Kind) -> CheckMark {
    match kind {
        Kind::Board(kind) => of_board(kind),
        Kind::Schematic(kind) => of_schematic(kind),
    }
}

fn of_board(kind: drc::Kind) -> CheckMark {
    use CheckMark::*;
    use drc::Kind as K;
    match kind {
        K::Unconnected | K::DanglingTrack => Open,
        K::Short | K::TracksCrossing => Crossing,
        K::Clearance | K::Creepage | K::HoleClearance | K::Crosstalk => Gap,
        K::EdgeClearance | K::InvalidOutline | K::SilkEdge | K::TextOnEdge => Edge,
        K::HoleToHole | K::HolesOnHoles | K::TestPointSpacing => Holes,
        K::TrackWidth | K::NeckDownLength | K::TrackAngle | K::TrackSegmentLength | K::ConnectionWidth => Width,
        K::StarvedThermal | K::IsolatedCopper | K::ZonesIntersect | K::CopperSliver | K::NotAllowed => Area,
        K::PadStack | K::PadStackInvalid | K::PadWithoutHole | K::ViaInPad | K::NoThermalVias => Pad,
        K::MaskBridge | K::UntestedNet => Pad,
        K::DanglingVia | K::AnnularWidth | K::HoleSize | K::ViaDiameter | K::MicroViaHoleSize | K::ViaCount => Via,
        K::ViaSpan | K::StackedMicrovias | K::AspectRatio | K::BackDrill => Via,
        K::PostMachinedLayer | K::OffCentreTrack => Via,
        K::CourtyardsOverlap | K::MissingCourtyard | K::MalformedCourtyard | K::DuplicateFootprints => Parts,
        K::PlatedHoleInCourtyard | K::PlainHoleInCourtyard | K::TestPointNearPart => Parts,
        K::Footprint | K::FootprintType => Parts,
        K::MissingFootprint | K::ExtraFootprint | K::NetConflict => Symbol,
        K::SymbolMismatch | K::FilterMismatch | K::FieldMismatch => Symbol,
        K::LibraryMissing | K::LibraryMismatch => Library,
        K::Length | K::MissingTuningProfile | K::TuningProfileTracks => Length,
        K::Skew | K::PairGap | K::PairUncoupled => Pair,
        K::ReferenceGap | K::ReferenceChange | K::DisabledLayer => Plane,
        K::SilkOverMask | K::SilkOverlap | K::TextHeight | K::TextThickness => Text,
        K::MirroredText | K::UnmirroredText | K::UnresolvedVariable => Text,
        K::Assertion | K::Warning | K::Error => Name,
    }
}

fn of_schematic(kind: erc::Kind) -> CheckMark {
    use CheckMark::*;
    use erc::Kind as K;
    match kind {
        K::PinNotConnected | K::NoConnectDangling | K::LabelDangling => Open,
        K::IsolatedPinLabel | K::WireDangling | K::UnconnectedWireEndpoint => Open,
        K::EndpointOffGrid => Open,
        K::PinNotDriven | K::PowerPinNotDriven | K::NoConnectConnected => Symbol,
        K::PinToPin | K::DifferentUnitNet | K::HierLabelMismatch => Symbol,
        K::GroundPinNotGround | K::DiodeAcrossSupply | K::DuplicatePins | K::StackedPinName => Symbol,
        K::SimulationModelIssue => Symbol,
        K::LabelMultipleWires | K::FourWayJunction | K::BusToBusConflict => Crossing,
        K::BusToNetConflict | K::NetNotBusMember => Crossing,
        K::SingleGlobalLabel | K::SameLocalGlobalLabel | K::SameLocalGlobalPower => Name,
        K::DuplicateSheetNames | K::MultipleNetNames | K::TextWarning | K::TextError | K::UndefinedNetclass => Name,
        K::SimilarLabels | K::SimilarPower | K::SimilarLabelAndPower => Name,
        K::DuplicateReference | K::UnitValueMismatch | K::DifferentUnitFootprint => Parts,
        K::Unannotated | K::ExtraUnits | K::MissingUnit => Parts,
        K::MissingInputPin | K::MissingBidiPin | K::MissingPowerPin => Parts,
        K::FieldNameWhitespace | K::UnresolvedVariable => Text,
        K::LibSymbolIssues | K::LibSymbolMismatch | K::FootprintLinkIssues => Library,
        K::FootprintFilter => Library,
    }
}

/// The mark, drawn over whatever is behind it.
pub(crate) fn check_mark(inks: &Inks, mark: CheckMark) -> Figure {
    let (copper, other, fault) = (inks.front, inks.back, inks.lit);
    let body = Some((1.5, inks.edge));
    let figure = Figure::on(inks, (24., 16.), NONE);
    match mark {
        CheckMark::Gap => figure
            .line("M2 3H22", 2., copper)
            .line("M2 13H22", 2., other)
            .line("M12 6V10", 2., fault),
        CheckMark::Crossing => figure.line("M2 3L22 13", 2., copper).line("M2 13L22 3", 2., other),
        CheckMark::Open => figure.line("M2 8H8M16 8H22", 2., copper).line("M11 8H13", 2., fault),
        CheckMark::Via => figure.ring((12., 8.), 6., 2., copper).ring((12., 8.), 3., 1.5, fault),
        CheckMark::Edge => figure
            .line("M21 1V15", 2., inks.edge)
            .line("M2 8H13", 2., copper)
            .line("M16 8H18", 2., fault),
        CheckMark::Holes => figure
            .ring((6., 8.), 4.5, 1.5, inks.edge)
            .ring((18., 8.), 4.5, 1.5, inks.edge)
            .line("M11.5 8H12.5", 2., fault),
        CheckMark::Width => {
            figure
                .line("M4 8H9", 6., copper)
                .line("M9 8H22", 2., copper)
                .line("M16 3V5M16 11V13", 1.5, fault)
        }
        CheckMark::Parts => figure
            .block((2., 2.), (12., 10.), 1., NONE, body)
            .block((10., 5.), (12., 9.), 1., NONE, body)
            .block((10., 5.), (4., 7.), 0., fault, None),
        CheckMark::Area => figure.block((2., 2.), (13., 12.), 1., copper.opacity(0.6), None).block(
            (17., 5.),
            (5., 5.),
            0.,
            NONE,
            Some((1.5, fault)),
        ),
        CheckMark::Pad => figure
            .block((4., 2.), (16., 12.), 1., copper, None)
            .line("M9 5L15 11M15 5L9 11", 1.5, fault),
        CheckMark::Symbol => {
            figure
                .line("M2 8H8M16 8H22", 1.5, inks.wire)
                .block((8., 3.), (8., 10.), 1., NONE, Some((1.5, inks.symbol)))
        }
        CheckMark::Length => figure.line("M2 12H6V4H10V12H14V4H18V12H22", 2., copper),
        CheckMark::Pair => figure.line("M2 4H22", 2., copper).line("M2 12H8L11 9H22", 2., other),
        CheckMark::Plane => figure
            .block((2., 9.), (8., 6.), 0., other, None)
            .block((14., 9.), (8., 6.), 0., other, None)
            .line("M2 4H22", 2., copper),
        CheckMark::Text => figure
            .line("M3 13L7 3L11 13M4.5 10H9.5", 1.5, inks.edge)
            .line("M14 8H22", 2., fault),
        CheckMark::Library => figure
            .block((4., 2.), (16., 12.), 1., NONE, body)
            .line("M8 2V14", 1.5, inks.edge)
            .line("M13 6H16M13 10H16", 1.5, fault),
        CheckMark::Name => figure.line("M3 3H16L21 8L16 13H3z", 1.5, inks.edge),
    }
}
