//! What the user says about a board that its files cannot hold.
//!
//! `cables` holds what leaves the board by wire, `heatsinks` what stands on its parts, `readings` what was measured on it,
//! `surroundings` the air and the materials, `targets` what is asked of lines and `ripple` what is asked of supplies and `emitting` what emissions are judged against. `protocols` says what each net
//! carries, `drives` what is at the ends of one, and `mistakes` finds what makes no sense. `basis` says where a figure is
//! from, and `loads` takes supplies, loads and warm parts out of a setup and puts them back.

mod basis;
mod cables;
mod drives;
mod emitting;
mod heatsinks;
mod loads;
mod mistakes;
mod protocols;
mod readings;
mod ripple;
mod surroundings;
mod targets;
#[cfg(test)]
mod tests;

use ecad_model::{Nm, Point};
use serde::{Deserialize, Serialize};

pub use basis::Basis;
pub use cables::{Cable, gauge_mm2, mm2_gauge};
pub use drives::{Attached, Drive, End, Pin};
pub use emitting::{
    Emitting, Switched, USUAL_CABLE, USUAL_LINE, USUAL_SWING, USUAL_SWITCH_AMPS, USUAL_SWITCH_RISE, USUAL_SWITCHING,
    converter_guess, signal_guess,
};
pub use heatsinks::{FinRun, Heatsink, PlateFins, RatedSink, SinkKind};
pub use loads::Loads;
pub use protocols::{Carried, Carrier, Protocol};
pub use readings::{Expected, Measured, Reading};
pub use ripple::{Ripple, USUAL_REGULATOR, USUAL_RIPPLE};
pub use surroundings::{Air, Copper, Laminate, OuterCopper, Standing, WindFrom};
pub use targets::{Profile, Rise, Signals, Target};

/// The newest version this code can read. Raise it when an older reader would misunderstand a file.
pub const VERSION: u32 = 1;

/// Power, heat and surroundings for one board, saved as JSON beside the project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Setup {
    pub version: u32,
    pub sources: Vec<Supply>,
    pub loads: Vec<Load>,
    pub parts: Vec<PartHeat>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cables: Vec<Cable>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub heatsinks: Vec<Heatsink>,
    /// What was measured on the real board, which makes the other temperatures surer.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub readings: Vec<Reading>,
    pub necks: Vec<Neck>,
    pub air: Air,
    pub copper: Copper,
    pub laminate: Laminate,
    /// What lines are held to. The power and heat solver does not look at it.
    #[serde(skip_serializing_if = "Signals::is_usual")]
    pub signals: Signals,
    /// What supplies may ripple by, for their decoupling. The power and heat solver does not look at it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ripples: Vec<Ripple>,
    /// What emissions are judged against. The power and heat solver does not look at it.
    #[serde(skip_serializing_if = "Emitting::is_usual")]
    pub emissions: Emitting,
    /// How thick the finished board was ordered, in nanometres.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ordered_thickness: Option<Nm>,
    /// What the board may reach, in °C. The solver does not look at it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub board_limit_c: Option<f64>,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            version: VERSION,
            sources: vec![],
            loads: vec![],
            parts: vec![],
            cables: vec![],
            heatsinks: vec![],
            readings: vec![],
            necks: vec![],
            air: Air::default(),
            copper: Copper::default(),
            laminate: Laminate::default(),
            signals: Signals::default(),
            ripples: vec![],
            emissions: Emitting::default(),
            ordered_thickness: None,
            board_limit_c: None,
        }
    }
}

impl Setup {
    /// Reads a saved setup. The error says in words what is wrong with it.
    pub fn from_json(text: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Head {
            version: Option<u32>,
        }
        let broken = |e: serde_json::Error| format!("Couldn't read the simulation setup: {e}.");
        let head: Head = serde_json::from_str(text).map_err(broken)?;
        match head.version {
            None => Err("The simulation setup has no version number.".into()),
            Some(v) if v > VERSION => Err("The simulation setup is from a newer version. Update to open it.".into()),
            Some(_) => {
                let mut saved = serde_json::from_str(text).map_err(broken)?;
                targets::move_edges(&mut saved);
                serde_json::from_value(saved).map_err(broken)
            }
        }
    }

