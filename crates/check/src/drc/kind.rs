//! Every kind of finding, with KiCad's key for it, which project files use, and KiCad's usual severity.
//!
//! The keys are from `pcbnew/drc/drc_item.cpp` and the severities from
//! `pcbnew/board_design_settings.cpp`. KiCad knows no via spans, vias in pads, stacks of microvias, aspect ratios, thermal vias,
//! return paths, crosstalk, back drills that do not fit, test points or how long a neck-down is, so those are our own.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{CheckSettings, Severity};

macro_rules! kinds {
    ($($name:ident $key:literal $severity:ident $title:literal),* $(,)?) => {
        /// What is wrong.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Kind {
            $(#[doc = $title] $name),*
        }

        impl Kind {
            pub const ALL: &'static [Self] = &[$(Self::$name),*];

            /// Those that nothing here looks for yet. [`left_out`](super::left_out()) has those that matter to a
            /// project.
            pub const NOT_BUILT: &'static [Self] = &[
                Self::TuningProfileTracks,
            ];

            /// KiCad's name for it, as in project files.
            pub fn key(self) -> &'static str {
                match self {
                    $(Self::$name => $key),*
                }
            }

            /// A sentence for the user.
            pub fn title(self) -> &'static str {
                match self {
                    $(Self::$name => $title),*
                }
            }

            /// How bad it is when the project does not say.
            pub fn usual_severity(self) -> Severity {
                match self {
                    $(Self::$name => Severity::$severity),*
                }
            }

            /// How bad it is in a project.
            pub fn severity_in(self, checks: &CheckSettings) -> Severity {
                checks.severities.get(self.key()).copied().unwrap_or(self.usual_severity())
            }
        }
    };
}

