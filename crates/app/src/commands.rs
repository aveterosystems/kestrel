//! The one list of commands. Menus, toolbar, palette, right-click menus and shortcuts all read it.

use crate::NAME;

/// Where a command applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Anywhere,
    Board,
    Schematic,
    ThreeD,
}

pub struct Command {
    pub id: &'static str,
    pub title: &'static str,
    /// Altium Designer's keys. `P T` means P, then T; `|` splits alternatives.
    pub keys: &'static str,
    pub place: Place,
    /// False until the part of the app that does it exists. Such commands show in grey.
    pub ready: bool,
    /// Left out of the palette, as other rows there do the same.
    pub hide: bool,
}

const fn cmd(id: &'static str, title: &'static str, keys: &'static str) -> Command {
    Command {
        id,
        title,
        keys,
        place: Place::Anywhere,
        ready: true,
        hide: false,
    }
}

impl Command {
    const fn board(self) -> Self {
        Self {
            place: Place::Board,
            ..self
        }
    }
    const fn sch(self) -> Self {
        Self {
            place: Place::Schematic,
            ..self
        }
    }
    const fn in_3d(self) -> Self {
        Self {
            place: Place::ThreeD,
            ..self
        }
    }
    const fn later(self) -> Self {
        Self { ready: false, ..self }
    }
    const fn quiet(self) -> Self {
        Self { hide: true, ..self }
    }

    /// Two commands can be asked for in the same place, so they cannot share keys.
    pub fn meets(&self, other: &Self) -> bool {
        self.place == Place::Anywhere || other.place == Place::Anywhere || self.place == other.place
    }
}

