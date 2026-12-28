//! Kestrel's own 3D models, built from a package's sizes for a part whose model file cannot be found or read.
//! Each has the shape its kind is known by, one look for every part, and nobody's library copied.
//!
//! - `names`: what a footprint's name or a model's file name says about the package, in KiCad's and EasyEDA's styles
//! - `standard`: the sizes a family has when no name gives them
//! - `pads`: the pads and the courtyard, seen the way a model is
//! - `layout`: which family, which sizes, and where the package sits over its pads
//! - `turn`: which way a package lies on its footprint
//! - `outlined`: the same for parts whose names give no sizes, from the body drawn in the footprint
//! - `heights`, `series`, `series_connectors`, `series_controls`, `series_modules`: how high those parts stand, by their names and their makers' datasheets
//! - `usual`: how high they usually are, where neither says it
//! - `drawing`: what the footprint draws beside the outline, such as a shaft or a window
//! - `build`: which builder makes which family
//! - `solid`: boxes, cylinders and balls as coloured triangles
//! - `prism`: solids over an outline of any shape
//! - `ears`: a flat outline as triangles
//! - `small`: chip parts, inductors, diodes and crystals
//! - `leaded`: SOT, SOIC, SSOP and QFP with gull-wing leads, QFN and DFN, and BGA
//! - `lights`: LEDs for surface mounting, optical sensors and light pipes
//! - `sockets`: DIP and SIP packages, and sockets for packages
//! - `through_hole`: electrolytics, LEDs and tactile switches
//! - `connectors`: pin headers, sockets and USB-C sockets
//! - `cases`: relays, power modules, transformers in a case, and buzzers
//! - `tabbed`: transistor packages with a cooling tab
//! - `cans`: metal cans and TO-92
//! - `axial`: diodes with a lead at each end
//! - `windings`: transformers with an open core, and toroids
//! - `fuses`: fuses, gas discharge tubes, and what holds fuses
//! - `terminal_block`: terminal blocks for wires
//! - `shroud`: headers for plugs on wires
//! - `strips`: socket strips, card edge sockets and board-to-board connectors
//! - `flex`: connectors for flat and flexible cables
//! - `wires`: wires soldered to the board
//! - `jacks`: jacks with a round opening, for audio, power and optical fibre
//! - `shells`: modular jacks, USB, cages and card sockets
//! - `coaxial`: coaxial and other connectors with a barrel
//! - `power_plugs`: battery connectors and banana sockets
//! - `posts`: pins, test points, spring contacts and terminals for a bolt
//! - `controls`: potentiometers, trimmers and encoders
//! - `switches`: keys, tactile, slide and rocker switches
//! - `cells`: batteries and what holds them
//! - `boards`: radio modules, development boards and shields
//! - `displays`: LCD and OLED displays, and digits of seven segments
//! - `sensors`: sensors, antennas and chips with several terminals
//! - `cooling`: heatsinks and valves
//! - `tails`: how the contacts of connectors reach the board
//! - `kinds`: which kinds begin with which maker's or series' name, and their colours
//! - `fit`: whether the leads land on the pads and the model stays inside the courtyard

mod axial;
mod boards;
mod build;
mod cans;
mod cases;
mod cells;
mod coaxial;
mod connectors;
mod controls;
mod cooling;
mod displays;
mod drawing;
mod ears;
mod family;
mod fit;
mod flex;
mod fuses;
mod heights;
mod jacks;
mod kinds;
mod layout;
mod leaded;
mod lights;
mod names;
mod outlined;
pub mod pads;
mod posts;
mod power_plugs;
mod prism;
mod sensors;
mod series;
mod series_connectors;
mod series_controls;
mod series_modules;
mod shells;
mod shroud;
mod small;
mod sockets;
pub mod solid;
mod standard;
mod strips;
mod switches;
mod tabbed;
mod tails;
mod terminal_block;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_connectors;
#[cfg(test)]
mod tests_controls;
#[cfg(test)]
mod tests_families;
#[cfg(test)]
mod tests_libraries;
#[cfg(test)]
mod tests_modules;
#[cfg(test)]
mod tests_names;
#[cfg(test)]
mod tests_outlined;
#[cfg(test)]
mod tests_packages;
#[cfg(test)]
mod tests_wound;
mod through_hole;
mod turn;
mod usual;
mod windings;
mod wires;

use std::sync::Arc;

use ecad_model::{Footprint, Layer, Nm, to_mm};
use ecad_step::Mesh;

use drawing::Drawing;
use turn::Turn;

pub use family::Family;
pub use heights::Height;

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
    /// The holes that belong to no pad with a number, as the package sees them.
    holes: Vec<[f64; 2]>,
    /// How the package lies on the footprint.
    turn: Turn,
    /// The middle of the package, in millimetres from the footprint's origin as a model sees it.
    centre: [f64; 2],
    /// The colour of a LED, from its name.
    light: Option<ecad_step::Colour>,
    form: Form,
    /// What the footprint draws of it beside its outline.
    drawing: Drawing,
    /// Its names in upper case, for what they alone tell, such as which side a tab is on.
    name: String,
    /// The colour of its plastic, for kinds that come in several.
    housing: ecad_step::Colour,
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
    let mut generic = outlined.or_else(|| layout::lay_out(footprint, layers, &names))?;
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
        let turn = |[a, b, c]: [f32; 3]| {
            let [a, b] = self.turn.out([a, b]);
            [a, b, c]
        };
        for vertex in mesh.pieces.iter_mut().flat_map(|p| &mut p.vertices) {
            let [a, b, c] = turn(vertex.at);
            vertex.at = [a + x, b + y, c];
            vertex.normal = turn(vertex.normal);
        }
        mesh
    }

    /// The boxes and cylinders it is built of, where [`Generic::mesh`] has them, but for its leads through the board and
    /// its gull wings: whoever goes on from it by hand shapes those from the pads.
    pub fn plain(&self) -> Vec<solid::Plain> {
        let solid = self.solid();
        let has_wings = self.has_wings();
        let is_lead = |plain: &&solid::Plain| {
            (has_wings || plain.min[2] < -0.02) && [solid::colour::TIN, solid::colour::GOLD].contains(&plain.colour)
        };
        let [x, y] = self.centre;
        let place = |plain: &solid::Plain| {
            let ([a, b, low], [c, d, high]) = (plain.min, plain.max);
            let (p, q) = (self.turn.out([a, b]), self.turn.out([c, d]));
            solid::Plain {
                min: [p[0].min(q[0]) + x, p[1].min(q[1]) + y, low],
                max: [p[0].max(q[0]) + x, p[1].max(q[1]) + y, high],
                along: match plain.along {
                    level @ 0..=1 if self.turn.0 % 2 == 1 => 1 - level,
                    along => along,
                },
                ..*plain
            }
        };
        solid
            .plain()
            .iter()
            .filter(|plain| !is_lead(plain))
            .map(place)
            .collect()
    }

    /// Whether its leads are gull wings, from the side of the body down to the pads.
    pub fn has_wings(&self) -> bool {
        matches!(self.family, Family::Sot | Family::Soic | Family::Ssop | Family::Qfp)
    }

    /// The sizes in millimetres, as the builders take them.
    fn mm(&self) -> [f64; 3] {
        [self.sizes.length, self.sizes.width, self.sizes.height].map(to_mm)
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
