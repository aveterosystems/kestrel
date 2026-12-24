//! Every kind of finding, with its name in KiCad's files and how much it usually matters.
//!
//! The names and severities are those of KiCad: eeschema/erc/erc_item.cpp and
//! eeschema/erc/erc_settings.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::Severity::{self, Error, Ignore, Warning};

macro_rules! kinds {
    ($($kind:ident $key:literal $severity:ident $title:literal,)*) => {
        /// What can be wrong with a schematic.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Kind {
            $(#[doc = $title] $kind,)*
        }

        impl Kind {
            pub const ALL: &'static [Self] = &[$(Self::$kind,)*];

            /// The name in project files.
            pub fn key(self) -> &'static str {
                match self { $(Self::$kind => $key,)* }
            }

            /// A heading for findings of this kind.
            pub fn title(self) -> &'static str {
                match self { $(Self::$kind => $title,)* }
            }

            /// How much it matters unless the project says otherwise.
            pub fn usual(self) -> Severity {
                match self { $(Self::$kind => $severity,)* }
            }
        }
    };
}

kinds! {
    PinNotConnected "pin_not_connected" Error "Pin not connected",
    PinNotDriven "pin_not_driven" Error "Input without an output",
    PowerPinNotDriven "power_pin_not_driven" Error "Power input without a power output",
    NoConnectConnected "no_connect_connected" Warning "No-connect mark on something connected",
    NoConnectDangling "no_connect_dangling" Warning "No-connect mark on nothing",
    LabelDangling "label_dangling" Error "Label on nothing",
    IsolatedPinLabel "isolated_pin_label" Warning "Label that reaches only one pin",
    SingleGlobalLabel "single_global_label" Ignore "Global label used once",
    SameLocalGlobalLabel "same_local_global_label" Warning "Local and global label with one name",
    SameLocalGlobalPower "same_local_global_power" Warning "Local and global power symbol with one name",
    WireDangling "wire_dangling" Error "Wire that joins nothing",
    EndpointOffGrid "endpoint_off_grid" Warning "Pin or wire end off the grid",
    FourWayJunction "four_way_junction" Ignore "Four things joined at one point",
    LabelMultipleWires "label_multiple_wires" Warning "Label that joins several wires",
    UnconnectedWireEndpoint "unconnected_wire_endpoint" Warning "Wire with a loose end",
    DuplicateReference "duplicate_reference" Error "Reference used twice",
    PinToPin "pin_to_pin" Warning "Pins that should not meet",
    UnitValueMismatch "unit_value_mismatch" Error "Units of one part with different values",
    DifferentUnitFootprint "different_unit_footprint" Error "Units of one part with different footprints",
    DifferentUnitNet "different_unit_net" Error "Pin shared by units on different nets",
    DuplicateSheetNames "duplicate_sheet_names" Error "Sheets with one name",
    HierLabelMismatch "hier_label_mismatch" Error "Sheet pins and hierarchical labels that do not match",
    MultipleNetNames "multiple_net_names" Warning "Net with several names",
    BusToBusConflict "bus_to_bus_conflict" Error "Joined buses that share no nets",
    BusToNetConflict "bus_to_net_conflict" Error "Bus joined to a wire",
    NetNotBusMember "net_not_bus_member" Warning "Net on a bus that does not carry it",
    GroundPinNotGround "ground_pin_not_ground" Warning "Ground pin that is not on ground",
    StackedPinName "stacked_pin_name" Warning "Pin number that is not a list of pins",
    FieldNameWhitespace "field_name_whitespace" Warning "Field name with spaces around it",
    Unannotated "unannotated" Error "Part without a number",
    UnresolvedVariable "unresolved_variable" Error "Unknown text variable",
    UndefinedNetclass "undefined_netclass" Error "Unknown net class",
    SimulationModelIssue "simulation_model_issue" Ignore "Simulation model problem",
    SimilarLabels "similar_labels" Warning "Labels that differ only in capitals",
    SimilarPower "similar_power" Warning "Power symbols that differ only in capitals",
    SimilarLabelAndPower "similar_label_and_power" Warning "Label and power symbol that differ only in capitals",
    LibSymbolIssues "lib_symbol_issues" Warning "Symbol missing from its library",
    LibSymbolMismatch "lib_symbol_mismatch" Warning "Symbol that differs from its library",
    FootprintLinkIssues "footprint_link_issues" Warning "Footprint missing from its library",
    FootprintFilter "footprint_filter" Ignore "Footprint the symbol is not meant for",
    ExtraUnits "extra_units" Error "Unit that the symbol does not have",
    MissingUnit "missing_unit" Warning "Unit that is not placed",
    MissingInputPin "missing_input_pin" Warning "Inputs on a unit that is not placed",
    MissingBidiPin "missing_bidi_pin" Warning "Bidirectional pins on a unit that is not placed",
    MissingPowerPin "missing_power_pin" Error "Power inputs on a unit that is not placed",
    DuplicatePins "duplicate_pins" Error "Pins with one number on different nets",
    TextWarning "generic-warning" Warning "Warning written on the schematic",
    TextError "generic-error" Error "Error written on the schematic",
}

impl Kind {
    /// Whether the project may say how much it matters.
    pub fn adjustable(self) -> bool {
        !matches!(self, Self::DuplicatePins | Self::TextWarning | Self::TextError)
    }
}