pub const COMMANDS: &[Command] = &[
    cmd("route", "Route a track", "P T|Ctrl+W").board().later(),
    cmd("pair", "Route a differential pair", "P I").board().later(),
    cmd("via", "Place a via", "P V").board().later(),
    cmd("part", "Place a part", "P C").board().later(),
    cmd("tune", "Tune track length", "U R").board().later(),
    cmd("symbol", "Place a part", "P P").sch().later(),
    cmd("power", "Power symbol", "P O").sch().later(),
    cmd("mirror", "Mirror left to right", "X").sch().later(),
    cmd("mirrorup", "Mirror top to bottom", "Y").sch().later(),
    cmd("cut", "Cut", "Ctrl+X").later(),
    cmd("copy", "Copy", "Ctrl+C").later(),
    cmd("paste", "Paste", "Ctrl+V").later(),
    cmd("update", "Update board from schematic", "D U").later(),
    cmd("select", "Select", ""),
    cmd("measure", "Measure", "Ctrl+M|R M").board(),
    cmd("find", "Search or run a command", "Ctrl+K").quiet(),
    cmd("jumppart", "Jump to a part", "J C"),
    cmd("jumpnet", "Jump to a net", "J N"),
    cmd("vsch", "Schematic", ""),
    cmd("vsplit", "Schematic and board", ""),
    cmd("vtwin", "Board in 2D and 3D", ""),
    cmd("vboard", "Board", ""),
    cmd("d2", "Show the board in 2D", "2"),
    cmd("d3", "Show the board in 3D", "3"),
    cmd("see-top", "3D: look from the top", "0").in_3d().later(),
    cmd("see-bottom", "3D: look from the bottom", "9").in_3d().later(),
    cmd("see-iso", "3D: look at an angle", "8").in_3d().later(),
    cmd("ortho", "3D: perspective", "").in_3d().later(),
    cmd("bodies", "3D: parts", "Shift+Z").in_3d().later(),
    cmd("fit", "Fit to view", "V F|Ctrl+PageDown|Home"),
    cmd("upsheet", "Go up a sheet", "Alt+Backspace").sch(),
    cmd("flip", "Flip the board", "V B|Ctrl+F").board(),
    cmd("viewopts", "What the board shows", "L").board(),
    cmd("filter", "What can be selected", "F12").board(),
    cmd("others", "Only this layer, dim others, or all", "Shift+S").board(),
    cmd("lall", "All layers", "").board().quiet(),
    cmd("ldim", "Dim other layers", "").board().quiet(),
    cmd("lonly", "Only this layer", "").board().quiet(),
    cmd("down", "Next layer", "+").board(),
    cmd("up", "Previous layer", "-").board(),
    cmd("rotate", "Rotate the selection", "Space").later(),
    cmd("rotateback", "Rotate the other way", "Shift+Space").later(),
    cmd("lock", "Lock or unlock the selected parts", "").board().later(),
    cmd("copper", "Select all copper on this net", "Ctrl+H").board().later(),
    cmd("similar", "Select similar objects", "Shift+F"),
    cmd("all", "Select everything the filter allows", "Ctrl+A")
        .board()
        .later(),
    cmd("delete", "Delete the selection", "Delete|Backspace").later(),
    cmd("props", "Edit properties", "F11"),
    cmd("al-left", "Align left", "Ctrl+Shift+L").later(),
    cmd("al-right", "Align right", "Ctrl+Shift+R").later(),
    cmd("al-top", "Align top", "Ctrl+Shift+T").later(),
    cmd("al-bottom", "Align bottom", "Ctrl+Shift+B").later(),
    cmd("al-centre", "Align centres", "").later(),
    cmd("al-middle", "Align middles", "").later(),
    cmd("al-across", "Space evenly across", "Ctrl+Shift+H").later(),
    cmd("al-down", "Space evenly down", "Ctrl+Shift+V").later(),
    cmd("undo", "Undo", "Ctrl+Z").later(),
    cmd("redo", "Redo", "Ctrl+Y|Ctrl+Shift+Z").later(),
    cmd("follow", "Tracks follow parts that move", "").later(),
    cmd("walk", "Walk around obstacles", "").later(),
    cmd("mark", "Go through and mark clashes", "").later(),
    cmd("drc", "Board checks", "T D"),
    cmd("erc", "Schematic checks", ""),
    cmd("nets", "Table of nets", ""),
    cmd("rules", "Rules", "D R"),
    cmd("zone", "Copper area", "P G").board().later(),
    cmd("rulearea", "Rule area", "").board().later(),
    cmd("side", "Move to the other side", "").board().later(),
    cmd("wire", "Wire", "P W").sch().later(),
    cmd("label", "Net label", "P N").sch().later(),
    cmd("nc", "No-connect mark", "").sch().later(),
    cmd("parts", "Table of parts", ""),
    cmd("tracks", "Table of tracks", ""),
    cmd("vias", "Table of vias", ""),
    cmd("stack", "Layer stack and impedance", "D K"),
    cmd("bom", "Bill of materials", "R I"),
    cmd("export", "Export files", "F F").later(),
    cmd("image", "Save a picture of the 3D view", "").in_3d().later(),
    cmd("simdrop", "Voltage drop", ""),
    cmd("simcurrent", "Current density", ""),
    cmd("simheat", "Heat", ""),
    cmd("simsig", "Signals", ""),
    cmd("units", "Switch units", "Q"),
    cmd("bare", "Hide both sides", "F4"),
    cmd("sideleft", "Left side", "Alt+1"),
    cmd("sideright", "Right side", "Alt+2"),
    cmd("layout", "Layouts and panels", ""),
    cmd("toolbar", "Choose toolbar tools", ""),
    cmd("lay-Standard", "Standard layout", ""),
    cmd("lay-Routing", "Routing layout", ""),
    cmd("lay-Review", "Review layout", ""),
    cmd("lay-Focus", "Focus layout", ""),
    cmd("panel-layers", "Layers panel", ""),
    cmd("panel-browse", "Nets and parts panel", ""),
    cmd("panel-props", "Properties panel", ""),
    cmd("panel-health", "Health panel", ""),
    cmd("panel-history", "History panel", ""),
    cmd("panel-tables", "Tables panel", ""),
    cmd("theme", "Switch between dark and light", ""),
    cmd("looks", "Colours and schemes", ""),
    cmd("keys", "Shortcuts", "?"),
    cmd("about", "About", ""),
    cmd("open", "Open", "Ctrl+O"),
    cmd("recent", "Open recent", "").quiet(),
    cmd("csv", "Save this table as CSV", ""),
    cmd("quit", "Quit", "Ctrl+Q").quiet(),
    cmd("new", "New project", "").later(),
    cmd("import", "Import from Altium, KiCad, OrCAD or Eagle", "").later(),
    cmd("save", "Save", "Ctrl+S").later(),
    cmd("saveas", "Save as", "").later(),
    cmd("compare", "Compare with an earlier version", "").later(),
    cmd("print", "Print", "").later(),
    cmd("outputs", "Output sets", "").later(),
    cmd("pastemany", "Paste as an array", "").later(),
    cmd("group", "Group", "").later(),
    cmd("keepout", "Keep-out area", "").later(),
    cmd("hole", "Mounting hole", "").later(),
    cmd("text", "Text", "").later(),
    cmd("dim", "Dimension", "").later(),
    cmd("shape", "Line or shape", "").later(),
    cmd("outline", "Board outline", "").later(),
    cmd("testpoint", "Test point", "").later(),
    cmd("stitch", "Via stitching", "").board().later(),
    cmd("multi", "Route several nets together", "").later(),
    cmd("fanout", "Fan out a part", "").later(),
    cmd("auto", "Route the selected nets", "").later(),
    cmd("tidy", "Tidy tracks", "").later(),
    cmd("tear", "Teardrops", "").later(),
    cmd("refill", "Refill copper areas", "").board().later(),
    cmd("push", "Push other tracks aside", "").later(),
    cmd("variants", "Variants", "").later(),
    cmd("rooms", "Repeat a layout", "").later(),
    cmd("back", "Update schematic from board", "").later(),
    cmd("annotate", "Number the parts", "").later(),
    cmd("library", "Libraries", "").later(),
    cmd("circuit", "Circuit simulation", "").later(),
    cmd("crosstalk", "Crosstalk", "").later(),
    cmd("emc", "Emissions", "").later(),
    cmd("enclosure", "Add an enclosure", "").board().later(),
    cmd("window2", "Move view to a new window", "").later(),
    cmd("script", "Scripts and plug-ins", "").later(),
    cmd("bus", "Bus", "P B").sch().later(),
    cmd("sheet", "Sheet", "P S").sch().later(),
];

