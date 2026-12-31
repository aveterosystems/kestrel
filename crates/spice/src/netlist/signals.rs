//! The signals of a circuit by the names a plot gives them: the voltage of a net, the current into a pin, or
//! why there is none.
//!
//! The names are KiCad's, eeschema/sim/spice_generator.cpp, sim_model_ngspice.cpp and sim_model_subckt.cpp,
//! CurrentNames, and those `.probe alli` of ngspice gives other parts. A current is positive into the pin, as
//! the ngspice manual has it for sources (4.1, "from the positive node, through the source, to the negative
//! node") and for `.probe` (11.6.5.1). A part with two pins has one current, positive into its first.
//! Copyright (C) 2022 Mikolaj Wielgus
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use super::{Netlist, spice_name};
use crate::model::{Element, Kind};

/// The current of a pin.
#[derive(Clone, Debug, PartialEq)]
pub struct Current {
    /// Its name in a plot, such as `I(R1)` or `I(Q1:c)`.
    pub signal: String,
    /// The number of the pin it is positive into, which for a part of two pins is always its first.
    pub into: String,
}

impl Netlist {
    /// The signal of a net's voltage, such as `V(/out)`, from the net's name on the schematic. Or why there is none.
    pub fn voltage_of(&self, net: &str) -> Result<String, String> {
        let node = spice_name(net, &mut 0);
        if node == "0" || node.eq_ignore_ascii_case("gnd") {
            return Err("Ground is 0 V. Every voltage is measured from it.".into());
        }
        match self
            .node(&node)
            .or_else(|| self.is_in_directives(&node).then_some(&node))
        {
            Some(_) => Ok(self.signal(&format!("v({node})"))),
            None => Err("No simulated part is on this net.".into()),
        }
    }

    /// The signal of the current into a pin, by the part's reference and the pin's number. Or why there is none.
    pub fn current_into(&self, reference: &str, pin: &str) -> Result<Current, String> {
        let part = self.elements.iter().find(|e| e.reference == reference);
        match part.filter(|e| e.model.enabled) {
            Some(part) if !part.model.is_usable() => Err(format!("{reference} has no simulation model.")),
            Some(part) => part.current_into(pin),
            None => Err(format!("{reference} is excluded from simulation.")),
        }
    }

    /// The part and the pin that a current is positive into.
    pub fn pin_of(&self, signal: &str) -> Option<(&str, &str)> {
        let is_it = |c: Current, pin: &str| c.into == pin && c.signal.eq_ignore_ascii_case(signal);
        self.simulated().find_map(|part| {
            let mut pins = part.pin_numbers.iter();
            let pin = pins.find(|pin| part.current_into(pin).is_ok_and(|c| is_it(c, pin)))?;
            Some((part.reference.as_str(), pin.as_str()))
        })
    }

    /// The signal of one of ngspice's vectors as KiCad names it, with the case of the schematic:
    /// `v(/out)` is `V(/Out)`, `i(r1)` is `I(R1)`. Others, such as `v-sweep`, stay as they are.
    pub fn signal(&self, vector: &str) -> String {
        self.known(vector).unwrap_or_else(|| match vector.get(..2) {
            Some(quantity @ ("v(" | "i(")) => format!("{}{}", quantity.to_uppercase(), &vector[2..]),
            _ => vector.to_owned(),
        })
    }

    /// Whether a vector is of a net or a pin of the schematic, or is one the analysis gives. Nodes inside a model
    /// aren't: ngspice names them with a dot or a hash, as `v(xu1.4)` and `v(q1#collCI)`.
    pub fn is_on_schematic(&self, vector: &str) -> bool {
        self.known(vector).is_some() || !vector.contains(['.', ':', '#'])
    }

    /// The signal of a vector that is of a net or a part.
    fn known(&self, vector: &str) -> Option<String> {
        let inside = |quantity: &str| vector.strip_prefix(quantity)?.strip_suffix(')');
        if let Some(node) = inside("v(") {
            return self.node(node).map(|net| format!("V({net})"));
        }
        let (name, pin) = inside("i(").map(|name| name.split_once(':').unwrap_or((name, "")))?;
        let names = |e: &'_ Element| [e.name(), e.control_source()];
        let mut parts = self.simulated().flat_map(|e| names(e).map(|name| (e, name)));
        let (part, name) = parts.find(|(_, known)| known.eq_ignore_ascii_case(name))?;
        if pin.is_empty() {
            return Some(format!("I({name})"));
        }
        let named = part.model.pins.iter().find(|p| p.name.eq_ignore_ascii_case(pin));
        let is_subcircuit = part.model.kind.is_some_and(|k| k.kind == Kind::Subcircuit);
        let pin = named.filter(|_| is_subcircuit).map_or(pin, |p| &p.name);
        Some(format!("I({name}:{pin})"))
    }

