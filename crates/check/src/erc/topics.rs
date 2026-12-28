//! The kinds of finding by what they are about, for lists of them.
//!
//! The topics are those of KiCad's `eeschema/erc/erc_item.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use super::Kind::{self, *};

/// Every kind whose severity a project can set, under the name of its topic.
pub const TOPICS: [(&str, &[Kind]); 3] = [
    (
        "Connections",
        &[
            PinNotConnected,
            PinNotDriven,
            PowerPinNotDriven,
            NoConnectConnected,
            NoConnectDangling,
            LabelDangling,
            IsolatedPinLabel,
            SingleGlobalLabel,
            SameLocalGlobalLabel,
            SameLocalGlobalPower,
            WireDangling,
            UnconnectedWireEndpoint,
            LabelMultipleWires,
            FourWayJunction,
            EndpointOffGrid,
        ],
    ),
    (
        "Conflicts",
        &[
            PinToPin,
            DuplicateReference,
            UnitValueMismatch,
            DifferentUnitFootprint,
            DifferentUnitNet,
            DuplicateSheetNames,
            HierLabelMismatch,
            MultipleNetNames,
            BusToBusConflict,
            BusToNetConflict,
            NetNotBusMember,
            GroundPinNotGround,
            DiodeAcrossSupply,
        ],
    ),
    (
        "Other",
        &[
            Unannotated,
            ExtraUnits,
            MissingUnit,
            MissingInputPin,
            MissingBidiPin,
            MissingPowerPin,
            StackedPinName,
            FieldNameWhitespace,
            UnresolvedVariable,
            UndefinedNetclass,
            SimilarLabels,
            SimilarPower,
            SimilarLabelAndPower,
            LibSymbolIssues,
            LibSymbolMismatch,
            FootprintLinkIssues,
            FootprintFilter,
        ],
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_one_topic() {
        for kind in Kind::ALL {
            let count = TOPICS.iter().flat_map(|topic| topic.1).filter(|k| *k == kind).count();
            // Nothing looks for problems of simulation models yet.
            let is_listed = kind.adjustable() && *kind != SimulationModelIssue;
            assert_eq!(count, usize::from(is_listed), "{kind:?}");
        }
    }
}
