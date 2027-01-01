//! The lines a model writes: its `.model` line, if it needs one, and the line of its element.
//!
//! Ported from KiCad: eeschema/sim/spice_generator.cpp and the generators of
//! sim_model_ideal.cpp, sim_model_behavioral.cpp, sim_model_source.cpp, sim_model_switch.cpp,
//! sim_model_tline.cpp, sim_model_r_pot.cpp and sim_model_raw_spice.cpp.
//! Copyright (C) 2022 Mikolaj Wielgus
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use super::{Kind, Model, sources};
use crate::value::{general, number, to_spice};

/// One part as an element of the netlist.
#[derive(Clone, Debug)]
pub struct Element {
    pub reference: String,
    /// The numbers of the part's pins, and beside them the nets they are on.
    pub pin_numbers: Vec<String>,
    pub nets: Vec<String>,
    pub model: Model,
    /// What its element line names as its model, made unique among `.model` lines.
    pub model_name: String,
    /// Its tolerance as written, such as `±1%`, for [`crate::runs::tolerance`]. Empty if none.
    pub tolerance: String,
}

impl Element {
    /// The element's name, its reference with the letter its kind needs, as `VDC1` or `XU1`.
    pub fn name(&self) -> String {
        let prefix = self.model.prefix();
        if !self.reference.is_empty() && self.reference.starts_with(prefix) {
            self.reference.clone()
        } else {
            format!("{prefix}{}", self.reference)
        }
    }

    /// The name of the model before it is made unique.
    pub fn proposed_model_name(&self) -> String {
        if self.model.base_name.is_empty() {
            return format!("__{}", self.reference);
        }
        if self.needs_model_line() {
            return format!("{}.{}", self.reference, self.model.base_name);
        }
        self.model.base_name.clone()
    }

    /// Whether the netlist needs a `.model` line of its own for it: it is built in, or it changes
    /// what its library has.
    pub fn needs_model_line(&self) -> bool {
        let Some(kind) = self.model.kind else {
            return !self.model.has_base;
        };
        if kind.kind == Kind::Subcircuit {
            return false;
        }
        if !self.model.has_base || self.model.base_name.is_empty() {
            return true;
        }
        let changed = |p: &&super::Param| !p.instance && !p.value.is_empty() && p.value != p.base;
        self.model
            .params
            .iter()
            .any(|p| changed(&p) && !same_number(&p.value, &p.base))
    }

    /// Its `.model` line, or nothing.
    pub fn model_line(&self) -> String {
        let Some(kind) = self.model.kind.filter(|_| self.needs_model_line()) else {
            return String::new();
        };
        let name = &self.model_name;
        match kind.kind {
            Kind::Line => return self.line_model(),
            Kind::Potentiometer => return self.potentiometer_model(),
            Kind::Ideal | Kind::Behavioural | Kind::Source | Kind::Controlled | Kind::Raw => return String::new(),
            _ => {}
        }
        let head = format!(".model {name} ");
        let mut out = head.clone() + kind.model_type;
        if !kind.default_level && !kind.level.is_empty() {
            out += &format!(" level={}", kind.level);
        }
        if !kind.version.is_empty() {
            out += &format!(" version={}", kind.version);
        }
        out.push('\n');
        let empty = out.len();
        let indent = " ".repeat(head.len() - 1);
        for param in self.model.params.iter().filter(|p| !p.instance) {
            let value = to_spice(param.taken());
            if !value.is_empty() {
                out += &format!("+{indent}{}={value}\n", spice_param_name(kind, &param.name));
            }
        }
        if out.len() == empty && kind.model_type.is_empty() {
            return String::new();
        }
        out
    }

    /// Its element line.
    pub fn item_line(&self) -> String {
        let Some(kind) = self.model.kind else {
            if self.model.raw.is_some() {
                return self.line(&self.raw_rest());
            }
            return self.line(&format!(" {}", self.model_name));
        };
        let first = || self.model.params.first().map_or(String::new(), |p| to_spice(p.taken()));
        match kind.kind {
            Kind::Ideal if first().is_empty() => String::new(),
            Kind::Ideal => self.line(&format!(" {}", first())),
            Kind::Behavioural if ["V", "I"].contains(&kind.device) => {
                self.line(&format!(" {}={}", kind.device, first()))
            }
            Kind::Behavioural => self.line(&format!(" {}", first())),
            Kind::Source => self.line(&format!(
                " {}",
                sources::line(kind.field, kind.function, &self.model.params)
            )),
            Kind::Controlled => {
                let by_current = ["H", "F"].contains(&kind.device);
                self.line(&format!(
                    " {}",
                    sources::controlled_line(by_current, &self.model.params)
                ))
            }
            Kind::Switch => self.switch_line(),
            Kind::Raw => self.line(&self.raw_rest()),
            _ => self.line(&format!(" {}{}", self.model_name, self.instance_params())),
        }
    }

