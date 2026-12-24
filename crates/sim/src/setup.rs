//! What the user says about a board that its files cannot hold.

use std::collections::BTreeMap;

use ecad_model::Point;
use serde::{Deserialize, Serialize};

use crate::Signals;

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
    pub necks: Vec<Neck>,
    pub air: Air,
    pub copper: Copper,
    pub laminate: Laminate,
    /// What lines are held to. The power and heat solver does not look at it.
    #[serde(skip_serializing_if = "Signals::is_usual")]
    pub signals: Signals,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            version: VERSION,
            sources: vec![],
            loads: vec![],
            parts: vec![],
            necks: vec![],
            air: Air::default(),
            copper: Copper::default(),
            laminate: Laminate::default(),
            signals: Signals::default(),
        }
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
}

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
}

/// The heat a part gives off, and how it leaves.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartHeat {
    pub part: String,
    pub watts: f64,
    /// K/W, from the data sheet. Without it only the board under the part is worked out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub junction_to_board: Option<f64>,
    /// K/W. With it, heat also leaves through the top of the part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub junction_to_case: Option<f64>,
    /// The area of the part's top. Without it, the box around its pads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case_mm2: Option<f64>,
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
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Standing {
    Upright,
    #[default]
    Flat,
}

/// The air and surroundings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Air {
    pub ambient_c: f64,
    /// Metres per second along the board. Zero is still air.
    pub speed: f64,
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
            board: Standing::Flat,
            emissivity: 0.9,
            film: None,
        }
    }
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
    /// Ohm square metres of the solder between a pad and its pin.
    pub joint: f64,
    /// Finished thickness by layer name, in micrometres, in place of the board's own stackup.
    pub thickness_um: BTreeMap<String, f64>,
    /// What to take for vias whose hole in the file cannot be real, in millimetres. Without it they are a problem.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unset_hole_mm: Option<f64>,
}

impl Default for Copper {
    fn default() -> Self {
        Self {
            // Annealed copper to IEC 60028.
            resistivity: 1.7241e-8,
            per_kelvin: 0.00393,
            plating_um: 20.0,
            // SAC305 solder (1.3e-7 Ωm), 0.1 mm thick.
            joint: 1.3e-11,
            thickness_um: BTreeMap::new(),
            unset_hole_mm: None,
        }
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
        // FR-4 as measured by Azar and Graebner, SEMI-THERM XII, 1996.
        Self {
            through: 0.29,
            along: 0.81,
        }
    }
}

impl Copper {
    /// Ohm metres at a temperature in °C.
    pub fn resistivity_at(&self, celsius: f64) -> f64 {
        self.resistivity * (1.0 + self.per_kelvin * (celsius - 20.0))
    }
}

