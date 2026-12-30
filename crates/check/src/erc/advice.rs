//! What to do about each kind of finding, in a sentence for whoever drew the schematic.

use super::Kind;

impl Kind {
    /// How it is put right. A kind with several ways has the usual one first.
    pub fn advice(self) -> &'static str {
        match self {
            Self::PinNotConnected => "Connect it, or mark it as no-connect.",
            Self::PinNotDriven => "Connect it to an output, or tie it high or low.",
            Self::PowerPinNotDriven => "Connect a power output, or add a power flag.",
            Self::NoConnectConnected => "Delete the mark, or disconnect the pin.",
            Self::NoConnectDangling => "Move it onto a pin, or delete it.",
            Self::LabelDangling => "Move it onto a wire or a pin, or delete it.",
            Self::IsolatedPinLabel => "Connect the other end, or delete the label.",
            Self::SingleGlobalLabel => "Use the label elsewhere too, or make it a local one.",
            Self::SameLocalGlobalLabel => "Rename one of them, or make both global.",
            Self::SameLocalGlobalPower => "Rename one of them, or make both global.",
            Self::WireDangling => "Connect it, or delete it.",
            Self::EndpointOffGrid => "Move it onto the 1.27 mm grid.",
            Self::FourWayJunction => "Offset one of the wires, so that only three meet.",
            Self::LabelMultipleWires => "Move it along one of the wires.",
            Self::UnconnectedWireEndpoint => "Connect the end, or shorten the wire.",
            Self::DuplicateReference => "Give one of the parts another number.",
            Self::PinToPin => "Separate the pins, or correct their types in the symbol.",
            Self::UnitValueMismatch => "Give all units of the part the same value.",
            Self::DifferentUnitFootprint => "Give all units of the part the same footprint.",
            Self::DifferentUnitNet => "Connect the pin to the same net on every unit.",
            Self::DuplicateSheetNames => "Rename one of the sheets.",
            Self::HierLabelMismatch => "Add the missing pin or label, or delete the other.",
            Self::MultipleNetNames => "Keep one of the names.",
            Self::BusToBusConflict => "Give both buses the same nets, or separate them.",
            Self::BusToNetConflict => "Use a bus entry between the wire and the bus.",
            Self::NetNotBusMember => "Rename the net or the bus.",
            Self::GroundPinNotGround => "Connect it to ground.",
            Self::DiodeAcrossSupply => "Turn the diode round, or connect it elsewhere.",
            Self::StackedPinName => "Correct the pin number in the symbol.",
            Self::FieldNameWhitespace => "Remove the spaces from the field's name.",
            Self::Unannotated => "Number the parts.",
            Self::UnresolvedVariable => "Correct its name, or define it in the project.",
            Self::UndefinedNetclass => "Add the class in Board setup, or correct its name.",
            Self::SimulationModelIssue => "Correct the simulation model of the part.",
            Self::SimilarLabels | Self::SimilarPower | Self::SimilarLabelAndPower => {
                "Spell both the same if they're one net."
            }
            Self::LibSymbolIssues | Self::FootprintLinkIssues => "Add the library to the project.",
            Self::LibSymbolMismatch => "Update it from the library.",
            Self::FootprintFilter => "Choose a footprint that the symbol allows.",
            Self::ExtraUnits => "Delete the unit, or choose one the part has.",
            Self::MissingUnit => "Place the missing unit.",
            Self::MissingInputPin | Self::MissingBidiPin | Self::MissingPowerPin => {
                "Place the missing unit, and connect its pins."
            }
            Self::DuplicatePins => "Connect both to the same net, or renumber one.",
            Self::TextWarning | Self::TextError => "Delete the text once it's settled.",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advice_fits_beside_the_pointer() {
        for kind in Kind::ALL {
            let advice = kind.advice();
            assert!(advice.ends_with('.') && advice.len() < 60, "{advice}");
        }
    }
}