    fn line(&self, rest: &str) -> String {
        format!(
            "{}{}{rest}\n",
            self.name(),
            self.pins_text(&self.model.pins.iter().collect::<Vec<_>>())
        )
    }

    /// The nets of the model's pins in order. One that no pin of the symbol is on gets a net of
    /// its own.
    fn pins_text(&self, pins: &[&super::Pin]) -> String {
        // SPICE written in the fields without pins takes all of the symbol's, in order.
        if self.model.raw.is_some() && pins.is_empty() {
            return self.nets.iter().map(|n| format!(" {n}")).collect();
        }
        let mut unconnected = 0;
        let mut out = String::new();
        for pin in pins {
            match self.pin_numbers.iter().position(|n| *n == pin.symbol_pin) {
                Some(at) => out += &format!(" {}", self.nets[at]),
                None => {
                    out += &format!(" NC-{}-{unconnected}", self.reference);
                    unconnected += 1;
                }
            }
        }
        out
    }

    fn instance_params(&self) -> String {
        let given = self.model.params.iter().filter(|p| p.instance);
        let written = given.filter_map(|p| {
            let value = to_spice(p.taken());
            (!value.is_empty()).then(|| {
                if value == "1" && is_flag(&p.name) {
                    format!(" {}", p.name)
                } else {
                    format!(" {}={value}", p.name)
                }
            })
        });
        written.collect()
    }

    fn raw_rest(&self) -> String {
        let text = self.model.raw.as_ref().map_or("", |r| &r.text);
        format!(" {}", to_spice(text))
    }

    /// A switch controlled by a voltage has its control pins last; one controlled by a current
    /// measures it through a source of no voltage between its control pins.
    fn switch_line(&self) -> String {
        let pins = &self.model.pins;
        let by_current = self.model.kind.is_some_and(|k| k.field == "I");
        let ic = self.model.param("ic").map_or(String::new(), |p| p.taken().to_owned());
        let ic = if ic == "none" { String::new() } else { format!(" {ic}") };
        let ordered: Vec<&super::Pin> = if by_current {
            vec![&pins[2], &pins[3]]
        } else {
            vec![&pins[2], &pins[3], &pins[0], &pins[1]]
        };
        let element = format!("{}{}", self.name(), self.pins_text(&ordered));
        if !by_current {
            return format!("{element} {}{ic}\n", self.model_name);
        }
        let source = self.control_source();
        let control = self.pins_text(&[&pins[0], &pins[1]]);
        format!("{source}{control} 0\n{element} {source} {}{ic}\n", self.model_name)
    }

    /// The source that measures the current controlling a switch.
    pub(crate) fn control_source(&self) -> String {
        format!("V__{}", self.reference)
    }

    fn line_model(&self) -> String {
        let value = |name: &str| self.model.param(name).map_or(String::new(), |p| p.taken().to_owned());
        let name = &self.model_name;
        if self.model.kind.is_some_and(|k| k.field.is_empty()) {
            let (Some(z0), Some(td)) = (number(&value("z0")), number(&value("td"))) else {
                return format!(".model {name} LTRA()\n");
            };
            let (l, c) = (general(td * z0), general(td / z0));
            return format!(".model {name} LTRA( r=0 l={l} g=0 c={c} len=1 )\n");
        }
        let or = |key: &str, usual: &str| {
            Some(to_spice(&value(key)))
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| usual.into())
        };
        let [r, l, g, c] = ["r", "l", "g", "c"].map(|key| or(key, "0"));
        format!(".model {name} LTRA( r={r} l={l} g={g} c={c} len={} )\n", or("len", "1"))
    }

    fn potentiometer_model(&self) -> String {
        let value = |key: &str| self.model.param(key).map_or(String::new(), |p| to_spice(p.taken()));
        let r = Some(value("r")).filter(|v| !v.is_empty()).unwrap_or_else(|| "0".into());
        let position = value("pos");
        let name = &self.model_name;
        if position.is_empty() {
            format!(".model {name} potentiometer( r={r} )\n")
        } else {
            format!(".model {name} potentiometer( r={r} position={position} )\n")
        }
    }
}

/// The name SPICE gives a parameter on a `.model` line. A switch's threshold and hysteresis are
/// `vt` and `vh`, or `it` and `ih`; KiCad marks model parameters that share a name with an
/// instance one with `_`.
fn spice_param_name(kind: &super::Type, name: &str) -> String {
    let lower = name.to_lowercase();
    if kind.kind == Kind::Switch {
        let by_current = kind.field == "I";
        return match lower.as_str() {
            "thr" => (if by_current { "it" } else { "vt" }).into(),
            "his" => (if by_current { "ih" } else { "vh" }).into(),
            _ => lower,
        };
    }
    name.strip_suffix('_').unwrap_or(name).to_owned()
}

fn is_flag(name: &str) -> bool {
    ["off", "thermal", "xpart"].contains(&&*name.to_lowercase())
}

fn same_number(a: &str, b: &str) -> bool {
    matches!((number(a), number(b)), (Some(x), Some(y)) if x == y)
}
