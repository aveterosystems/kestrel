//! Every command. Its place in this list is the order the palette shows.

use crate::commands::{Command, Place};

/// As in KiCad. The keyboards of Macs have no Insert key.
const REPEAT: &str = if cfg!(target_os = "macos") { "F1" } else { "Insert" };

pub(crate) const COMMANDS: &[Command] = &[
    // Where both halves of a pair with the same keys apply, as beside each other, the schematic's comes first.
    cmd("wire", "Wire", "P W|Ctrl+W").sch(),
    cmd("findsch", "Find text in the schematic", "Ctrl+F").sch(),
    cmd("replace", "Replace text in the schematic", "Ctrl+H").sch(),
    cmd("findnext", "Next match", "F3").sch(),
    cmd("findprev", "Previous match", "Shift+F3").sch(),
    cmd("route", "Route a track", "P T|Ctrl+W").board(),
    // These come before others with the same keys, as they count first while a track is on its way.
    cmd("turn", "Flip the track corner", "Space").routing(),
    cmd("vianext", "Add via to next layer", "*|L").routing(),
    cmd("width", "Next track width", "3").routing(),
    cmd("corners", "Next corner or bend style", "Shift+Space").routing(),
    cmd("mode", "Next obstacle mode", "Shift+R").routing(),
    cmd("viakind", "Next via type", "6").routing(),
    cmd("clearances", "Next clearance display", "")
        .routing()
        .also("show shade hints boundaries while routing"),
    cmd("takeback", "Undo last corner", "Backspace").routing(),
    cmd("endhere", "End the track here", "Enter").routing(),
    cmd("finish", "Finish track automatically", "Ctrl+Enter").routing(),
    cmd("routeoptions", "Track options", "Tab").routing(),
    // As KiCad's key for choosing the layer of a via.
    cmd("layerlist", "Add via to a chosen layer", "<").routing(),
    // As KiCad's keys for tuning.
    cmd("spacingless", "Bends closer together", "1").tuning(),
    cmd("spacingmore", "Bends further apart", "2").tuning(),
    cmd("amplitudeless", "Lower bends", "3").tuning(),
    cmd("amplitudemore", "Higher bends", "4").tuning(),
    // As Altium's keys for the spacing of a bus.
    cmd("gapless", "Tracks closer together", "B").routing(),
    cmd("gapmore", "Tracks further apart", "Shift+B").routing(),
    cmd("gapleast", "Least gap the rules allow", "C").routing(),
    cmd("tunewhat", "Tune pair length or skew", "").routing(),
    cmd("drag", "Drag a track, via or part", "M D").board(),
    cmd("breaktrack", "Break a track", "M B")
        .board()
        .also("add a corner split"),
    cmd("pair", "Route a differential pair", "P I").board(),
    cmd("via", "Place a via", "P V").board(),
    cmd("part", "Place a part", "P C").board(),
    cmd("tune", "Tune track length", "U R").board(),
    cmd("symbol", "Place a part", "P P").sch(),
    cmd("power", "Power symbol", "P O").sch(),
    cmd("mirror", "Mirror left to right", "X").sch(),
    cmd("mirrorup", "Mirror top to bottom", "Y").sch(),
    cmd("cut", "Cut", "Ctrl+X"),
    cmd("copy", "Copy", "Ctrl+C"),
    cmd("paste", "Paste", "Ctrl+V"),
    cmd("duplicate", "Duplicate", ""),
    cmd("update", "Update board from schematic", "D U"),
    cmd("select", "Select", ""),
    cmd("measure", "Measure", "Ctrl+M|R M").board(),
    cmd("find", "Search or run a command", "Ctrl+K").quiet(),
    // The same on the board alone, for sets whose key for it finds texts on the schematic.
    cmd("findboard", "Search the board", "").board().quiet(),
    cmd("jumppart", "Jump to a part", "J C"),
    cmd("jumpnet", "Jump to a net", "J N"),
    cmd("vsch", "Schematic", ""),
    cmd("vsplit", "Schematic and board", ""),
    cmd("vtwin", "Board in 2D and 3D", ""),
    cmd("vboard", "Board", ""),
    cmd("d2", "Show the board in 2D", "2"),
    cmd("d3", "Show the board in 3D", "3"),
    cmd("see-top", "3D: look from the top", "0").in_3d(),
    cmd("see-turned", "3D: top view, rotated 90°", "9").in_3d(),
    cmd("see-bottom", "3D: look from the bottom", "Ctrl+1").in_3d(),
    cmd("see-iso", "3D: look at an angle", "8").in_3d(),
    cmd("ortho", "3D: perspective", "").in_3d(),
    cmd("bodies", "3D: parts", "Shift+Z").in_3d(),
    cmd("fit", "Fit to view", "V F|V D|Ctrl+PageDown"),
    cmd("centre", "Centre view on pointer", "Home"),
    cmd("upsheet", "Go up a sheet", "Alt+Backspace").sch(),
    cmd("flip", "Flip the board", "V B|Ctrl+F").board(),
    cmd("viewopts", "Board display options", "L|Ctrl+D|O D").board(),
    cmd("filter", "Selection filter options", "F12").board(),
    cmd("others", "Cycle layer mode: all, dim, only", "Shift+S").board(),
    cmd("lall", "All layers", "").board().quiet(),
    cmd("ldim", "Dim other layers", "").board().quiet(),
    cmd("lgrey", "Other layers in grey", "").board().quiet(),
    cmd("lmono", "Other layers in one tone", "").board().quiet(),
    cmd("lonly", "Only this layer", "").board().quiet(),
    cmd("seethrough", "See through the current layer", "")
        .board()
        .also("transparent translucent opacity"),
    cmd("partname", "Show name on the board", "")
        .board()
        .also("hide reference designator part names"),
    cmd("dimmore", "Dim other layers more", "[").board(),
    cmd("dimless", "Dim other layers less", "]").board(),
    // As Altium's key for them.
    cmd("netcolours", "Cycle net colours: all copper, ratsnest, off", "F5"),
    cmd("grid", "Choose the grid", "G|Ctrl+G").board(),
    cmd("gridsize", "Grid and origins", "Ctrl+Shift+G")
        .board()
        .also("custom grid spacing size coordinates measured from"),
    cmd("gridfiner", "Finer grid", "").board().also("next grid"),
    cmd("gridcoarser", "Coarser grid", "").board().also("previous grid"),
    cmd("gridorigin", "Set grid origin", "E O S").board().also("place"),
    cmd("resetgrid", "Reset grid origin", "E O R").board(),
    cmd("drillorigin", "Set drill origin", "")
        .board()
        .also("place auxiliary axis position file origin"),
    cmd("resetdrill", "Reset drill origin", "").board(),
    cmd("down", "Next layer", "+|*").board(),
    cmd("up", "Previous layer", "-").board(),
    cmd("topcopper", "Top copper layer", "PageUp").board(),
    cmd("bottomcopper", "Bottom copper layer", "PageDown").board(),
    cmd("move", "Move the selection", "M M|M S"),
    cmd("placeparts", "Place the selected parts one by one", "T O C|I C")
        .also("reposition selected components move individually"),
    cmd("gather", "Gather the selected parts", "")
        .board()
        .also("pack and move footprints arrange"),
    cmd("replicate", "Repeat this layout", "")
        .also("replicate multichannel channel room copy layout pcb layout replication"),
    cmd("layoutblock", "Lay out from a block", "")
        .board()
        .also("reuse block snippet copy layout design block"),
    cmd("rotate", "Rotate the selection", "Space"),
    cmd("rotateback", "Rotate the other way", "Shift+Space"),
    cmd("lock", "Lock or unlock", "").board(),
    cmd("copper", "Select connected copper", "Ctrl+H").board(),
    cmd("wholenet", "Select the whole net", ""),
    cmd("similar", "Select similar objects", "Shift+F"),
    cmd("all", "Select all (using the filter)", "Ctrl+A"),
    cmd("onlayer", "Select all on this layer", "S Y").board(),
    cmd("none", "Clear selection", "X A|Shift+C").board(),
    cmd("delete", "Delete the selection", "Delete|Backspace"),
    cmd("props", "Edit properties", "F11"),
    cmd("al-left", "Align left", "Ctrl+Shift+L"),
    cmd("al-right", "Align right", "Ctrl+Shift+R"),
    cmd("al-top", "Align top", "Ctrl+Shift+T"),
    cmd("al-bottom", "Align bottom", "Ctrl+Shift+B"),
    cmd("al-centre", "Align centres", ""),
    cmd("al-middle", "Align middles", ""),
    cmd("al-across", "Space evenly across", "Ctrl+Shift+H"),
    cmd("al-down", "Space evenly down", "Ctrl+Shift+V"),
    cmd("undo", "Undo", "Ctrl+Z"),
    cmd("redo", "Redo", "Ctrl+Y|Ctrl+Shift+Z"),
    cmd("follow", "Move tracks with parts", ""),
    cmd("walk", "Walk around obstacles", ""),
    cmd("push", "Push obstacles aside", ""),
    cmd("stopat", "Stop at obstacles", ""),
    cmd("mark", "Ignore obstacles and mark clashes", ""),
    cmd("drc", "Board checks", "T D R"),
    cmd("erc", "Schematic checks", "T E"),
    cmd("nextfound", "Next finding", "F8|Ctrl+Shift+F3"),
    cmd("prevfound", "Previous finding", "Shift+F8|Ctrl+Shift+F4"),
    cmd("stopchecks", "Stop the checks", ""),
    cmd("nets", "Table of nets", ""),
    cmd("toroute", "Unrouted nets", ""),
    cmd("setup", "Board setup", ""),
    cmd("titleblock", "Title block and page size", "D O")
        .also("paper sheet revision company date document options wire hops crossing jump"),
    cmd("rules", "Design rules", "D R").also("clearance matrix priority order which rule applies"),
    cmd("classes", "Net classes", "").also("track width via size clearance"),
    cmd("zone", "Copper area", "P G").board(),
    cmd("rulearea", "Rule area", "").board(),
    cmd("side", "Flip to the other side", "").board(),
    cmd("silkscreen", "Mark up silkscreen", "")
        .board()
        .also("legend labels connector pins text title annotate"),
    cmd("names", "Place references", "")
        .board()
        .also("references designators silkscreen text position"),
    cmd("breakwire", "Break wire", "E W").sch(),
    cmd("label", "Net label", "P N").sch(),
    cmd("global", "Global label", "").sch(),
    cmd("port", "Hierarchical label", "").sch(),
    cmd("nc", "No-connect mark", "").sch(),
    cmd("note", "Text on the sheet", "").sch(),
    cmd("textbox", "Text box on the sheet", "")
        .sch()
        .also("frame note paragraph"),
    cmd("picture", "Picture on the sheet", "")
        .sch()
        .also("image logo photo bitmap graphic"),
    cmd("table", "Table on the sheet", "")
        .sch()
        .also("grid cells rows columns spreadsheet"),
    cmd("sheetshape", "Line or shape on the sheet", "P D")
        .sch()
        .also("graphics rectangle circle arc polygon box frame"),
    cmd("placeblock", "Place a block", "")
        .sch()
        .also("reuse block snippet circuit design block"),
    cmd("saveblock", "Save as a block", "")
        .sch()
        .also("reuse block snippet circuit design block"),
    cmd("repeat", "Repeat last item", REPEAT).sch(),
    cmd("parts", "Table of parts", ""),
    cmd("tracks", "Table of tracks", ""),
    cmd("vias", "Table of vias", ""),
    cmd("areas", "Table of copper areas", ""),
    cmd("holes", "Table of holes", ""),
    cmd("needs", "Layout needs", "").also("placement guidelines datasheet decoupling"),
    cmd("layoutfinish", "Layout finish", "").also("unfinished tidy wrong way round out of line facing"),
    cmd("addneed", "Add a layout need", "").board(),
    cmd("stack", "Layer stack and impedance", "D K"),
    cmd("bom", "Bill of materials", "R I"),
    cmd("bomcheck", "Check bill of materials", ""),
    cmd("bomcolumns", "Bill of materials columns", ""),
    cmd("assemble", "Hand assembly", "R A").board(),
    cmd("tickline", "Mark parts as placed", "Space").in_assembly(),
    cmd("nextline", "Next line to place", "Down").in_assembly(),
    cmd("prevline", "Previous line to place", "Up").in_assembly(),
    cmd("export", "Export files", "F F"),
    cmd("image", "Save 3D view as image", "").in_3d(),
    cmd("simdrop", "Voltage drop", ""),
    cmd("simcurrent", "Current density", ""),
    cmd("simheat", "Heat", ""),
    cmd("simsig", "Signals", ""),
    cmd("simground", "Ground layer", "").also("return path plane cut slot"),
    cmd("simloops", "Switching loops", "").also("hot loop inductance converter buck"),
    cmd("simdecoupling", "Decoupling", "").also("power network impedance capacitors target pdn"),
    cmd("simemissions", "Emissions", "").also("emi emc radiated cispr fcc limit"),
    cmd("units", "Switch units", "Q"),
    cmd("letters", "KiCad's lettering", "").also("font stroke text schematic"),
    cmd("symbols-drawn", "Symbols as drawn", ""),
    cmd("symbols-european", "European symbols (IEC)", ""),
    cmd("symbols-us", "US symbols (ANSI)", ""),
    cmd("bare", "Hide both sides", "F4"),
    cmd("sideleft", "Left side", "Alt+1"),
    cmd("sideright", "Right side", "Alt+2"),
    cmd("sidebottom", "Bottom", "Alt+3"),
    cmd("layout", "Customise", ""),
    cmd("toolbar", "Customise the toolbar", ""),
    cmd("lay-Standard", "Standard layout", ""),
    cmd("lay-Two sides", "Two sides layout", ""),
    cmd("lay-Routing", "Routing layout", ""),
    cmd("lay-Review", "Review layout", ""),
    cmd("lay-Focus", "Focus layout", ""),
    cmd("panel-browse", "Nets and parts panel", ""),
    cmd("panel-props", "Properties panel", ""),
    cmd("panel-simulation", "Simulation panel", ""),
    cmd("panel-history", "History panel", ""),
    cmd("panel-versions", "Versions panel", "").also("git history commits"),
    cmd("panel-assistant", "Assistant panel", "").also("ai claude"),
    cmd("panel-tables", "Tables panel", "Shift+F12"),
    cmd("ask", "Ask the assistant", "").also("ai claude question"),
    cmd("theme", "Toggle dark and light", ""),
    cmd("settings", "Settings", "Ctrl+,").also("preferences options configure"),
    cmd("looks", "Colours and schemes", "").also("theme dark light appearance"),
    cmd("layercolours", "Layer colours", ""),
    cmd("keys", "Shortcuts", "?"),
    cmd("report", "Report a problem", "").also("bug crash fault feedback"),
    cmd("newrelease", "Check for updates", "").also("new version upgrade download"),
    cmd("about", "About", ""),
    cmd("open", "Open", "Ctrl+O"),
    cmd("recent", "Open recent", "").quiet(),
    cmd("csv", "Export table as CSV", ""),
    cmd("quit", "Quit", "Ctrl+Q").quiet(),
    cmd("new", "New project", ""),
    cmd("import", "Import from Altium, KiCad, OrCAD or Eagle", "").later(),
    cmd("save", "Save", "Ctrl+S"),
    cmd("saveas", "Save project as", ""),
    cmd("savecopy", "Save a copy of the project", ""),
    cmd("version", "Save a version", "").also("git commit"),
    cmd("compare", "Compare with earlier version", ""),
    cmd("dxf", "Import a DXF drawing", "")
        .board()
        .also("graphics outline mechanical drawing"),
    cmd("print", "Print", "Ctrl+P"),
    cmd("outputs", "Output sets", ""),
    cmd("pastemany", "Paste as an array", "").board(),
    cmd("group", "Group", "").board(),
    cmd("ungroup", "Ungroup", "").board(),
    cmd("keepout", "Keep-out area", "").board(),
    cmd("partroom", "Room for selected parts", "")
        .board()
        .also("region area block circuit zone floor plan placement"),
    cmd("hole", "Mounting hole", "").board(),
    cmd("text", "Text", "").board(),
    cmd("dim", "Dimension", "")
        .board()
        .also("measure leader radius centre mark"),
    cmd("shape", "Line or shape", "").board(),
    cmd("outline", "Board outline", "").board(),
    cmd("testpoint", "Test point", "").board().also("probe pad"),
    cmd("stitch", "Stitch with vias", "").board().also("via stitching"),
    cmd("shield", "Shield with vias", "")
        .board()
        .also("via fence shielding"),
    cmd("multi", "Route several nets together", "P M")
        .board()
        .also("bus multi-routing"),
    cmd("fanout", "Fan out a part", "").board(),
    cmd("autoplace", "Place parts automatically", "")
        .board()
        .also("autoplacer auto place arrange components placement"),
    cmd("auto", "Route nets", "")
        .board()
        .also("autorouter autoroute route all selected nets"),
    cmd("unroute", "Unroute nets", "")
        .board()
        .also("rip up delete remove tracks vias of nets"),
    cmd("tidy", "Tidy tracks", "").board().also("cleanup tracks and vias"),
    cmd("smooth", "Smooth tracks", "")
        .board()
        .also("gloss selected straighten jogs kinks corners shorten"),
    cmd("roundcorners", "Round corners", "")
        .board()
        .also("fillet tracks arcs"),
    cmd("matchlengths", "Match lengths", "")
        .board()
        .also("length matching equalise skew tune several nets"),
    cmd("tear", "Teardrops", "").board(),
    cmd("supplyareas", "Add supply areas", "")
        .board()
        .also("pour power polygon copper plane rail"),
    cmd("padvias", "Add vias at pads", "")
        .board()
        .also("thermal vias exposed pad ground capacitor plane"),
    cmd("spokes", "Add missing thermal spokes", "")
        .board()
        .also("starved thermal relief pads in copper areas"),
    cmd("refill", "Refill all areas", "T G A").board(),
    cmd("refillchosen", "Refill", "T G R").board(),
    cmd("autorefill", "Refill after each edit", ""),
    cmd("stoprefill", "Stop filling areas", ""),
    cmd("variants", "Variants", ""),
    cmd("back", "Update schematic from board", ""),
    cmd("dnp", "Do not place", "").also("dnp do not populate not fitted do not fit"),
    cmd("nobom", "Exclude from bill of materials", "").also("exclude from bom"),
    cmd("nopos", "Exclude from position files", "").also("exclude from positions"),
    cmd("noboard", "Not on the board", "").sch().also("exclude from board"),
    cmd("annotate", "Number the parts", "T A").sch(),
    cmd("arrange", "Arrange sheet", "")
        .sch()
        .also("tidy clean up redraw schematic layout selected parts symbols"),
    cmd("frameblock", "Frame as block", "")
        .sch()
        .also("box title notes section group rename block"),
    cmd("library", "Parts library", ""),
    cmd("datasheet", "Open datasheet", "").also("pdf manual maker data sheet"),
    cmd("adddatasheet", "Add datasheet", "").also("pdf choose keep data sheet"),
    cmd("nodatasheet", "Parts without a datasheet", "").also("missing pdf data sheet"),
    cmd("circuit", "Circuit simulation", "").also("spice ngspice operating point dc sweep ac transient bode plot"),
    cmd("probe", "Probe", "Shift+P")
        .sch()
        .also("plot voltage current wire net pin signal simulation spice"),
    cmd("crosstalk", "Signal checks", "")
        .board()
        .also("crosstalk return path reference plane gap stitching via"),
    cmd("emc", "Emissions", "").later(),
    cmd("enclosure", "Add an enclosure", "").board().later(),
    cmd("window2", "Move view to new window", "").later(),
    cmd("script", "Scripts and plug-ins", "").later(),
    cmd("bus", "Bus", "P B").sch(),
    cmd("entry", "Bus entry", "").sch(),
    cmd("sheet", "Sheet", "P S").sch(),
    cmd("newfp", "New footprint", "").also("library part make"),
    cmd("packagefp", "New footprint from package", "").also("library part make ipc land pattern wizard"),
    cmd("openfp", "Open a footprint file", "").also("kicad_mod library"),
    cmd("editfp", "Edit footprint", "").also("library"),
    cmd("fp-close", "Close the footprint", "").footprint(),
    cmd("fp-pad", "Pad", "P P").footprint(),
    cmd("fp-line", "Line", "P L").footprint(),
    cmd("fp-arc", "Arc", "P A").footprint(),
    cmd("fp-circle", "Circle", "P U").footprint(),
    cmd("fp-rect", "Rectangle", "P F").footprint(),
    cmd("fp-poly", "Polygon", "P R").footprint(),
    cmd("fp-text", "Text", "P S").footprint(),
    cmd("newsym", "New symbol", "").also("library part make"),
    cmd("pinssym", "New symbol from pins", "").also("library part make table wizard"),
    cmd("opensym", "Open a symbol library", "").also("kicad_sym library"),
    cmd("editsym", "Edit symbol", "").also("library"),
    cmd("sym-close", "Close the symbol", "").symbol(),
    cmd("sym-pin", "Pin", "P P").symbol(),
    cmd("sym-line", "Line", "P L").symbol(),
    cmd("sym-arc", "Arc", "P A").symbol(),
    cmd("sym-circle", "Circle", "P U").symbol(),
    cmd("sym-rect", "Rectangle", "P F").symbol(),
    cmd("sym-poly", "Polygon", "P R").symbol(),
    cmd("sym-text", "Text", "P S").symbol(),
];

const fn cmd(id: &'static str, title: &'static str, keys: &'static str) -> Command {
    Command {
        id,
        title,
        keys,
        place: Place::Anywhere,
        ready: true,
        hide: false,
        also: "",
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

    const fn footprint(self) -> Self {
        Self {
            place: Place::Footprint,
            ..self
        }
    }

    const fn symbol(self) -> Self {
        Self {
            place: Place::Symbol,
            ..self
        }
    }

    const fn routing(self) -> Self {
        Self {
            place: Place::Routing,
            ..self
        }
    }

    const fn tuning(self) -> Self {
        Self {
            place: Place::Tuning,
            ..self
        }
    }

    const fn in_3d(self) -> Self {
        Self {
            place: Place::ThreeD,
            ..self
        }
    }

    const fn in_assembly(self) -> Self {
        Self {
            place: Place::Assembly,
            ..self
        }
    }

    const fn later(self) -> Self {
        Self { ready: false, ..self }
    }

    const fn also(self, words: &'static str) -> Self {
        Self { also: words, ..self }
    }

    const fn quiet(self) -> Self {
        Self { hide: true, ..self }
    }
}
