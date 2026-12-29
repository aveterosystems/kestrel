//! The commands that belong together, under the same names on the toolbar and in right-click menus.

/// Commands by their ids. An empty one is a line between groups.
pub(crate) type Ids = &'static [&'static str];

/// A button of the toolbar: a tool, with others behind it that do a like job.
#[derive(Clone, Copy)]
pub(crate) struct Tools {
    pub name: &'static str,
    /// The first is the tool it holds until another one is used.
    pub ids: Ids,
}

impl Tools {
    pub(crate) const fn new(name: &'static str, ids: Ids) -> Self {
        Self { name, ids }
    }

    /// What the settings know it by.
    pub(crate) fn key(&self) -> &'static str {
        self.ids[0]
    }

    pub(crate) fn has(&self, id: &str) -> bool {
        self.ids.contains(&id)
    }
}

pub(crate) const BOARD_TOOLS: &[Tools] = &[
    Tools::new(
        "Select",
        &["select", "", "similar", "copper", "wholenet", "onlayer", "all"],
    ),
    Tools::new("Route", ROUTE),
    Tools::new("Via", &["via"]),
    Tools::new("Copper", &["zone", "rulearea", "keepout", "", "stitch", "shield"]),
    Tools::new("Part", &["part", "partroom"]),
    Tools::new("Draw", &["text", "shape", "dim", "outline", "", "hole", "testpoint"]),
    Tools::new("Measure", &["measure"]),
];

pub(crate) const SHEET_TOOLS: &[Tools] = &[
    Tools::new("Select", &["select", "", "similar", "wholenet", "all"]),
    Tools::new("Wire", WIRE),
    Tools::new("Label", LABEL),
    Tools::new("Part", &["symbol", "placeblock"]),
    Tools::new("Power", &["power"]),
    Tools::new("No-connect", &["nc"]),
    Tools::new("Sheet", &["sheet"]),
    Tools::new("Draw", &["note", "textbox", "sheetshape", "picture", "table"]),
];

pub(crate) const ROUTE: Ids = &[
    "route", "pair", "multi", "tune", "drag", "", "fanout", "auto", "unroute",
];
pub(crate) const WIRE: Ids = &["wire", "bus", "entry", "", "breakwire"];
pub(crate) const LABEL: Ids = &["label", "global", "port"];

pub(crate) const PLACE_ON_BOARD: Ids = &[
    "part",
    "via",
    "zone",
    "text",
    "shape",
    "dim",
    "hole",
    "testpoint",
    "",
    "rulearea",
    "keepout",
    "outline",
];
pub(crate) const PLACE_ON_SHEET: Ids = &[
    "symbol",
    "placeblock",
    "power",
    "nc",
    "sheet",
    "note",
    "textbox",
    "sheetshape",
    "picture",
    "table",
];

pub(crate) const SELECT: Ids = &["similar", "copper", "wholenet", "onlayer", "all"];

pub(crate) const VIEW_OF_BOARD: Ids = &["fit", "flip", "d3", "", "viewopts", "filter"];
pub(crate) const VIEW_OF_SHEET: Ids = &["fit", "upsheet", "letters"];

pub(crate) const MOVE: Ids = &["move", "rotate", "mirror", "mirrorup", "side", "lock"];

pub(crate) const ARRANGE: Ids = &[
    "al-left",
    "al-centre",
    "al-right",
    "al-top",
    "al-middle",
    "al-bottom",
    "al-across",
    "al-down",
    "",
    "group",
    "ungroup",
    "",
    "arrange",
    "frameblock",
    "names",
    "silkscreen",
    "replicate",
    "layoutblock",
    "gather",
    "placeparts",
    "partroom",
    "autoplace",
];
pub(crate) const ASSEMBLY: Ids = &["dnp", "nobom", "nopos", "noboard"];
pub(crate) const IN_LIBRARY: Ids = &["editfp", "editsym"];
pub(crate) const DATASHEET: Ids = &["datasheet", "adddatasheet"];
/// For one copper area, whose menu is otherwise that of the board it covers.
pub(crate) const AREA: Ids = &[
    "refillchosen",
    "refill",
    "",
    "move",
    "lock",
    "copy",
    "delete",
    "",
    "props",
];

/// What a command is called among others of its kind, where its full title would say the same again.
pub(crate) fn short_name(id: &str) -> Option<&'static str> {
    Some(match id {
        "route" => "Track",
        "pair" => "Differential pair",
        "multi" => "Several nets together",
        "tune" => "Tune length",
        "drag" => "Drag track, via or part",
        "auto" => "Route nets automatically",
        "via" => "Via",
        "part" | "symbol" => "Part",
        "keepout" => "Keep-out",
        "partroom" => "Room for parts",
        "nc" => "No-connect",
        "note" => "Text",
        "textbox" => "Text box",
        "sheetshape" => "Line or shape",
        "picture" => "Picture",
        "table" => "Table",
        "placeblock" => "Block",
        "similar" => "Similar objects",
        "copper" => "Connected copper",
        "wholenet" => "Whole net",
        "onlayer" => "All on this layer",
        "all" => "All",
        "move" => "Move",
        "rotate" => "Rotate",
        "side" => "Flip to other side",
        "delete" => "Delete",
        "props" => "Properties",
        "editfp" => "Footprint",
        "editsym" => "Symbol",
        "datasheet" => "Open",
        "adddatasheet" => "Add PDF",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::index;

    #[test]
    fn everything_in_a_group_is_a_command() {
        let lists = [
            PLACE_ON_BOARD,
            PLACE_ON_SHEET,
            SELECT,
            VIEW_OF_BOARD,
            VIEW_OF_SHEET,
            MOVE,
            ARRANGE,
            ASSEMBLY,
            IN_LIBRARY,
            DATASHEET,
            AREA,
        ];
        let tools = BOARD_TOOLS.iter().chain(SHEET_TOOLS).map(|tools| tools.ids);
        for id in lists.into_iter().chain(tools).flatten().filter(|id| !id.is_empty()) {
            assert!(index(id).is_some(), "{id} is not a command");
        }
    }
}
