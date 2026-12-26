//! Where our electrical findings differ from those of KiCad 10.0.0, how many there are, and why.
//!
//! We follow the tip of KiCad's branch 10.0, and the program at hand is the first release of it.

const SPLIT: &str = "10.0.0 takes a net inside a bus for another net than the one outside, mended after it";
const SUMS: &str = "10.0.0 does not work out sums in names, mended after it";
const FIRST_SHEET: &str = "10.0.0 tells it of the first of several sheets of one file only";
const UNNUMBERED: &str = "in 10.0.0 pins of parts without a number name no net, mended after it (issue 25086)";
const NOT_RUN: &str = "the command line does not look at the numbers of parts";
const BRIDGE: &str = "10.0.0 calls a label dangling when it joins several pins of sheets, mended after it";
const FIELDS: &str = "10.0.0 compares the places of fields, given up after it";
const OLD_ARCS: &str = "arcs given by angles are rounded otherwise, by less than a micrometre";
const OLD_LIBRARY: &str = "we do not read libraries in the format before KiCad 6";
const GROUNDS: &str = "EARTH and VSS became ground names after 10.0.0";
const POWER: &str = "10.0.0 does not count power symbols among the labels";
const ACCEPTED: &str = "accepted in the project file, with a place or item that is no longer there";
const ON_SHEETS: &str = "10.0.0 looks for no-connect marks on links between sheets, given up after it";
const MARKERS: &str = "10.0.0 looks for ERC_WARNING and ERC_ERROR only at the start of a text";
const AS_FAR: &str = "10.0.0 loses it for being as far from the corner as one that only it finds";
const NO_DATASHEET: &str = "we read the data sheet ~ as none, and KiCad takes it for a text";
const FORGOTTEN: &str = "KiCad forgets a no-connect mark when it joins two parts of a net";
const RENAMED: &str = "10.0.0 calls it footprint_link_issues, which this project ignores";
const SPICE: &str = "we do not read simulation models";

