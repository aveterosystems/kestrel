//! What is joined on one use of a sheet. A net is made of such groups.

use crate::{Item, Net};

/// Things that touch on one use of a sheet, or share a name there.
#[derive(Clone, Debug)]
pub struct Group {
    /// The use of a sheet, a place in [`ecad_model::Schematic::instances`].
    pub instance: u32,
    pub net: Net,
    pub items: Vec<Item>,
    /// What gives it its name on this sheet.
    pub driver: Option<Item>,
    /// What could give it its name, `driver` too, and those names. Labels and power symbols leave
    /// no room for the names of pins.
    pub names: Vec<(Item, String)>,
    /// What it is called on this sheet, without a path. Empty without a driver.
    pub local: String,
    pub bus: bool,
    /// What the nets of a bus are called on this sheet.
    pub members: Vec<String>,
    /// The buses on this sheet that carry it, as places in [`Nets::groups`](crate::Nets::groups).
    pub buses: Vec<u32>,
}
