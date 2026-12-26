//! Every kind of finding, with KiCad's key for it, which project files use, and KiCad's usual severity.
//!
//! The keys are from `pcbnew/drc/drc_item.cpp` and the severities from
//! `pcbnew/board_design_settings.cpp`. KiCad knows no via spans, vias in pads, stacks of microvias, aspect ratios,
//! return paths, crosstalk, back drills that do not fit or test points, so those are our own.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::Severity;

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
        }
    };
}

kinds! {
    Unconnected "unconnected_items" Error "Things of one net are not joined",
    Short "shorting_items" Error "Two nets touch",
    NotAllowed "items_not_allowed" Error "Something is where a rule forbids it",
    TextOnEdge "text_on_edge_cuts" Error "Text on the layer of the board outline",
    Clearance "clearance" Error "Copper is too close to other copper",
    Creepage "creepage" Error "The way along the surface is too short",
    TracksCrossing "tracks_crossing" Error "Tracks of two nets cross",
    EdgeClearance "copper_edge_clearance" Error "Copper is too close to the edge of the board",
    ZonesIntersect "zones_intersect" Error "Zones of one net overlap with the same priority",
    IsolatedCopper "isolated_copper" Warning "Zone copper is joined to nothing",
    StarvedThermal "starved_thermal" Error "Too few spokes join a pad to its zone",
    DanglingVia "via_dangling" Warning "A via is joined on one layer at most",
    DanglingTrack "track_dangling" Warning "A track ends nowhere",
    HoleClearance "hole_clearance" Error "A hole is too close to copper",
    HoleToHole "hole_to_hole" Warning "Two holes are too close",
    HolesOnHoles "holes_co_located" Warning "Two holes are in the same place",
    ConnectionWidth "connection_width" Warning "Copper is too narrow to join its net",
    TrackWidth "track_width" Error "A track is too narrow or too wide",
    TrackAngle "track_angle" Error "Two tracks meet at a bad angle",
    TrackSegmentLength "track_segment_length" Error "A piece of track is too short or too long",
    AnnularWidth "annular_width" Error "The ring of copper round a hole is too narrow or too wide",
    HoleSize "drill_out_of_range" Error "A hole is too small or too large",
    ViaDiameter "via_diameter" Error "A via is too small or too large",
    PadStack "padstack" Warning "A pad has questionable settings",
    PadStackInvalid "padstack_invalid" Error "A pad cannot be made as it is",
    MicroViaHoleSize "microvia_drill_out_of_range" Error "The hole of a microvia is too small or too large",
    CourtyardsOverlap "courtyards_overlap" Error "Two footprints are too close",
    MissingCourtyard "missing_courtyard" Ignore "A footprint has no courtyard",
    MalformedCourtyard "malformed_courtyard" Error "The outline of a courtyard is not closed",
    PlatedHoleInCourtyard "pth_inside_courtyard" Error "A plated hole is in the courtyard of another footprint",
    PlainHoleInCourtyard "npth_inside_courtyard" Error "A hole is in the courtyard of another footprint",
    DisabledLayer "item_on_disabled_layer" Error "Something is on a copper layer that is switched off",
    InvalidOutline "invalid_outline" Error "The outline of the board is not closed",
    DuplicateFootprints "duplicate_footprints" Warning "Two footprints are for one symbol",
    MissingFootprint "missing_footprint" Warning "A symbol has no footprint",
    ExtraFootprint "extra_footprint" Warning "A footprint has no symbol",
    NetConflict "net_conflict" Warning "A pad is on another net than its pin",
    SymbolMismatch "footprint_symbol_mismatch" Warning "A footprint and its symbol have different settings",
    FilterMismatch "footprint_filters_mismatch" Ignore "A footprint is not one its symbol asks for",
    FieldMismatch "footprint_symbol_field_mismatch" Warning "A footprint and its symbol have different fields",
    LibraryMissing "lib_footprint_issues" Warning "A footprint is not in its library",
    LibraryMismatch "lib_footprint_mismatch" Warning "A footprint differs from the one in its library",
    UnresolvedVariable "unresolved_variable" Error "A text has a variable that is not known",
    Assertion "assertion_failure" Error "A custom rule does not hold",
    Warning "generic_warning" Error "A warning written on the board",
    Error "generic_error" Error "An error written on the board",
    CopperSliver "copper_sliver" Warning "Copper ends in a thin point",
    MaskBridge "solder_mask_bridge" Error "An opening in the solder mask bares two nets",
    SilkOverMask "silk_over_copper" Warning "Silkscreen is cut off by an opening in the solder mask",
    SilkEdge "silk_edge_clearance" Warning "Silkscreen is cut off by the edge of the board",
    SilkOverlap "silk_overlap" Warning "Silkscreen is too close to something else",
    TextHeight "text_height" Warning "Text is too small or too large",
    TextThickness "text_thickness" Warning "Text is too thin or too thick",
    Length "length_out_of_range" Error "A net is too short or too long",
    Skew "skew_out_of_range" Error "Nets that belong together differ too much in length",
    ViaCount "too_many_vias" Error "A net has too many or too few vias",
    PairGap "diff_pair_gap_out_of_range" Error "The two tracks of a pair are too close or too far apart",
    PairUncoupled "diff_pair_uncoupled_length_too_long" Error "A pair runs apart for too long",
    Footprint "footprint" Error "A footprint has a mistake",
    FootprintType "footprint_type_mismatch" Ignore "The type of a footprint does not fit its pads",
    PadWithoutHole "through_hole_pad_without_hole" Error "A through-hole pad has no hole",
    MirroredText "mirrored_text_on_front_layer" Warning "Text on the front is mirrored",
    UnmirroredText "nonmirrored_text_on_back_layer" Warning "Text on the back is not mirrored",
    MissingTuningProfile "missing_tuning_profile" Warning "A net class names a tuning profile that does not exist",
    TuningProfileTracks "tuning_profile_track_geometries" Ignore "A track does not fit its tuning profile",
    PostMachinedLayer "track_on_post_machined_layer" Error "A track joins a via where its ring is machined away",
    ViaSpan "via_span" Error "A via spans the wrong layers",
    ViaInPad "via_in_pad" Error "A via is in a pad where the board does not allow it",
    StackedMicrovias "microvia_stack" Error "Too many microvias stand on each other",
    AspectRatio "via_aspect_ratio" Error "A via's hole is too deep for its width",
    OffCentreTrack "track_not_centered_on_via" Ignore "A track does not end in the middle of a via",
    ReferenceGap "reference_plane_gap" Warning "A track runs over a gap in its plane",
    ReferenceChange "reference_plane_change" Warning "A signal changes plane with no way back near",
    Crosstalk "crosstalk" Warning "Crosstalk from a net beside it is over the limit",
    BackDrill "backdrill_out_of_stack" Error "A back drill does not fit its hole or the stack",
    UntestedNet "net_without_test_point" Warning "A net has no test point",
    TestPointSpacing "test_point_spacing" Warning "Test points are too close together for probes",
    TestPointNearPart "test_point_near_part" Warning "A test point is too close to a part for a probe",
}
