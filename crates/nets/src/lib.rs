//! What joins what in a schematic, under the names KiCad gives.
//!
//! [`Nets::build`] follows KiCad's own rules through wires, junctions, pins, labels, power
//! symbols, buses and sheets, so a net here has the name it has on the board. It needs no
//! graphics card and no window: build it off the interface thread whenever the schematic changes.
//!
//! In reading order:
//!
//! - `item` is something on a sheet, `group` what is joined on one use of it, and `nets` the finished
//!   list of what is joined in the whole project.
//! - `symbol` tells which pins a symbol shows, and `page` what the texts of a sheet say on one use
//!   of it.
//! - `names` escapes names as KiCad does, and `bus` reads what a bus label stands for.
//! - `meaning` is what the name of a net tells a reader: whether it is a ground, and its voltage.
//! - `power` tells which nets are supplies and grounds.
//! - `diode` tells which pin of a diode is its cathode.
//! - `graph` finds what is joined, and names it.
//! - `bundles` puts nets together that belong together by their names.
//! - `changes` says what became of the nets when the schematic was edited.

mod bundles;
mod bus;
mod changes;
mod diode;
mod graph;
mod group;
mod item;
mod meaning;
mod names;
mod nets;
mod page;
mod power;
mod symbol;

pub use bundles::{Bundle, bundles};
pub use bus::is_bus;
pub use changes::{NetChange, net_changes};
pub use diode::diode_ends;
pub use ecad_text::unescape;
pub use graph::{bus_group, touches, whole_wire};
pub use group::Group;
pub use item::Item;
pub use meaning::{is_ground, net_marked, net_short, volts};
pub use names::escape;
pub use nets::{Net, Nets};
pub use page::{Owner, PAPER_SIZES, Page, Paper, PaperSize, paper};
pub use power::Power;
pub use symbol::{bodies, pins, property, stacked, unit_letters};
