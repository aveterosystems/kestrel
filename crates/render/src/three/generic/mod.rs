//! Kestrel's own 3D models, built from a package's sizes for a part whose model file cannot be found or read.
//! They are plain on purpose: one look for every part, clearly a stand-in, and nobody's library copied.
//!
//! - `names`: what a footprint's name or a model's file name says about the package, in KiCad's and EasyEDA's styles
//! - `standard`: the sizes a family has when no name gives them
//! - `pads`: the pads and the courtyard, seen the way a model is
//! - `layout`: which family, which sizes, and where the package sits over its pads
//! - `outlined`: the same for parts whose names give no sizes, from the body drawn in the footprint
//! - `heights`, `series`: how high those parts stand, by their names and their makers' datasheets
//! - `solid`: boxes, cylinders and balls as coloured triangles
//! - `small`: chip parts, inductors, diodes and crystals
//! - `leaded`: SOT, SOIC, SSOP and QFP with gull-wing leads, QFN and DFN, and BGA
//! - `through_hole`: electrolytics, LEDs and tactile switches
//! - `connectors`: pin headers, sockets and USB-C sockets
//! - `cases`: relays, power modules, transformers in a case, and buzzers
//! - `windings`: transformers with an open core, and toroids
//! - `fuses`: fuses, gas discharge tubes, and what holds fuses
//! - `terminal_block`: terminal blocks for wires
//! - `fit`: whether the leads land on the pads and the model stays inside the courtyard

mod cases;
mod connectors;
mod fit;
mod fuses;
mod heights;
mod layout;
mod leaded;
mod names;
mod outlined;
mod pads;
mod series;
mod small;
mod solid;
mod standard;
mod terminal_block;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_libraries;
#[cfg(test)]
mod tests_outlined;
mod through_hole;
mod windings;

use std::sync::Arc;

use ecad_model::{Footprint, Layer, Nm, to_mm};
use ecad_step::Mesh;

pub use heights::Height;

/// The kinds of package Kestrel can build.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    ChipResistor,
    ChipCapacitor,
    ChipInductor,
    ChipFuse,
    ChipLed,
    PowerInductor,
    SodDiode,
    MouldedDiode,
    Sot,
    Soic,
    Ssop,
    Qfp,
    Qfn,
    Bga,
    Crystal,
    Electrolytic,
    PinHeader,
    Socket,
    TactileSwitch,
    UsbC,
    ThroughHoleLed,
    Relay,
    PowerModule,
    Transformer,
    OpenTransformer,
    Toroid,
    Buzzer,
    Fuse,
    BladeFuse,
    ResettableFuse,
    GasTube,
    FuseClips,
    FuseHolder,
    TerminalBlock,
}

impl Family {
    /// Its name for the user.
    pub fn name(self) -> &'static str {
        match self {
            Self::ChipResistor => "Chip resistor",
            Self::ChipCapacitor => "Chip capacitor",
            Self::ChipInductor => "Chip inductor",
            Self::ChipFuse => "Chip fuse",
            Self::ChipLed => "Chip LED",
            Self::PowerInductor => "Power inductor",
            Self::SodDiode => "SOD diode",
            Self::MouldedDiode => "Moulded diode",
            Self::Sot => "SOT",
            Self::Soic => "SOIC",
            Self::Ssop => "TSSOP and SSOP",
            Self::Qfp => "QFP",
            Self::Qfn => "QFN and DFN",
            Self::Bga => "BGA",
            Self::Crystal => "Crystal",
            Self::Electrolytic => "Electrolytic",
            Self::PinHeader => "Pin header",
            Self::Socket => "Socket",
            Self::TactileSwitch => "Tactile switch",
            Self::UsbC => "USB-C socket",
            Self::ThroughHoleLed => "Through-hole LED",
            Self::Relay => "Relay",
            Self::PowerModule => "Power module",
            Self::Transformer => "Transformer",
            Self::OpenTransformer => "Transformer with an open core",
            Self::Toroid => "Toroid",
            Self::Buzzer => "Buzzer",
            Self::Fuse => "Fuse",
            Self::BladeFuse => "Blade fuse",
            Self::ResettableFuse => "Resettable fuse",
            Self::GasTube => "Gas discharge tube",
            Self::FuseClips => "Fuse in clips",
            Self::FuseHolder => "Fuse holder",
            Self::TerminalBlock => "Terminal block",
        }
    }
}

