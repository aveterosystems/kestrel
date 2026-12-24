//! What joins what in a schematic, under the names KiCad gives.
//!
//! [`Nets::build`] follows KiCad's own rules through wires, junctions, pins, labels, power
//! symbols, buses and sheets, so a net here has the name it has on the board. It needs no
//! graphics card and no window: build it off the interface thread whenever the schematic changes.
//!
//! In reading order:
//!
//! - `item` is something on a sheet, and `nets` the finished list of what joins them.
//! - `symbol` tells which pins a symbol shows, and `page` what the texts of a sheet say on one use
//!   of it.
//! - `names` escapes names as KiCad does, and `bus` reads what a bus label stands for.
//! - `graph` finds what is joined, and names it.

mod bus;
mod graph;
mod item;
mod names;
mod nets;
mod page;
mod symbol;

pub use item::Item;
pub use names::unescape;
pub use nets::{Net, Nets};
pub use page::{Owner, Page};
pub use symbol::{bodies, pins, property, stacked};
