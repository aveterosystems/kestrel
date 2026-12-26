//! The air around a board, and what its copper and laminate are like.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The air and surroundings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Air {
    pub ambient_c: f64,
    /// Metres per second along the board. Zero is still air.
    pub speed: f64,
    /// Where moving air comes from. Without it every part gets fresh air, which is too kind to parts behind others.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wind_from: Option<WindFrom>,
    pub board: Standing,
    /// 0 to 1. Solder mask is about 0.9 and bare shiny copper about 0.05.
    pub emissivity: f64,
    /// W/m²K for each face, top first, in place of the worked-out cooling by air. Radiation is
    /// still added.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub film: Option<[f64; 2]>,
}

impl Default for Air {
    fn default() -> Self {
        Self {
            ambient_c: 25.0,
            speed: 0.0,
            wind_from: None,
            board: Standing::Flat,
            emissivity: 0.9,
            film: None,
        }
    }
}

/// How a board is held, which decides how still air moves past it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Standing {
    Upright,
    #[default]
    Flat,
}

/// The side of the board that the wind meets first, as it is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindFrom {
    Left,
    Right,
    Top,
    Bottom,
}

/// What the copper is like. The defaults are for ordinary boards.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Copper {
    /// Ohm metres at 20 °C.
    pub resistivity: f64,
    /// Rise in resistance per kelvin, relative to 20 °C.
    pub per_kelvin: f64,
    /// Thickness of the plating inside holes, in micrometres. IPC-6012 class 2 averages 20.
    pub plating_um: f64,
    /// What the stackup's thickness of the outer copper means. Without it, it counts as finished, which is what a
    /// maker reads in it, and every temperature is less sure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outer: Option<OuterCopper>,
    /// Ohm square metres of the solder between a pad and its pin.
    pub joint: f64,
    /// Finished thickness by layer name, in micrometres, in place of the board's own stackup.
    pub thickness_um: BTreeMap<String, f64>,
    /// What to take for vias whose hole in the file cannot be real, in millimetres. Without it they are a problem.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unset_hole_mm: Option<f64>,
}

/// What the thickness of outer copper stands for. Plating the holes puts as much on the faces of the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OuterCopper {
    /// All the copper on the finished board.
    Finished,
    /// The foil alone, before the holes are plated.
    Foil,
}

impl Default for Copper {
    fn default() -> Self {
        Self {
            // Annealed copper to IEC 60028.
            resistivity: 1.7241e-8,
            per_kelvin: 0.00393,
            plating_um: 20.0,
            outer: None,
            // SAC305 solder (1.3e-7 Ωm), 0.1 mm thick.
            joint: 1.3e-11,
            thickness_um: BTreeMap::new(),
            unset_hole_mm: None,
        }
    }
}

impl Copper {
    /// Ohm metres at a temperature in °C.
    pub fn resistivity_at(&self, celsius: f64) -> f64 {
        self.resistivity * (1.0 + self.per_kelvin * (celsius - 20.0))
    }
}

/// How well the board material between the copper carries heat, in W/mK.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Laminate {
    /// From one face to the other.
    pub through: f64,
    /// Along the board, where the glass helps.
    pub along: f64,
}

impl Default for Laminate {
    fn default() -> Self {
        // The middle of four laminates that were measured, listed in docs/SIMULATION.md.
        Self {
            through: 0.35,
            along: 0.75,
        }
    }
}
