//! What each menu of the menu bar holds.

use crate::NAME;

/// The menu bar. An empty name is a line between groups.
pub(crate) const MENUS: [(&str, &[&str]); 10] = [
    (NAME, &["about", "", "looks", "keys", "script", "", "quit"]),
    (
        "File",
        &[
            "new", "open", "recent", "import", "", "save", "saveas", "savecopy", "compare", "", "export", "outputs",
            "bom", "csv", "image", "print",
        ],
    ),
    (
        "Edit",
        &[
            "undo",
            "redo",
            "",
            "cut",
            "copy",
            "paste",
            "pastemany",
            "duplicate",
            "delete",
            "",
            "all",
            "similar",
            "copper",
            "filter",
            "",
            "move",
            "rotate",
            "mirror",
            "mirrorup",
            "side",
            "lock",
            "group",
            "ungroup",
            "",
            "props",
            "find",
        ],
    ),
    (
        "View",
        &[
            "vsch", "vboard", "vsplit", "vtwin", "", "d2", "d3", "ortho", "bodies", "", "lall", "ldim", "lonly",
            "viewopts", "", "fit", "flip", "upsheet", "units",
        ],
    ),
    ("Place", PLACE_BOARD),
    (
        "Route",
        &[
            "route",
            "pair",
            "multi",
            "tune",
            "drag",
            "finish",
            "",
            "walk",
            "stopat",
            "mark",
            "push",
            "corners",
            "viakind",
            "follow",
            "",
            "fanout",
            "auto",
            "tidy",
            "stitch",
            "tear",
            "",
            "refill",
            "refillchosen",
            "autorefill",
            "stoprefill",
        ],
    ),
    (
        "Design",
        &[
            "nets",
            "toroute",
            "variants",
            "",
            "setup",
            "stack",
            "rules",
            "",
            "update",
            "back",
            "annotate",
            "dnp",
            "nobom",
            "nopos",
            "noboard",
            "rooms",
            "",
            "drc",
            "erc",
            "nextfound",
            "prevfound",
            "stopchecks",
            "",
            "library",
            "parts",
        ],
    ),
    (
        "Simulate",
        &[
            "simdrop",
            "simcurrent",
            "simheat",
            "simsig",
            "",
            "circuit",
            "crosstalk",
            "emc",
        ],
    ),
    (
        "Window",
        &[
            "lay-Standard",
            "lay-Routing",
            "lay-Review",
            "lay-Focus",
            "layout",
            "",
            "panel-layers",
            "panel-browse",
            "panel-props",
            "panel-history",
            "panel-tables",
            "panel-library",
            "",
            "sideleft",
            "sideright",
            "sidebottom",
            "bare",
            "window2",
        ],
    ),
    ("Help", &["find", "keys", "", "report", "about"]),
];

const PLACE_BOARD: &[&str] = &[
    "part",
    "via",
    "zone",
    "rulearea",
    "keepout",
    "",
    "text",
    "dim",
    "shape",
    "hole",
    "testpoint",
    "",
    "outline",
    "enclosure",
];

const PLACE_SCHEMATIC: &[&str] = &[
    "symbol", "power", "", "wire", "bus", "entry", "", "label", "global", "port", "nc", "", "sheet", "note",
];

/// What a menu holds in this view. Only Place changes, as boards and sheets hold different things.
pub(crate) fn menu_items(menu: usize, schematic: bool) -> &'static [&'static str] {
    if MENUS[menu].0 == "Place" && schematic {
        PLACE_SCHEMATIC
    } else {
        MENUS[menu].1
    }
}