/// The sign says who alone found it: `+` for us, `-` for KiCad.
const KNOWN: &[(char, &str, &str, usize, &str)] = &[
    (
        '+',
        "different_unit_net",
        "netlists/complex_hierarchy_shared/complex_hierarchy",
        6,
        UNNUMBERED,
    ),
    (
        '+',
        "different_unit_net",
        "netlists/test_multiunit_reannotate_5/test_multiunit_reannotate_5",
        1,
        UNNUMBERED,
    ),
    (
        '+',
        "duplicate_reference",
        "netlists/test_multiunit_reannotate_5/test_multiunit_reannotate_5",
        3,
        NOT_RUN,
    ),
    ('+', "endpoint_off_grid", "vme-wren/vme-wren", 1, AS_FAR),
    ('+', "footprint_filter", "issue24037/issue24037", 1, RENAMED),
    (
        '+',
        "footprint_filter",
        "netlists/complex_hierarchy_shared/complex_hierarchy",
        1,
        AS_FAR,
    ),
    ('+', "generic-error", "issue24442", 1, MARKERS),
    ('+', "generic-warning", "issue24442", 1, MARKERS),
    (
        '+',
        "ground_pin_not_ground",
        "netlists/noconnects/noconnects",
        1,
        GROUNDS,
    ),
    ('+', "label_dangling", "issue25406/issue25406", 4, SPLIT),
    (
        '+',
        "lib_symbol_issues",
        "netlists/complex_hierarchy_shared/complex_hierarchy",
        1,
        AS_FAR,
    ),
    (
        '+',
        "net_not_bus_member",
        "jetson-agx-thor-baseboard/usb",
        3,
        UNNUMBERED,
    ),
    ('+', "no_connect_connected", "cm5_minima/CM5_MINIMA_3", 1, FORGOTTEN),
    ('+', "pin_not_connected", "jetson-agx-thor-baseboard/usb", 1, UNNUMBERED),
    ('+', "pin_not_driven", "netlists/issue16915/issue16915", 2, UNNUMBERED),
    (
        '+',
        "pin_not_driven",
        "netlists/test_multiunit_reannotate_4/test_multiunit_reannotate_4",
        2,
        UNNUMBERED,
    ),
    (
        '+',
        "power_pin_not_driven",
        "netlists/issue16915/issue16915",
        2,
        UNNUMBERED,
    ),
    ('+', "same_local_global_label", "openair-max/One-Air-Max", 1, POWER),
    (
        '+',
        "same_local_global_label",
        "royalblue54L_feather/RoyalBlue54L-Feather",
        1,
        POWER,
    ),
    ('+', "same_local_global_label", "issue16897", 1, POWER),
    ('+', "same_local_global_power", "same_local_global_power", 2, POWER),
    ('+', "unannotated", "issue25086_unannotated_pins", 4, NOT_RUN),
    ('+', "unannotated", "issue25112/issue25112", 1, NOT_RUN),
    (
        '+',
        "unannotated",
        "netlists/complex_hierarchy_shared/ampli_ht/ampli_ht",
        8,
        NOT_RUN,
    ),
    (
        '+',
        "unannotated",
        "netlists/complex_hierarchy_shared/complex_hierarchy",
        59,
        NOT_RUN,
    ),
    ('+', "unannotated", "netlists/issue16915/issue16915", 3, NOT_RUN),
    (
        '+',
        "unannotated",
        "netlists/test_multiunit_reannotate_4/test_multiunit_reannotate_4",
        1,
        NOT_RUN,
    ),
    ('-', "ground_pin_not_ground", "ground_pin_test_earth", 1, GROUNDS),
    ('-', "ground_pin_not_ground", "issue25943/issue25943", 1, GROUNDS),
    ('-', "hier_label_mismatch", "issue24044/issue24044", 8, SUMS),
    (
        '-',
        "isolated_pin_label",
        "jetson-agx-thor-baseboard/jetson-agx-thor-baseboard",
        162,
        SPLIT,
    ),
    (
        '-',
        "isolated_pin_label",
        "royalblue54L_feather/RoyalBlue54L-Feather",
        4,
        SPLIT,
    ),
    ('-', "isolated_pin_label", "issue23719/issue23719", 1, SPLIT),
    ('-', "isolated_pin_label", "issue23840/BusAndVectors", 16, SPLIT),
    ('-', "isolated_pin_label", "issue24044/issue24044", 2, SUMS),
    ('-', "isolated_pin_label", "issue25406/issue25406", 7, SPLIT),
    ('-', "label_dangling", "video/video", 117, BRIDGE),
    ('-', "label_dangling", "vme-wren/vme-wren", 49, BRIDGE),
    ('-', "label_dangling", "issue19951/issue19951", 1, SPLIT),
    (
        '-',
        "label_dangling",
        "netlists/test_hier_renaming/test_hier_renaming",
        16,
        BRIDGE,
    ),
    ('-', "label_dangling", "netlists/video/video", 117, BRIDGE),
    ('-', "lib_symbol_mismatch", "simulation/class-d/Class-D", 15, FIELDS),
    (
        '-',
        "lib_symbol_mismatch",
        "simulation/gain_control/mult_vca810",
        2,
        FIELDS,
    ),
    (
        '-',
        "lib_symbol_mismatch",
        "simulation/generic_models/generic_opamp_bip",
        2,
        FIELDS,
    ),
    ('-', "lib_symbol_mismatch", "simulation/ibis/ibis", 6, FIELDS),
    (
        '-',
        "lib_symbol_mismatch",
        "simulation/power_supplies/LM317_power_supply/power_supply",
        1,
        NO_DATASHEET,
    ),
    (
        '-',
        "lib_symbol_mismatch",
        "simulation/power_supplies/buck_conv/buck_conv",
        1,
        FIELDS,
    ),
    (
        '-',
        "lib_symbol_mismatch",
        "simulation/power_supplies/hv_converter/hv_converter",
        2,
        FIELDS,
    ),
    (
        '-',
        "lib_symbol_mismatch",
        "simulation/power_supplies/royer/royer1",
        2,
        FIELDS,
    ),
    ('-', "lib_symbol_mismatch", "simulation/q17/Q17ng", 2, FIELDS),
    ('-', "lib_symbol_mismatch", "issue12814", 3, FIELDS),
    ('-', "lib_symbol_mismatch", "issue13112", 7, FIELDS),
    ('-', "lib_symbol_mismatch", "issue13162", 2, FIELDS),
    ('-', "lib_symbol_mismatch", "issue16538/issue16538", 1, FIELDS),
    ('-', "lib_symbol_mismatch", "issue22371/issue22371", 5, OLD_LIBRARY),
    ('-', "lib_symbol_mismatch", "issue25943/issue25943", 2, ACCEPTED),
    (
        '-',
        "lib_symbol_mismatch",
        "netlists/complex_hierarchy/complex_hierarchy",
        74,
        OLD_LIBRARY,
    ),
    (
        '-',
        "lib_symbol_mismatch",
        "spice_netlists/legacy_sources/legacy_sources",
        6,
        OLD_ARCS,
    ),
    (
        '-',
        "net_not_bus_member",
        "jetson-agx-thor-baseboard/jetson-agx-thor-baseboard",
        132,
        SPLIT,
    ),
    (
        '-',
        "net_not_bus_member",
        "royalblue54L_feather/RoyalBlue54L-Feather",
        3,
        SPLIT,
    ),
    ('-', "net_not_bus_member", "issue21798/issue21798", 2, SPLIT),
    ('-', "no_connect_connected", "issue24201/issue24201", 1, ON_SHEETS),
    (
        '-',
        "no_connect_connected",
        "netlists/test_hier_no_connect/test_hier_no_connect",
        1,
        ON_SHEETS,
    ),
    ('-', "pin_not_connected", "issue22371/issue22371", 2, ACCEPTED),
    (
        '-',
        "pin_not_driven",
        "jetson-agx-thor-baseboard/jetson-agx-thor-baseboard",
        20,
        SPLIT,
    ),
    ('+', "undefined_netclass", "issue23962/issue23962", 24, FIRST_SHEET),
    ('-', "wire_dangling", "jetson-agx-thor-baseboard/usb", 56, UNNUMBERED),
    ('-', "wire_dangling", "vme-wren/front-panel-io", 32, UNNUMBERED),
    ('-', "wire_dangling", "issue25086_unannotated_pins", 2, UNNUMBERED),
    (
        '-',
        "wire_dangling",
        "netlists/complex_hierarchy_shared/ampli_ht/ampli_ht",
        3,
        UNNUMBERED,
    ),
    (
        '-',
        "wire_dangling",
        "netlists/complex_hierarchy_shared/complex_hierarchy",
        32,
        UNNUMBERED,
    ),
    ('-', "simulation_model_issue", "simulation/q17/Q17ng", 22, SPICE),
    ('-', "simulation_model_issue", "spice_netlists/chirp/chirp", 1, SPICE),
    (
        '-',
        "simulation_model_issue",
        "spice_netlists/instance_params/instance_params",
        38,
        SPICE,
    ),
];

/// Whether this many findings of a kind in a project are the known difference.
pub fn is_known((sign, kind, project): &(char, String, String), count: usize) -> bool {
    let project = project.trim_end_matches(".kicad_sch").trim_start_matches("demos/");
    let project = project.trim_start_matches("qa/data/eeschema/");
    KNOWN
        .iter()
        .any(|k| (k.0, k.1, k.2, k.3) == (*sign, kind.as_str(), project, count))
}
