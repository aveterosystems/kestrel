//! A schematic: sheets, and the symbols and wires on them.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::{
    CheckSettings, Fill, LineStyle, Nm, Picture, Placement, Point, ShapeKind, Source, Table, TextStyle, Title, WireHops,
};

/// Cloning shares the lists, as with [`crate::Board`].
#[derive(Clone, Debug, Default)]
pub struct Schematic {
    /// Every sheet file once. The first is the top.
    pub sheets: Arc<Vec<Arc<Sheet>>>,
    /// Every place a sheet is used, the top first. A file used twice is here twice.
    pub instances: Arc<Vec<SheetInstance>>,
    /// What `${NAME}` stands for in this project, in texts.
    pub variables: Arc<HashMap<Arc<str>, Arc<str>>>,
    /// How bad each kind of finding on it is, and which are accepted.
    pub check_settings: Arc<CheckSettings>,
    /// How its wires cross on every sheet.
    pub wire_hops: WireHops,
}

/// One use of a sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetInstance {
    /// A place in [`Schematic::sheets`].
    pub sheet: usize,
    /// A place in [`Schematic::instances`]. `None` for the top.
    pub parent: Option<usize>,
    pub name: Arc<str>,
    /// The uuids on the way here, as KiCad writes them: `/top/child`.
    pub path: Arc<str>,
    pub page: Arc<str>,
}

/// What one sheet file holds.
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub uuid: Arc<str>,
    /// The file, relative to the project.
    pub file: Arc<str>,
    pub title: Title,
    pub library: Arc<Vec<Arc<SymbolDef>>>,
    pub symbols: Arc<Vec<Symbol>>,
    pub wires: Arc<Vec<Wire>>,
    pub junctions: Arc<Vec<Junction>>,
    pub no_connects: Arc<Vec<Point>>,
    /// Where the mark at the same place in `no_connects` is from.
    pub no_connect_sources: Arc<Vec<Source>>,
    pub bus_entries: Arc<Vec<(Point, Point)>>,
    /// Where the entry at the same place in `bus_entries` is from.
    pub bus_entry_sources: Arc<Vec<Source>>,
    pub labels: Arc<Vec<Label>>,
    pub children: Arc<Vec<ChildSheet>>,
    pub shapes: Arc<Vec<SchShape>>,
    /// Shapes that are the outline of an area with rules of its own, as places in `shapes`.
    pub rule_areas: Arc<Vec<u32>>,
    pub texts: Arc<Vec<SchText>>,
    pub pictures: Arc<Vec<Picture>>,
    pub tables: Arc<Vec<Table>>,
    pub bus_aliases: Arc<Vec<BusAlias>>,
    /// What is locked, by `src`. Files of KiCad 10 cannot hold this, so it lasts as long as the app is open.
    pub locked: Arc<HashSet<u32>>,
    /// Which of the files that were read the `src` numbers here belong to. `None` for a sheet made in the app.
    pub origin: Option<u32>,
    /// What each thing made in the app is a copy of, if of anything, as a sheet with that `origin` and a `src`
    /// in it. It has the number [`crate::MADE`] plus its place here as its own `src`.
    pub made: Arc<Vec<Option<(u32, u32)>>>,
}

/// A short name for a list of nets that share a bus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BusAlias {
    pub name: Arc<str>,
    pub members: Vec<Arc<str>>,
}

/// What a line carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WireKind {
    Wire,
    Bus,
}

/// A line that joins things.
#[derive(Clone, Debug, PartialEq)]
pub struct Wire {
    pub kind: WireKind,
    pub start: Point,
    pub end: Point,
    /// Zero takes the usual width.
    pub width: Nm,
    pub style: LineStyle,
    pub colour: Option<[u8; 4]>,
    pub src: Source,
}

/// A dot that joins the wires that cross there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Junction {
    pub at: Point,
    /// Zero takes the usual size.
    pub diameter: Nm,
    pub src: Source,
}

/// How far a label reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelKind {
    Local,
    Global(PortShape),
    /// Joins to a pin of the same name on the sheet above.
    Hierarchical(PortShape),
    /// Net class and rule flags.
    Directive,
}

/// Which way a signal goes, as the outline of a label shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PortShape {
    Input,
    Output,
    Bidirectional,
    TriState,
    #[default]
    Passive,
}

/// A name on a wire. The pins of a child sheet are labels too.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub kind: LabelKind,
    pub text: Arc<str>,
    pub at: Point,
    pub angle: f64,
    pub style: TextStyle,
    pub properties: Vec<SchProperty>,
    pub src: Source,
}

/// A box that stands for another sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct ChildSheet {
    pub uuid: Arc<str>,
    pub name: Arc<str>,
    pub file: Arc<str>,
    pub at: Point,
    pub size: (Nm, Nm),
    pub pins: Vec<Label>,
    /// These hold for every part on it and on the sheets below.
    pub in_bom: bool,
    pub on_board: bool,
    pub do_not_fit: bool,
    pub properties: Vec<SchProperty>,
    /// The colour of its edge. `None` is the usual one.
    pub border: Option<[u8; 4]>,
    /// The colour of its inside. `None` is the usual one.
    pub fill: Option<[u8; 4]>,
    pub src: Source,
}