kinds! {
    Unconnected "unconnected_items" Error "Unconnected items",
    Short "shorting_items" Error "Short circuit",
    NotAllowed "items_not_allowed" Error "Item not allowed here",
    TextOnEdge "text_on_edge_cuts" Error "Text on the board outline layer",
    Clearance "clearance" Error "Copper clearance",
    Creepage "creepage" Error "Creepage distance",
    TracksCrossing "tracks_crossing" Error "Tracks crossing",
    EdgeClearance "copper_edge_clearance" Error "Copper too close to board edge",
    ZonesIntersect "zones_intersect" Error "Overlapping zones with the same priority",
    IsolatedCopper "isolated_copper" Warning "Isolated copper in zone",
    StarvedThermal "starved_thermal" Error "Not enough thermal relief spokes",
    DanglingVia "via_dangling" Warning "Via connected on fewer than two layers",
    DanglingTrack "track_dangling" Warning "Dangling track",
    HoleClearance "hole_clearance" Error "Hole too close to copper",
    HoleToHole "hole_to_hole" Warning "Holes too close together",
    HolesOnHoles "holes_co_located" Warning "Holes in the same position",
    ConnectionWidth "connection_width" Warning "Copper connection too narrow",
    TrackWidth "track_width" Error "Track width out of range",
    NeckDownLength "neck_down_length" Error "Neck-down too long",
    TrackAngle "track_angle" Error "Track angle out of range",
    TrackSegmentLength "track_segment_length" Error "Track segment length out of range",
    AnnularWidth "annular_width" Error "Annular ring out of range",
    HoleSize "drill_out_of_range" Error "Hole size out of range",
    ViaDiameter "via_diameter" Error "Via diameter out of range",
    PadStack "padstack" Warning "Questionable pad settings",
    PadStackInvalid "padstack_invalid" Error "Invalid pad",
    MicroViaHoleSize "microvia_drill_out_of_range" Error "Microvia hole size out of range",
    CourtyardsOverlap "courtyards_overlap" Error "Courtyards overlap",
    MissingCourtyard "missing_courtyard" Ignore "Missing courtyard",
    MalformedCourtyard "malformed_courtyard" Error "Courtyard outline not closed",
    PlatedHoleInCourtyard "pth_inside_courtyard" Error "Plated hole inside another courtyard",
    PlainHoleInCourtyard "npth_inside_courtyard" Error "Unplated hole inside another courtyard",
    DisabledLayer "item_on_disabled_layer" Error "Item on a disabled copper layer",
    InvalidOutline "invalid_outline" Error "Board outline not closed",
    DuplicateFootprints "duplicate_footprints" Warning "Duplicate footprints for one symbol",
    MissingFootprint "missing_footprint" Warning "Symbol without a footprint",
    ExtraFootprint "extra_footprint" Warning "Footprint without a symbol",
    NetConflict "net_conflict" Warning "Pad net differs from schematic",
    SymbolMismatch "footprint_symbol_mismatch" Warning "Footprint settings differ from symbol",
    FilterMismatch "footprint_filters_mismatch" Ignore "Footprint doesn't match symbol filters",
    FieldMismatch "footprint_symbol_field_mismatch" Warning "Footprint fields differ from symbol",
    LibraryMissing "lib_footprint_issues" Warning "Footprint not found in library",
    LibraryMismatch "lib_footprint_mismatch" Warning "Footprint differs from library",
    UnresolvedVariable "unresolved_variable" Error "Unknown text variable",
    Assertion "assertion_failure" Error "Custom rule violation",
    Warning "generic_warning" Error "Warning placed on the board",
    Error "generic_error" Error "Error placed on the board",
    CopperSliver "copper_sliver" Warning "Copper sliver",
    MaskBridge "solder_mask_bridge" Error "Solder mask opening exposes two nets",
    SilkOverMask "silk_over_copper" Warning "Silkscreen clipped by solder mask",
    SilkEdge "silk_edge_clearance" Warning "Silkscreen clipped by board edge",
    SilkOverlap "silk_overlap" Warning "Silkscreen clearance",
    TextHeight "text_height" Warning "Text height out of range",
    TextThickness "text_thickness" Warning "Text thickness out of range",
    Length "length_out_of_range" Error "Net length out of range",
    Skew "skew_out_of_range" Error "Length mismatch (skew) out of range",
    ViaCount "too_many_vias" Error "Via count out of range",
    PairGap "diff_pair_gap_out_of_range" Error "Differential pair gap out of range",
    PairUncoupled "diff_pair_uncoupled_length_too_long" Error "Differential pair uncoupled for too long",
    Footprint "footprint" Error "Footprint error",
    FootprintType "footprint_type_mismatch" Ignore "Footprint type doesn't match its pads",
    PadWithoutHole "through_hole_pad_without_hole" Error "Through-hole pad without a hole",
    MirroredText "mirrored_text_on_front_layer" Warning "Mirrored text on front layer",
    UnmirroredText "nonmirrored_text_on_back_layer" Warning "Text on back layer isn't mirrored",
    MissingTuningProfile "missing_tuning_profile" Warning "Net class uses a missing tuning profile",
    TuningProfileTracks "tuning_profile_track_geometries" Ignore "Track doesn't match its tuning profile",
    PostMachinedLayer "track_on_post_machined_layer" Error "Track connects to a via at a removed ring",
    ViaSpan "via_span" Error "Via span not allowed",
    ViaInPad "via_in_pad" Error "Via-in-pad not allowed",
    NoThermalVias "pad_without_thermal_vias" Warning "No thermal vias in exposed pad",
    StackedMicrovias "microvia_stack" Error "Too many stacked microvias",
    AspectRatio "via_aspect_ratio" Error "Via aspect ratio too high",
    OffCentreTrack "track_not_centered_on_via" Ignore "Track not centred on via",
    ReferenceGap "reference_plane_gap" Warning "Track crosses a gap in its plane",
    ReferenceChange "reference_plane_change" Warning "No nearby return path at layer change",
    Crosstalk "crosstalk" Warning "Crosstalk over the limit",
    BackDrill "backdrill_out_of_stack" Error "Invalid back drill",
    UntestedNet "net_without_test_point" Warning "Net without a test point",
    TestPointSpacing "test_point_spacing" Warning "Test points too close together",
    TestPointNearPart "test_point_near_part" Warning "Test point too close to a part",
}
