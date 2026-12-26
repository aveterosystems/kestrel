//! Every resistor that no other finder took: in series at a driver, pulling a line, setting something, or at a light.

use ecad_model::{NetId, PinKind};

use super::{Finder, Near};
use crate::circuit::{At, Pin, Sort};
use crate::rules_used::{CONTROLLER_PARTS, PULL, SERIES};
use crate::{Kind, Sure};

/// Pins whose resistor tells the chip how to work.
const SETTING_PINS: &[&str] = &[
    "ILIM", "ISET", "IREF", "RREF", "REXT", "RBIAS", "BIAS", "REF", "VREF", "SS", "TR", "RT", "RTCT", "FREQ", "FSW",
    "COMP", "ITH", "PROG", "ICHG", "IPROG", "TS", "TH", "NTC", "OV", "UV", "UVLO", "OVLO", "PR", "DLY", "DELAY", "TMR",
    "RSET", "ADJ", "RS", "RSL", "RSLOPE", "VSET", "MODE", "CONF", "PVSET", "RBIASP",
];

/// Lines have an impedance of 50 to 100 Ω, so what matches one is not larger.
const MOST_SERIES_OHMS: f64 = 100.0;

/// A larger one still slows the edges of a plain output.
const MOST_SLOWING_OHMS: f64 = 1000.0;

/// A smaller one takes too much current to hold a line, so it filters what the pin sees. A rule of thumb.
const LEAST_PULL_OHMS: f64 = 330.0;