pub fn index(id: &str) -> Option<usize> {
    COMMANDS.iter().position(|c| c.id == id)
}

/// The menu bar. An empty name is a line between groups.
pub const MENUS: [(&str, &[&str]); 10] = [
    (NAME, &["about", "", "looks", "keys", "script", "", "quit"]),
    (
        "File",
        &[
            "new", "open", "recent", "import", "", "save", "saveas", "compare", "", "export", "outputs", "bom", "csv",
            "image", "print",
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
            "delete",
            "",
            "all",
            "similar",
            "copper",
            "filter",
            "",
            "rotate",
            "mirror",
            "mirrorup",
            "side",
            "lock",
            "group",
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
            "route", "pair", "multi", "tune", "", "walk", "mark", "push", "follow", "", "fanout", "auto", "tidy",
            "refill", "stitch", "tear",
        ],
    ),
    (
        "Design",
        &[
            "nets", "rules", "stack", "variants", "", "update", "back", "annotate", "rooms", "", "drc", "erc", "",
            "library", "parts",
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
            "panel-health",
            "panel-history",
            "panel-tables",
            "",
            "sideleft",
            "sideright",
            "bare",
            "toolbar",
            "window2",
        ],
    ),
    ("Help", &["find", "keys", "about"]),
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
const PLACE_SCHEMATIC: &[&str] = &["symbol", "wire", "bus", "label", "power", "sheet", "nc", "", "text"];

/// What a menu holds in this view. Only Place changes, as boards and sheets hold different things.
pub fn menu_items(menu: usize, schematic: bool) -> &'static [&'static str] {
    if MENUS[menu].0 == "Place" && schematic {
        PLACE_SCHEMATIC
    } else {
        MENUS[menu].1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_menu_item_is_a_command_and_no_command_is_listed_twice() {
        let ids: BTreeSet<_> = COMMANDS.iter().map(|c| c.id).collect();
        assert_eq!(ids.len(), COMMANDS.len());
        for (i, (name, items)) in MENUS.iter().enumerate() {
            for id in items.iter().chain(menu_items(i, true)).filter(|i| !i.is_empty()) {
                assert!(ids.contains(id), "{name} lists {id}, which is not a command");
            }
        }
    }
}
