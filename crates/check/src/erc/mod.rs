//! Electrical rule checks on a schematic.
//!
//! [`check`] looks at every use of every sheet, and at the nets that join them, for what KiCad's
//! own check would report. It needs the nets of the same schematic and what the project asks for.
//!
//! - `kind`: every kind of finding and how much it matters.
//! - `advice`: what to do about each kind.
//! - `checker`: the schematic laid out for the checks, and where findings go.
//! - `topics`: the kinds by what they are about.
//! - `accepted`: what tells a finding from others, for those the project accepts.
//! - `ends`: what loosely lies at the ends of wires, and under labels.
//! - `names`: what to call things in the text of a finding.
//! - `pin_pairs`: pins that should not meet, and inputs that nothing drives.
//! - `pin_numbers`: pins that share a number, or have an odd one, and ground pins.
//! - `diodes`: diodes that short a supply.
//! - `no_connects`: pins that join nothing, and no-connect marks that are wrong about it.
//! - `labels`: labels that reach nothing, or little.
//! - `label_names`: names that are too alike, and nets with several.
//! - `buses`: wires and buses that do not belong together.
//! - `wires`: loose wires, points off the grid and crowded junctions.
//! - `sheets`: child sheets with one name, and pins that match no label.
//! - `references`: parts without a number or with the same one.
//! - `units`: parts of several units that do not agree or are not all there.
//! - `texts`: variables nobody knows, field names, net classes and messages written on the sheet.
//! - `libraries`: symbols and footprints against their libraries.
//! - `symbol_copies`: whether a symbol is still as its library has it.
//! - `simulation`: simulation models that can't be read.

mod accepted;
mod advice;
mod buses;
mod checker;
mod diodes;
mod ends;
mod kind;
mod label_names;
mod labels;
mod libraries;
mod names;
mod no_connects;
mod pin_numbers;
mod pin_pairs;
mod references;
mod sheets;
mod simulation;
mod symbol_copies;
mod texts;
mod topics;
mod units;
mod wires;

use ecad_model::{ErcSettings, Libraries, Point, Schematic, Severity};
use ecad_nets::{Item, Nets};
use ecad_spice::Project;

use checker::Checker;

pub use checker::place;
pub use kind::Kind;
pub(crate) use libraries::fits_filters;
pub use names::kind_name;
pub(crate) use symbol_copies::FILTERS;
pub use topics::TOPICS;

/// Something on one use of a sheet: a place in [`Schematic::instances`], and what is there.
pub type Spot = (u32, Item);

/// Something wrong with the schematic.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub kind: Kind,
    /// Never [`Severity::Ignore`]. What the project accepts is [`Severity::Excluded`].
    pub severity: Severity,
    /// The place in the exclusions of the schematic of the one that accepts it.
    pub accepted: Option<usize>,
    /// The use of a sheet to show, a place in [`Schematic::instances`].
    pub instance: u32,
    /// What it is about, the most important first.
    pub items: Vec<Spot>,
    pub at: Point,
    /// What is wrong, in a sentence.
    pub text: String,
}

/// Everything the project does not want to ignore, in the order of the sheets. Without `libraries`
/// nothing is said about them, and without `project` nothing about simulation models.
pub fn check(
    schematic: &Schematic,
    nets: &Nets,
    settings: &ErcSettings,
    libraries: Option<&Libraries>,
    project: Option<&Project>,
) -> Vec<Finding> {
    let Some(mut c) = Checker::new(schematic, nets, settings) else {
        return vec![];
    };
    sheets::check(&mut c);
    label_names::check(&mut c);
    buses::check(&mut c);
    wires::check(&mut c);
    no_connects::check(&mut c);
    labels::check(&mut c);
    references::check(&mut c);
    units::check(&mut c);
    pin_numbers::check(&mut c);
    pin_pairs::check(&mut c);
    diodes::check(&mut c);
    texts::check(&mut c);
    simulation::check(&mut c, project);
    libraries::check(&mut c, libraries);
    c.finish()
}