    fn simulated(&self) -> impl Iterator<Item = &Element> {
        self.elements.iter().filter(|e| e.model.enabled)
    }

    /// The name of a node as the schematic writes it, when a part of the netlist is on it.
    fn node(&self, name: &str) -> Option<&String> {
        let mut nets = self.simulated().flat_map(Element::nets_in_use);
        nets.find(|net| net.eq_ignore_ascii_case(name))
    }

    /// Whether a line of SPICE written on a sheet puts a part on a node.
    fn is_in_directives(&self, node: &str) -> bool {
        let lines = self.directives.iter().flat_map(|d| d.lines());
        let mut parts = lines.filter(|line| !line.trim_start().starts_with(['.', '*']));
        parts.any(|line| {
            line.split_whitespace()
                .skip(1)
                .any(|word| word.eq_ignore_ascii_case(node))
        })
    }
}

impl Element {
    /// SPICE written in the fields without pins takes all of the symbol's.
    fn takes_all_pins(&self) -> bool {
        self.model.raw.is_some() && self.model.pins.is_empty()
    }

    /// The nets that its line in the netlist names.
    fn nets_in_use(&self) -> impl Iterator<Item = &String> {
        let on_model = |number: &str| self.model.pins.iter().any(|p| p.symbol_pin == number);
        let pins = self.pin_numbers.iter().zip(&self.nets);
        pins.filter(move |(number, _)| self.takes_all_pins() || on_model(number))
            .map(|(_, net)| net)
    }

    fn current_into(&self, pin: &str) -> Result<Current, String> {
        let (name, part) = (self.name(), &self.reference);
        // The pins of the symbol in the order of the model's.
        let numbers: Vec<&str> = match self.takes_all_pins() {
            true => self.pin_numbers.iter().map(String::as_str).collect(),
            false => self.model.pins.iter().map(|p| p.symbol_pin.as_str()).collect(),
        };
        let at = numbers.iter().position(|number| *number == pin);
        let at = at.ok_or_else(|| format!("Pin {pin} of {part} isn't in its simulation model."))?;
        let through = |name: &str, first: usize| {
            Ok(Current {
                signal: format!("I({name})"),
                into: numbers[first].to_owned(),
            })
        };
        let own = |terminal: &str| {
            Ok(Current {
                signal: format!("I({name}:{terminal})"),
                into: pin.to_owned(),
            })
        };
        let none = || Err(format!("ngspice gives no current for pin {pin} of {part}."));
        let kind = self.model.kind.map(|k| (k.kind, k.field));
        let terminals: &[&str] = match name.to_ascii_uppercase().as_bytes().first() {
            // Its control pins come first in the model. One controlled by a current measures it with a source.
            _ if matches!(kind, Some((Kind::Switch, _))) => match (at, kind) {
                (2 | 3, _) => return through(&name, 2),
                (_, Some((_, "I"))) => return through(&self.control_source(), 0),
                _ => return none(),
            },
            Some(b'X') if numbers.len() == 2 => return through(&name, 0),
            Some(b'X') if self.model.raw.is_some() => {
                return Err(format!(
                    "The pins of {part} have no names here. Choose its current under Signals."
                ));
            }
            Some(b'X') => return own(&self.model.pins[at].name),
            Some(b'Q') => &["c", "b", "e", "s"],
            // ngspice 46 calls the bulk so.
            Some(b'M') => &["d", "g", "s", "b_tj"],
            Some(b'J' | b'Z') => &["d", "g", "s"],
            Some(b'O' | b'T') => &["n1", "n2", "n3", "n4"],
            Some(b'A' | b'K') | None => &[],
            // The third and fourth pins of a controlled source only measure a voltage.
            _ if at < 2 => return through(&name, 0),
            _ => &[],
        };
        terminals.get(at).map_or_else(none, |terminal| own(terminal))
    }
}
