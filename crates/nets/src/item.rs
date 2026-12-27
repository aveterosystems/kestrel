//! Something on a sheet.

/// Something on a sheet, by its place in the lists of [`ecad_model::Sheet`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Item {
    Symbol(u32),
    /// A symbol, and the pin's place in [`pins`](crate::pins).
    Pin(u32, u32),
    /// A symbol and one of its properties.
    Field(u32, u32),
    /// A wire or a bus.
    Wire(u32),
    Junction(u32),
    NoConnect(u32),
    BusEntry(u32),
    Label(u32),
    /// A child sheet.
    Sheet(u32),
    /// A child sheet and one of its pins.
    SheetPin(u32, u32),
    Shape(u32),
    Text(u32),
    Picture(u32),
    Table(u32),
    /// A table, and the cell's place in it.
    Cell(u32, u32),
}