/// The sizes a model is built from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sizes {
    /// How many leads, pins or balls the package has.
    pub leads: usize,
    /// From one lead to the next, where they are in a row.
    pub pitch: Option<Nm>,
    /// Of the body: along its rows of leads, or from one end to the other for a part with two.
    pub length: Nm,
    pub width: Nm,
    /// From the board to the top.
    pub height: Nm,
    /// From the tip of one lead to the tip of the lead across, for gull-wing and flat leads.
    pub span: Option<Nm>,
}

/// Where the sizes came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A name that gives them, such as `SOIC-8_L4.9-W3.9-H1.7-LS6.0-P1.27`.
    Name(Arc<str>),
    /// A name that only gives the family, with the standard sizes of that family.
    Standard(Arc<str>),
    /// The pads alone.
    Pads,
    /// The body drawn in the footprint, with a height from elsewhere.
    Outline(Height),
}

/// What tells apart the parts of a family that comes in more than one form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    Flat,
    /// Its body is round seen from above.
    Round,
    /// Its name says that it stands up, or takes its wires from above.
    Upright,
}

/// How well the model sits on its footprint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Fit {
    /// Leads, pins or balls that stand on their pad.
    pub on_pads: usize,
    /// Of how many there are.
    pub leads: usize,
    /// `None` when the footprint has no courtyard.
    pub inside_courtyard: Option<bool>,
}

/// A model of Kestrel's own for one footprint.
#[derive(Clone, Debug, PartialEq)]
pub struct Generic {
    pub family: Family,
    pub sizes: Sizes,
    pub source: Source,
    pub fit: Fit,
    /// The pads it stands on, as the package sees them.
    terminals: Vec<Terminal>,
    /// Whether the package's x runs along the footprint's y.
    turned: bool,
    /// The middle of the package, in millimetres from the footprint's origin as a model sees it.
    centre: [f64; 2],
    /// The colour of a LED, from its name.
    light: Option<ecad_step::Colour>,
    form: Form,
}

/// A pad as the package sees it, in millimetres from the package's middle.
#[derive(Clone, Debug, PartialEq)]
struct Terminal {
    number: Arc<str>,
    at: [f64; 2],
    /// Half the size of its copper, along the package's x and y.
    half: [f64; 2],
    /// It has a hole, so a pin goes through.
    hole: bool,
}

/// Kestrel's own model for a footprint, if its names or pads say what package it is. `layers` are the board's.
pub fn generic(footprint: &Footprint, layers: &[Layer]) -> Option<Generic> {
    let names = std::iter::once(&*footprint.library).chain(footprint.models.iter().map(|m| &*m.path));
    let names: Vec<&str> = names.collect();
    let outlined = outlined::lay_out(footprint, layers, &names);
    let mut generic = outlined.or_else(|| layout::lay_out(footprint, &names))?;
    let (solid, inside) = (generic.solid(), pads::courtyard(footprint, layers));
    generic.fit = fit::fit(&generic, &solid, inside);
    Some(generic)
}

impl Generic {
    /// Its triangles, in millimetres as a model with no offset, turn or scale has them: x and y as in the footprint
    /// but y pointing up, and z up from the board.
    pub fn mesh(&self) -> Mesh {
        let mut mesh = self.solid().mesh();
        let (x, y) = (self.centre[0] as f32, self.centre[1] as f32);
        let turn = |[a, b, c]: [f32; 3]| if self.turned { [-b, a, c] } else { [a, b, c] };
        for vertex in mesh.pieces.iter_mut().flat_map(|p| &mut p.vertices) {
            let [a, b, c] = turn(vertex.at);
            vertex.at = [a + x, b + y, c];
            vertex.normal = turn(vertex.normal);
        }
        mesh
    }

