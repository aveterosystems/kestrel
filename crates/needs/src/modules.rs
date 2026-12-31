//! The modules that a board is made of: a chip with the small parts that are there for it, a crystal with its
//! capacitors, a light with its resistor, or the parts that the supply comes in through. A designer lays out each by
//! itself, and then puts them on the board as wholes.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use ecad_model::NetId;

use crate::circuit::{Circuit, Sort};
use crate::{Ask, Kind, Need, part_with};

/// A chip with as many pins is what the others are there for. It only has with it what must be at its pins.
const MAIN: usize = 32;
/// With fewer, a chip is still what the board is about when no other has as many, and it doesn't make a supply.
const LARGEST: usize = 16;
/// A net with no more pins than this is there for the parts on it alone.
const PRIVATE: usize = 4;

impl Circuit<'_> {
    /// The modules by the places of their parts in the list of the board, those with one part left out. Connectors
    /// aren't in any, nor what `is_taken`.
    pub fn modules(&self, needs: &[Need], is_taken: impl Fn(usize) -> bool) -> Vec<Vec<usize>> {
        let mut joined = Joined((0..self.parts.len()).collect());
        let can_be_in = |part: usize| {
            !is_taken(part)
                && !matches!(self.sort(part), Sort::Connector | Sort::Other | Sort::Antenna)
                && !self.parts[part].pins.is_empty()
        };
        let main = self.main_part();
        let is_main = |part: usize| self.parts[part].pins.len() >= MAIN || main == Some(part);
        let mut has_one = BTreeSet::new();
        for need in needs {
            let Ask::Near { what, to, limit, .. } = &need.ask else {
                continue;
            };
            let part = |id: &str| part_with(self.board, id).filter(|&part| can_be_in(part));
            let (Some(own), Some(to)) = (part(what.part()), part(&to.part)) else {
                continue;
            };
            let is_firm = limit.is_some()
                || matches!(
                    need.kind,
                    Kind::Decoupling | Kind::Setting | Kind::Reset | Kind::CrystalResistor
                );
            let is_apart = is_main(own) || is_main(to) && !is_firm;
            if own != to && !is_apart && has_one.insert(own) {
                joined.join(own, to);
            }
        }
        // A bead or a coil from a supply that others have as well to one chip alone keeps the noise of these from it.
        for part in (0..self.parts.len()).filter(|&part| can_be_in(part)) {
            if has_one.contains(&part) || !matches!(self.sort(part), Sort::Bead | Sort::Coil) {
                continue;
            }
            let chips = |net: NetId| -> BTreeSet<usize> { self.of_sort(net, Sort::Chip).map(|at| at.0).collect() };
            let sides = self.ends(part).map(|ends| ends.map(chips));
            if let Some([a, b]) = sides
                && let Some(chip) = [(&a, &b), (&b, &a)]
                    .iter()
                    .find_map(|(one, many)| (one.len() == 1 && many.len() > 1).then(|| one.first())?)
                && can_be_in(*chip)
            {
                joined.join(part, *chip);
                has_one.insert(part);
            }
        }
        self.join_the_way_in(&mut joined, &mut has_one, &can_be_in);
        // What is left goes with what it alone is joined to.
        let supplies = self.supply_nets(self.rails(self.every_net()).into_iter().map(|rail| rail.net));
        let supplies = self.power_path(supplies);
        let is_private = |net: NetId| {
            let pins = self.net(net).pins.len();
            !self.is_ground(net) && !supplies.contains(&net) && (2..=PRIVATE).contains(&pins)
        };
        for part in (0..self.parts.len()).filter(|&part| can_be_in(part) && !is_main(part)) {
            if has_one.contains(&part) || !self.is_for_others(part) {
                continue;
            }
            let nets: BTreeSet<NetId> = self.parts[part].pins.iter().map(|pin| pin.net).collect();
            let beside = nets
                .iter()
                .filter(|net| is_private(**net))
                .flat_map(|net| self.on(*net));
            let beside = beside.map(|at| at.0);
            let beside = beside.filter(|&other| other != part && can_be_in(other) && !is_main(other));
            let beside =
                beside.filter(|&other| self.sort(other) != Sort::Protector || self.parts[other].pins.len() < 4);
            // Rather with a part than with another small one, which may go with it itself.
            let closest = beside.min_by_key(|&other| (self.is_small(other), self.parts[other].pins.len(), other));
            if let Some(other) = closest {
                joined.join(part, other);
            }
        }
        joined.sets(can_be_in)
    }

    /// The chip with the most pins, if it has enough to be what the board is about.
    pub fn main_part(&self) -> Option<usize> {
        let pins = |part: usize| self.parts[part].pins.len();
        let most = self.all(Sort::Chip).max_by_key(|&part| pins(part))?;
        let is_alone = || self.all(Sort::Chip).filter(|&part| pins(part) == pins(most)).count() == 1;
        let is_main = pins(most) >= MAIN || pins(most) >= LARGEST && is_alone() && !self.regulators().contains(&most);
        is_main.then_some(most)
    }

    /// The parts that the supply comes in through, one after the other, with the capacitors between them.
    fn join_the_way_in(&self, joined: &mut Joined, has_one: &mut BTreeSet<usize>, can_be_in: &impl Fn(usize) -> bool) {
        let rails: Vec<NetId> = self.rails(self.every_net()).into_iter().map(|rail| rail.net).collect();
        let main = self.main_path(rails);
        let mut last: HashMap<NetId, usize> = HashMap::new();
        for &net in &main {
            for (part, _) in self.on(net) {
                let passes = matches!(
                    self.sort(part),
                    Sort::Bead | Sort::Fuse | Sort::Diode | Sort::Transistor | Sort::Jumper
                );
                let is_on_the_way = |pin: &crate::circuit::Pin| self.is_ground(pin.net) || main.contains(&pin.net);
                let passes = passes
                    && self.parts[part]
                        .pins
                        .iter()
                        .filter(|pin| !pin.says(&["G", "GATE"]))
                        .all(is_on_the_way);
                if !passes || !can_be_in(part) || has_one.contains(&part) {
                    continue;
                }
                match last.get(&net) {
                    Some(&other) => joined.join(part, other),
                    None => drop(last.insert(net, part)),
                }
            }
        }
        has_one.extend(last.values().copied());
    }

    /// Whether it is there for what it is joined to. An array of protectors stands at its connector.
    fn is_for_others(&self, part: usize) -> bool {
        match self.sort(part) {
            Sort::Chip => false,
            Sort::Protector => self.parts[part].pins.len() < 4,
            _ => true,
        }
    }

    pub(crate) fn every_net(&self) -> impl Iterator<Item = NetId> + use<> {
        (1..self.nets.len() as u32).map(NetId)
    }
}