/// A drawn shape on a sheet or in a symbol.
#[derive(Clone, Debug, PartialEq)]
pub struct SchShape {
    pub kind: ShapeKind,
    /// Zero takes the usual width, and less than zero means no line.
    pub width: Nm,
    pub style: LineStyle,
    pub fill: SchFill,
    pub colour: Option<[u8; 4]>,
    pub src: Source,
}

/// What the inside of a shape holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SchFill {
    #[default]
    None,
    /// The colour of the lines.
    Outline,
    /// The symbol's pale body colour.
    Background,
    Colour([u8; 4]),
    Pattern(Fill),
}

/// A drawn text on a sheet or in a symbol.
#[derive(Clone, Debug, PartialEq)]
pub struct SchText {
    pub text: Arc<str>,
    pub at: Point,
    pub angle: f64,
    pub style: TextStyle,
    pub visible: bool,
    /// Width and height of a text box, whose top left corner is then `at`.
    pub boxed: Option<(Nm, Nm)>,
    pub src: Source,
}

/// A name, and a value that is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct SchProperty {
    pub name: Arc<str>,
    pub text: SchText,
}

/// A library symbol, kept in the sheet that uses it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SymbolDef {
    /// Library and name, such as `Device:R`.
    pub id: Arc<str>,
    pub power: bool,
    /// A power symbol that only joins its own sheet.
    pub local: bool,
    pub show_pin_numbers: bool,
    pub show_pin_names: bool,
    pub pin_name_offset: Nm,
    pub in_bom: bool,
    pub on_board: bool,
    pub properties: Vec<SchProperty>,
    pub units: Vec<UnitDef>,
    /// Pins with one number are joined inside the part.
    pub same_numbers_join: bool,
    /// The numbers of pins that are joined inside the part.
    pub joined_pins: Vec<Vec<Arc<str>>>,
    /// The place in [`Sheet::library`] of the symbol as the library has it, when other functions
    /// were chosen for some pins of this one.
    pub plain: Option<usize>,
    /// What pins can do instead of what the library first gives them.
    pub functions: Vec<PinFunction>,
    /// The symbol as its file has it, for putting it into another one with all that the model leaves out.
    pub written: Option<Written>,
}

/// Another function that can be chosen for a pin.
#[derive(Clone, Debug, PartialEq)]
pub struct PinFunction {
    /// The number of the pin.
    pub pin: Arc<str>,
    pub name: Arc<str>,
    pub kind: PinKind,
    pub shape: PinShape,
}

/// A piece of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    pub text: Arc<str>,
    /// The version of the format it is in.
    pub version: u32,
}

/// The drawing of one unit. Coordinates have y pointing down, like everything else here,
/// although symbol files have it pointing up.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnitDef {
    /// 0 is shared by every unit.
    pub unit: u32,
    /// 0 is shared by every body style, 1 is the usual one and 2 the alternative.
    pub body: u32,
    pub shapes: Vec<SchShape>,
    pub texts: Vec<SchText>,
    pub pins: Vec<PinDef>,
}

/// What a pin does, for the electrical checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinKind {
    Input,
    Output,
    Bidirectional,
    TriState,
    Passive,
    Free,
    Unspecified,
    PowerIn,
    PowerOut,
    OpenCollector,
    OpenEmitter,
    NoConnect,
}

/// How a pin is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PinShape {
    #[default]
    Line,
    Inverted,
    Clock,
    InvertedClock,
    InputLow,
    ClockLow,
    OutputLow,
    EdgeClockHigh,
    NonLogic,
}

/// A pin of a library symbol.
#[derive(Clone, Debug, PartialEq)]
pub struct PinDef {
    pub kind: PinKind,
    pub shape: PinShape,
    /// The end a wire joins.
    pub at: Point,
    /// The way the pin runs from there to the body, in degrees: 0 is right and 90 is up.
    pub angle: f64,
    pub length: Nm,
    pub name: Arc<str>,
    pub number: Arc<str>,
    pub name_size: Nm,
    pub number_size: Nm,
    pub visible: bool,
}

/// How a symbol is turned over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mirror {
    #[default]
    None,
    /// Top and bottom change places.
    X,
    /// Left and right change places.
    Y,
}

/// A symbol on a sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Symbol {
    pub uuid: Arc<str>,
    /// A place in [`Sheet::library`]. `None` when the file does not carry the drawing.
    pub def: Option<usize>,
    pub id: Arc<str>,
    pub place: Placement,
    pub mirror: Mirror,
    pub unit: u32,
    pub body: u32,
    pub in_bom: bool,
    pub on_board: bool,
    pub in_positions: bool,
    /// Not marked `exclude_from_sim`, so circuit simulation takes it.
    pub in_simulation: bool,
    pub do_not_fit: bool,
    pub properties: Vec<SchProperty>,
    /// Its reference and unit wherever its sheet is used, by [`SheetInstance::path`].
    pub instances: Vec<SymbolInstance>,
    pub src: Source,
}

/// What a symbol is called on one use of its sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SymbolInstance {
    pub path: Arc<str>,
    pub reference: Arc<str>,
    pub unit: u32,
    /// How it differs in each design variant that changes it.
    pub variants: Vec<crate::PartVariant>,
}