    /// The sizes in millimetres, as the builders take them.
    fn mm(&self) -> [f64; 3] {
        [self.sizes.length, self.sizes.width, self.sizes.height].map(to_mm)
    }

    /// The package in its own frame: the middle at the origin, leads pointing along x.
    fn solid(&self) -> solid::Solid {
        let mut solid = solid::Solid::default();
        match self.family {
            Family::ChipResistor
            | Family::ChipCapacitor
            | Family::ChipInductor
            | Family::ChipFuse
            | Family::ChipLed => small::chip(self, &mut solid),
            Family::PowerInductor => small::power_inductor(self, &mut solid),
            Family::SodDiode | Family::MouldedDiode => small::diode(self, &mut solid),
            Family::Crystal => small::crystal(self, &mut solid),
            Family::Sot | Family::Soic | Family::Ssop | Family::Qfp => leaded::gull_wing(self, &mut solid),
            Family::Qfn => leaded::no_leads(self, &mut solid),
            Family::Bga => leaded::balls(self, &mut solid),
            Family::Electrolytic => through_hole::electrolytic(self, &mut solid),
            Family::ThroughHoleLed => through_hole::led(self, &mut solid),
            Family::TactileSwitch => through_hole::tactile(self, &mut solid),
            Family::PinHeader | Family::Socket => connectors::header(self, &mut solid),
            Family::UsbC => connectors::usb_c(self, &mut solid),
            Family::Relay => cases::relay(self, &mut solid),
            Family::PowerModule | Family::Transformer => cases::block(self, &mut solid),
            Family::Buzzer => cases::buzzer(self, &mut solid),
            Family::OpenTransformer => windings::transformer(self, &mut solid),
            Family::Toroid => windings::toroid(self, &mut solid),
            Family::Fuse | Family::GasTube => fuses::fuse(self, &mut solid),
            Family::BladeFuse => fuses::blade(self, &mut solid),
            Family::ResettableFuse => fuses::resettable(self, &mut solid),
            Family::FuseClips => fuses::clips(self, &mut solid),
            Family::FuseHolder => fuses::holder(self, &mut solid),
            Family::TerminalBlock => terminal_block::terminal_block(self, &mut solid),
        }
        solid
    }

    /// The pad numbered first, 1 or A1, which a pin 1 mark stands beside.
    fn first(&self) -> Option<&Terminal> {
        let rank = |t: &&Terminal| match t.number.split_at(t.number.find(|c: char| c.is_ascii_digit())?) {
            ("" | "A", digits) => digits.parse::<u32>().ok(),
            _ => None,
        };
        self.terminals
            .iter()
            .filter(|t| rank(t).is_some())
            .min_by_key(|t| rank(t))
    }

    /// The terminals a lead stands on: all but a pad under the middle of a body with leads around it, which cools it.
    fn leads(&self) -> impl Iterator<Item = &Terminal> {
        let [length, width, _] = self.mm();
        let around = matches!(
            self.family,
            Family::Sot | Family::Soic | Family::Ssop | Family::Qfp | Family::Qfn
        );
        let under =
            move |t: &Terminal| around && t.at[0].abs() < width / 2.0 - 0.2 && t.at[1].abs() < length / 2.0 - 0.2;
        self.terminals.iter().filter(move |t| !under(t))
    }

    /// A pin 1 dot on top of a body `size` wide, in the corner nearest pad 1.
    fn mark(&self, solid: &mut solid::Solid, size: [f64; 2], top: f64, radius: f64) {
        let Some(first) = self.first() else { return };
        let corner = |i: usize| first.at[i].signum() * (size[i] / 2.0 - 2.0 * radius).max(0.0);
        solid.cylinder(
            solid::colour::MARK,
            [corner(0), corner(1)],
            [radius, radius],
            [top, top + 0.02],
        );
    }
}