/// Which part each goes with, down to one that goes with itself.
struct Joined(Vec<usize>);

impl Joined {
    fn first(&self, part: usize) -> usize {
        std::iter::successors(Some(part), |&at| Some(self.0[at]).filter(|&next| next != at))
            .last()
            .unwrap_or(part)
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.first(a), self.first(b));
        self.0[a.max(b)] = a.min(b);
    }

    fn sets(&self, is_in: impl Fn(usize) -> bool) -> Vec<Vec<usize>> {
        let mut sets: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for part in (0..self.0.len()).filter(|&part| is_in(part)) {
            sets.entry(self.first(part)).or_default().push(part);
        }
        sets.into_values().filter(|parts| parts.len() > 1).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit::sketch::board;

    #[test]
    fn small_parts_go_with_their_chip_and_a_light_with_its_resistor() {
        let spare: String = (0..MAIN).map(|n| format!(" P{n}=IO{n}")).collect();
        let board = board(&format!(
            "U1 MCU:STM32 F4 | VDD=+3V3! VSS=GND OSC_IN=XIN OSC_OUT=XOUT LED=LIT{spare}
             C1 Device:C 100n | 1=+3V3 2=GND
             Y1 Device:Crystal 8MHz | 1=XIN 2=XOUT
             C2 Device:C 12p | 1=XIN 2=GND
             C3 Device:C 12p | 1=XOUT 2=GND
             R1 Device:R 1k | 1=LIT 2=LED
             D1 Device:LED red | A=LED K=GND
             J1 Conn:Pins 2 | 1=IO1 2=IO2"
        ));
        let schematic = ecad_model::Schematic::default();
        let needs = crate::find(&board, &schematic).needs;
        let circuit = Circuit::read(&board, &schematic);
        let names = |taken: &str| -> Vec<Vec<&str>> {
            let sets = circuit.modules(&needs, |part| board.footprints[part].reference() == taken);
            let names = |set: &Vec<usize>| set.iter().map(|&part| board.footprints[part].reference()).collect();
            sets.iter().map(names).collect()
        };
        assert_eq!(names(""), [vec!["U1", "C1", "Y1", "C2", "C3"], vec!["R1", "D1"]]);
        assert_eq!(
            names("D1"),
            [["U1", "C1", "Y1", "C2", "C3"]],
            "one part alone is no module"
        );
        assert_eq!(circuit.main_part(), Some(0));
    }

    #[test]
    fn a_smaller_chip_is_the_main_one_when_no_other_has_as_many_pins_and_it_makes_no_supply() {
        let main = |others: &str| {
            let signals: String = (0..LARGEST).map(|n| format!(" P{n}=IO{n}")).collect();
            let board = board(&format!("U1 MCU:STM32 | VDD=+5V! VSS=GND{signals}\n{others}"));
            Circuit::read(&board, &ecad_model::Schematic::default()).main_part()
        };
        assert_eq!(main("U2 Sensor:BME280 | VDD=+5V! GND=GND"), Some(0));
        let same: String = (0..LARGEST).map(|n| format!(" P{n}=IO{n}")).collect();
        assert_eq!(main(&format!("U2 MCU:STM32 | VDD=+5V! VSS=GND{same}")), None);
        assert_eq!(
            main(
                "L1 Device:L 10u | 1=IO0 2=+3V3\nC1 Device:C 10u | 1=+3V3 2=GND\nU2 Sensor:BME280 | VDD=+3V3! GND=GND"
            ),
            None,
            "a converter goes with the supply"
        );
    }
}