impl Finder<'_> {
    pub(super) fn resistors(&mut self) {
        for part in self
            .circuit
            .all(Sort::Resistor)
            .filter(|&r| self.is_free(r))
            .collect::<Vec<_>>()
        {
            let Some(ends) = self.circuit.ends(part) else { continue };
            // A resistor of 0 Ω is a wire.
            let is_wire = self.circuit.part(part).amount == Some(0.0);
            let other = || self.at_rail(part, ends).or_else(|| self.in_series(part, ends));
            let near = self.at_light(part, ends).or_else(|| other().filter(|_| !is_wire));
            if let Some(near) = near {
                self.near(near);
            }
        }
    }

    fn at_light(&self, part: usize, ends: [NetId; 2]) -> Option<Near> {
        let nets = ends
            .into_iter()
            .filter(|net| !self.circuit.is_ground(*net) && !self.is_supply(*net));
        let is_light = |at: &At| {
            let in_connector = || self.circuit.pin(*at).says(&["LED", "K", "KATHODE", "CATHODE"]);
            self.circuit.sort(at.0) == Sort::Led || self.circuit.sort(at.0) == Sort::Connector && in_connector()
        };
        let to = nets.flat_map(|net| self.circuit.on(net)).find(is_light)?;
        Some(Near {
            kind: Kind::Group,
            part,
            to,
            limit: None,
            weight: 0.1,
            why: format!("limits the current of {}", self.circuit.name(to.0)),
            sure: Sure::Certain,
            rule: None,
        })
    }

    /// A resistor from a line to a supply or to ground.
    fn at_rail(&self, part: usize, ends: [NetId; 2]) -> Option<Near> {
        let is_rail = |net: NetId| self.circuit.is_ground(net) || self.is_supply(net);
        let (line, rail) = match ends.map(is_rail) {
            [true, false] => (ends[1], ends[0]),
            [false, true] => (ends[0], ends[1]),
            _ => return None,
        };
        let chip = self.nearest(part, self.circuit.of_sort(line, Sort::Chip));
        if let Some(to) = self.set_at(part, line, rail, chip) {
            return Some(self.setting(part, to));
        }
        let others = || {
            let others = self.circuit.on(line);
            self.nearest(part, others.filter(|at| at.0 != part && !self.circuit.is_small(at.0)))
        };
        let to = chip.or_else(others)?;
        let is_shield = self.circuit.sort(to.0) == Sort::Connector && self.circuit.pin(to).is_shield();
        let down = if self.circuit.is_ground(rail) { "down" } else { "up" };
        let (kind, weight, why) = if is_shield {
            let why = format!("joins the shield of {}", self.circuit.name(to.0));
            (Kind::Group, 0.3, why)
        } else {
            let why = format!("pulls {} {down}", self.circuit.net(line).short);
            (Kind::Pull, 0.1, why)
        };
        Some(Near {
            kind,
            part,
            to,
            limit: None,
            weight,
            why,
            sure: Sure::Likely,
            rule: (!is_shield).then_some(&PULL),
        })
    }

    /// The pin that a resistor between a line and a rail sets something at, out of those of chips. `chip` is the
    /// nearest of these.
    fn set_at(&self, part: usize, line: NetId, rail: NetId, chip: Option<At>) -> Option<At> {
        // The select line of a serial bus is called SS as well.
        let is_setting = |at: &At| {
            let pin = self.circuit.pin(*at);
            pin.says(SETTING_PINS) && !pin.name.contains("SPI")
        };
        let ohms = self.circuit.part(part).amount;
        let is_low = ohms.is_some_and(|ohms| ohms < LEAST_PULL_OHMS);
        let named = self.nearest(part, self.circuit.of_sort(line, Sort::Chip).filter(is_setting));
        named.or_else(|| {
            chip.filter(|at| is_low || self.circuit.pin(*at).is_supply_name() || self.is_divider(line, rail, part))
        })
    }

    /// Whether another resistor leads from the line to the other side, so that both together make a voltage.
    fn is_divider(&self, line: NetId, rail: NetId, part: usize) -> bool {
        let others = self.circuit.of_sort(line, Sort::Resistor).filter(|at| at.0 != part);
        let mut far = others.filter_map(|at| self.circuit.across(at.0, line));
        far.any(|net| {
            let is_other_side = self.circuit.is_ground(net) != self.circuit.is_ground(rail);
            is_other_side && (self.circuit.is_ground(net) || self.is_supply(net))
        })
    }

    fn setting(&self, part: usize, to: At) -> Near {
        let is_stage = self.stages.iter().any(|s| s.chip == to.0);
        Near {
            kind: Kind::Setting,
            part,
            to,
            limit: None,
            weight: 0.5,
            why: format!("sets {}", self.circuit.pin_text(to)),
            sure: Sure::Likely,
            rule: is_stage.then_some(&CONTROLLER_PARTS),
        }
    }

    /// A resistor in a line, close to whoever drives it.
    fn in_series(&self, part: usize, ends: [NetId; 2]) -> Option<Near> {
        if ends
            .into_iter()
            .any(|net| self.circuit.is_ground(net) || self.is_supply(net))
        {
            return None;
        }
        let on = |sort: Sort| ends.map(|net| self.circuit.of_sort(net, sort).next());
        let chips = on(Sort::Chip);
        let named = chips
            .into_iter()
            .flatten()
            .find(|at| self.circuit.pin(*at).says(SETTING_PINS));
        let is_end = |net: &NetId| self.circuit.on(*net).all(|at| self.circuit.is_small(at.0));
        let row = || chips.into_iter().flatten().next().filter(|_| ends.iter().any(is_end));
        if let Some(to) = named.or_else(row) {
            return Some(self.setting(part, to));
        }
        if let Some(to) = on(Sort::Transistor).into_iter().flatten().next() {
            return Some(Near {
                kind: Kind::Group,
                part,
                to,
                limit: None,
                weight: 0.3,
                why: format!("drives {}", self.circuit.name(to.0)),
                sure: Sure::Likely,
                rule: None,
            });
        }
        let ohms = self.circuit.part(part).amount?;
        let drives = |pin: &Pin| matches!(pin.kind, PinKind::Output | PinKind::TriState);
        let driver = chips.into_iter().flatten().find(|at| drives(self.circuit.pin(*at)));
        let to = match driver {
            Some(at) if ohms <= MOST_SLOWING_OHMS => at,
            _ if ohms <= MOST_SERIES_OHMS => chips.into_iter().flatten().next()?,
            _ => return None,
        };
        Some(Near {
            kind: Kind::Series,
            part,
            to,
            limit: None,
            weight: 0.6,
            why: format!("is in series with {}", self.circuit.pin_text(to)),
            sure: if driver.is_some() { Sure::Certain } else { Sure::Likely },
            rule: Some(&SERIES),
        })
    }
}
