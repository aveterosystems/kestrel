//! Every kind of finding, with its name in KiCad's files and how much it usually matters.
//!
//! The names and severities are those of KiCad, but for `DiodeAcrossSupply`, which it doesn't have: eeschema/erc/erc_item.cpp and
//! eeschema/erc/erc_settings.cpp.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use ecad_model::CheckSettings;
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
    PinNotDriven "pin_not_driven" Error "Input not driven",
    PowerPinNotDriven "power_pin_not_driven" Error "Power input not driven",
    NoConnectConnected "no_connect_connected" Warning "No-connect mark on a connected pin",
    NoConnectDangling "no_connect_dangling" Warning "Dangling no-connect mark",
    LabelDangling "label_dangling" Error "Unconnected label",
    IsolatedPinLabel "isolated_pin_label" Warning "Label connected to only one pin",
    SingleGlobalLabel "single_global_label" Ignore "Global label used once",
    SameLocalGlobalLabel "same_local_global_label" Warning "Local and global label share a name",
    SameLocalGlobalPower "same_local_global_power" Warning "Local and global power symbol share a name",
    WireDangling "wire_dangling" Error "Unconnected wire",
    EndpointOffGrid "endpoint_off_grid" Warning "Pin or wire end off grid",
    FourWayJunction "four_way_junction" Ignore "Four-way junction",
    LabelMultipleWires "label_multiple_wires" Warning "Label connects multiple wires",
    UnconnectedWireEndpoint "unconnected_wire_endpoint" Warning "Dangling wire end",
    DuplicateReference "duplicate_reference" Error "Duplicate reference",
    PinToPin "pin_to_pin" Warning "Conflicting pin types",
    UnitValueMismatch "unit_value_mismatch" Error "Units have different values",
    DifferentUnitFootprint "different_unit_footprint" Error "Units have different footprints",
    DifferentUnitNet "different_unit_net" Error "Shared pin on different nets",
    DuplicateSheetNames "duplicate_sheet_names" Error "Duplicate sheet name",
    HierLabelMismatch "hier_label_mismatch" Error "Sheet pins and hierarchical labels don't match",
    MultipleNetNames "multiple_net_names" Warning "Net has multiple names",
    BusToBusConflict "bus_to_bus_conflict" Error "Connected buses have no nets in common",
    BusToNetConflict "bus_to_net_conflict" Error "Bus connected to a wire",
    NetNotBusMember "net_not_bus_member" Warning "Net isn't part of the bus",
    GroundPinNotGround "ground_pin_not_ground" Warning "Ground pin not on ground",
    DiodeAcrossSupply "diode_across_supply" Error "Diode from supply to ground",
    StackedPinName "stacked_pin_name" Warning "Invalid stacked pin number",
    FieldNameWhitespace "field_name_whitespace" Warning "Field name has leading or trailing spaces",
    Unannotated "unannotated" Error "Part not numbered",
    UnresolvedVariable "unresolved_variable" Error "Unknown text variable",
    UndefinedNetclass "undefined_netclass" Error "Unknown net class",
    SimulationModelIssue "simulation_model_issue" Ignore "Simulation model problem",
    SimilarLabels "similar_labels" Warning "Labels differ only in case",
    SimilarPower "similar_power" Warning "Power symbols differ only in case",
    SimilarLabelAndPower "similar_label_and_power" Warning "Label and power symbol differ only in case",
    LibSymbolIssues "lib_symbol_issues" Warning "Symbol not found in library",
    LibSymbolMismatch "lib_symbol_mismatch" Warning "Symbol differs from library",
    FootprintLinkIssues "footprint_link_issues" Warning "Footprint not found in library",
    FootprintFilter "footprint_filter" Ignore "Footprint doesn't match symbol filters",
    ExtraUnits "extra_units" Error "Symbol doesn't have this unit",
    MissingUnit "missing_unit" Warning "Unit not placed",
    MissingInputPin "missing_input_pin" Warning "Unplaced unit has input pins",
    MissingBidiPin "missing_bidi_pin" Warning "Unplaced unit has bidirectional pins",
    MissingPowerPin "missing_power_pin" Error "Unplaced unit has power input pins",
    DuplicatePins "duplicate_pins" Error "Same pin number on different nets",
    TextWarning "generic-warning" Warning "Warning placed on the schematic",
    TextError "generic-error" Error "Error placed on the schematic",
}

impl Kind {
    /// Whether the project may say how much it matters.
    pub fn adjustable(self) -> bool {
        !matches!(self, Self::DuplicatePins | Self::TextWarning | Self::TextError)
    }

    /// How much it matters in a project.
    pub fn severity_in(self, checks: &CheckSettings) -> Severity {
        let own = checks.severities.get(self.key()).filter(|_| self.adjustable());
        own.copied().unwrap_or(self.usual())
    }
}