    /// The text to save beside the project.
    pub fn to_json(&self) -> String {
        // Plain numbers and strings under string keys: there is nothing here that can fail.
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// This setup without the numbers that leave the mesh as it is. Two setups that agree on this
    /// share one.
    pub(crate) fn shape(&self) -> Self {
        let mut s = self.clone();
        s.sources.iter_mut().for_each(|v| v.volts = 0.0);
        s.loads.iter_mut().for_each(|l| l.draws = Demand::Amps(0.0));
        s.parts.iter_mut().for_each(|p| p.watts = 0.0);
        for c in &mut s.cables {
            (c.mm2, c.bare, c.guessed, c.amps) = (0.0, false, false, None);
        }
        s.forget_bases();
        s.readings.clear();
        s.necks.clear();
        s.air = Air::default();
        s.signals = Signals::default();
        s.ripples.clear();
        s.emissions = Emitting::default();
        (s.ordered_thickness, s.board_limit_c) = (None, None);
        s
    }
}

/// Some pads of one part, all on one net.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pins {
    pub part: String,
    pub net: String,
    /// Pad numbers. Empty means every pad of the part on this net.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pads: Vec<String>,
}

/// Something that gives a steady voltage, such as a regulator, a battery or a connector.
///
/// Zero volts with some resistance stands for a part that passes current on, such as a ferrite
/// bead, a fuse or a shunt: `from` and `to` are then its two ends.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Supply {
    pub name: String,
    pub volts: f64,
    /// Resistance inside the source.
    #[serde(default)]
    pub ohms: f64,
    pub from: Pins,
    /// Where the current comes back. Without it the return path is taken as perfect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Pins>,
    /// Resistance of each pin's own connection.
    #[serde(default)]
    pub pin_ohms: f64,
    /// Where its figures are from.
    #[serde(default, skip_serializing_if = "Basis::is_plain")]
    pub basis: Basis,
}

/// Something that draws current.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Load {
    pub name: String,
    pub draws: Demand,
    pub from: Pins,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Pins>,
    /// Resistance of each pin's own connection, after which all pins join inside the part.
    /// Without it every pin carries the same current.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin_ohms: Option<f64>,
    /// Where its current is from.
    #[serde(default, skip_serializing_if = "Basis::is_plain")]
    pub basis: Basis,
}

/// How much a load takes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Demand {
    Amps(f64),
    /// Takes more current as its voltage falls.
    Watts(f64),
}

impl Default for Demand {
    fn default() -> Self {
        Self::Amps(0.0)
    }
}

/// The heat a part gives off, and how it leaves.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartHeat {
    pub part: String,
    pub watts: f64,
    /// K/W, from the data sheet: all the way to a board of one temperature, or to the tab. Without it the chip is not
    /// worked out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub junction_to_board: Option<f64>,
    /// K/W from the chip to the middle of the part's top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub junction_to_case: Option<f64>,
    /// The metal in the body that the chip sits on, such as a slug, seen from the top. It makes most of the body as warm as
    /// the chip. Without it, the body is taken to be halfway between chip and leads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metal_mm2: Option<f64>,
    /// The area of the part that air passes. Without it, the top and the sides of its body, or else the box around its
    /// pads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case_mm2: Option<f64>,
    /// From the board to the part's top, as its 3D model has it. Without it, what the standard says of its package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height_mm: Option<f64>,
    /// From the seating plane to the underside of the body: A1 on a package drawing. Without it, as for the height.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stand_off_mm: Option<f64>,
    /// Where its watts are from.
    #[serde(default, skip_serializing_if = "Basis::is_plain")]
    pub basis: Basis,
}

/// A line drawn across some copper, to ask how much current crosses it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Neck {
    pub name: String,
    pub net: String,
    pub layer: String,
    /// Ends in nanometres, clear of the copper on both sides.
    #[serde(with = "ends")]
    pub ends: [Point; 2],
}

mod ends {
    use super::*;
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &[Point; 2], s: S) -> Result<S::Ok, S::Error> {
        v.map(|p| [p.x, p.y]).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[Point; 2], D::Error> {
        Ok(<[[i64; 2]; 2]>::deserialize(d)?.map(|[x, y]| Point::new(x, y)))
    }

    /// The same for a single place.
    pub mod one {
        use super::*;

        pub fn serialize<S: Serializer>(p: &Point, s: S) -> Result<S::Ok, S::Error> {
            [p.x, p.y].serialize(s)
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Point, D::Error> {
            <[i64; 2]>::deserialize(d).map(|[x, y]| Point::new(x, y))
        }
    }
}