impl Setup {
    pub fn from_json(text: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Head {
            version: Option<u32>,
        }
        let broken = |e: serde_json::Error| format!("The simulation setup cannot be read: {e}.");
        let head: Head = serde_json::from_str(text).map_err(broken)?;
        match head.version {
            None => Err("The simulation setup has no version number, so it cannot be read safely.".into()),
            Some(v) if v > VERSION => {
                Err("The simulation setup was saved by a newer version of this program. Update to open it.".into())
            }
            Some(_) => serde_json::from_str(text).map_err(broken),
        }
    }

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
        s.necks.clear();
        s.air = Air::default();
        s
    }

    /// Everything that makes no sense as a number, in words that say what to change.
    pub(crate) fn mistakes(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut need = |ok: bool, text: String| {
            if !ok {
                out.push(text);
            }
        };
        let zero_up = |v: f64| v.is_finite() && v >= 0.0;
        for s in &self.sources {
            let n = &s.name;
            need(s.volts.is_finite(), format!("Source {n} needs a voltage."));
            need(
                zero_up(s.ohms) && zero_up(s.pin_ohms),
                format!("Source {n} needs a resistance of zero or more."),
            );
        }
        for l in &self.loads {
            let n = &l.name;
            let (Demand::Amps(v) | Demand::Watts(v)) = l.draws;
            need(
                zero_up(v),
                format!("Load {n} needs a current or power of zero or more."),
            );
            let pins = l.pin_ohms.is_none_or(|v| v.is_finite() && v > 0.0);
            need(
                pins,
                format!("Load {n} needs a pin resistance above zero, or none at all."),
            );
        }
        for p in &self.parts {
            let n = &p.part;
            need(zero_up(p.watts), format!("Part {n} needs a power of zero or more."));
            need(
                p.junction_to_case.is_none() || p.junction_to_board.is_some(),
                format!("Part {n} has a junction-to-case figure but no junction-to-board one. Give both, or neither."),
            );
            for v in [p.junction_to_board, p.junction_to_case, p.case_mm2]
                .into_iter()
                .flatten()
            {
                need(
                    v.is_finite() && v > 0.0,
                    format!("Part {n} has a thermal figure that is not above zero."),
                );
            }
        }
        for n in &self.necks {
            need(
                n.ends[0] != n.ends[1],
                format!("Neck {} needs two different ends.", n.name),
            );
        }
        let air = &self.air;
        need(
            (-273.15..1000.0).contains(&air.ambient_c),
            "The ambient temperature is outside any real range.".into(),
        );
        need(zero_up(air.speed), "The air speed must be zero or more.".into());
        need(
            (0.0..=1.0).contains(&air.emissivity),
            "The emissivity must be between 0 and 1.".into(),
        );
        need(
            air.film.is_none_or(|f| f.iter().all(|&v| zero_up(v))),
            "The cooling of each face must be zero or more.".into(),
        );
        let c = &self.copper;
        need(
            c.resistivity.is_finite() && c.resistivity > 0.0,
            "The copper resistivity must be above zero.".into(),
        );
        need(
            zero_up(c.per_kelvin),
            "The copper temperature coefficient must be zero or more.".into(),
        );
        need(
            c.joint.is_finite() && c.joint > 0.0,
            "The solder joint resistance must be above zero.".into(),
        );
        need(
            c.plating_um.is_finite() && c.plating_um > 0.0,
            "The hole plating must be thicker than zero.".into(),
        );
        need(
            c.unset_hole_mm.is_none_or(|v| (0.05..=10.0).contains(&v)),
            "The size for unset holes must be from 0.05 to 10 mm.".into(),
        );
        let l = &self.laminate;
        let real = |v: f64| v.is_finite() && v > 0.0;
        need(
            real(l.through) && real(l.along),
            "The laminate must conduct some heat: use figures above zero.".into(),
        );
        for (layer, t) in &c.thickness_um {
            need(
                t.is_finite() && *t > 0.0,
                format!("The copper on {layer} must be thicker than zero."),
            );
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setup_survives_saving() {
        let pins = |net: &str| Pins {
            part: "U1".into(),
            net: net.into(),
            pads: vec!["3".into()],
        };
        let setup = Setup {
            sources: vec![Supply {
                name: "Buck".into(),
                volts: 3.3,
                from: pins("+3V3"),
                to: Some(pins("GND")),
                ..Default::default()
            }],
            loads: vec![Load {
                name: "CPU".into(),
                draws: Demand::Watts(4.5),
                from: pins("+3V3"),
                pin_ohms: Some(0.002),
                ..Default::default()
            }],
            necks: vec![Neck {
                name: "A".into(),
                net: "+3V3".into(),
                layer: "F.Cu".into(),
                ends: [Point::mm(1.0, 2.0), Point::mm(3.0, 2.0)],
            }],
            ..Default::default()
        };
        let text = setup.to_json();
        assert!(
            text.contains("\"version\": 1") && text.contains("\"watts\": 4.5"),
            "{text}"
        );
        assert_eq!(Setup::from_json(&text), Ok(setup));
    }

    #[test]
    fn files_that_would_be_misread_are_refused() {
        for text in [r#"{"version": 2}"#, r#"{}"#, r#"{"version": 1, "sauces": []}"#, "{"] {
            assert!(Setup::from_json(text).is_err(), "{text}");
        }
        assert_eq!(Setup::from_json(r#"{"version": 1}"#), Ok(Setup::default()));
    }
}
