//! The nets that the current of the supplies runs through, with those between the parts that pass it on, such as from
//! an input over its fuse and a diode to the switch node of a converter.

use std::collections::{BTreeSet, HashSet};

use ecad_model::{NetId, PinKind};

use crate::circuit::{At, Circuit, Sort, is_supply_name};
use crate::{PinName, part_with};

/// A common mode choke has more: what it passes on are signals.
const MOST_NETS: usize = 3;
/// Resistors up to this many ohms are links, current shunts and those of the filter behind a converter, which the whole
/// current goes through. At 1 A, more than that would take over half a volt.
const SHUNT: f64 = 0.5;
/// Coils of fewer henries match an antenna. Those of converters have 0.24 µH or more.
const LEAST_COIL: f64 = 100e-9;
/// And capacitors of fewer farads behind a coil keep noise off a signal. An amplifier has 100 nF or more there.
const LEAST_HELD: f64 = 10e-9;
/// A chip with as many pins is what the others are there for. It only has with it what must be at its pins.
pub(crate) const MAIN: usize = 32;
/// With fewer, a chip is still what the board is about when no other has as many, and it doesn't make a supply.
const LARGEST: usize = 16;

impl Circuit<'_> {
    /// `supplies`, those with the name of one, what chips drive over coils, and all that carries their current, without the
    /// grounds. The input of a board is often a supply by its name alone. The output of an amplifier or a motor driver is
    /// none, but takes as much.
    pub fn power_path(&self, supplies: impl IntoIterator<Item = NetId>) -> BTreeSet<NetId> {
        let driven = self.all(Sort::Chip).flat_map(|part| self.driven_over_coils(part));
        self.carried(supplies.into_iter().chain(driven))
    }

    /// The same without what chips drive over coils, unless that is a supply.
    fn carried(&self, supplies: impl IntoIterator<Item = NetId>) -> BTreeSet<NetId> {
        let is_named = |net: &NetId| is_supply_name(&self.net(*net).short.to_uppercase());
        let named = (1..self.nets.len() as u32).map(NetId).filter(is_named);
        let all = supplies.into_iter().chain(named);
        let mut found: BTreeSet<NetId> = all.filter(|&net| !self.is_ground(net)).collect();
        let mut next: Vec<NetId> = found.iter().copied().collect();
        while let Some(net) = next.pop() {
            for at in self.on(net).filter(|&at| self.passes_on(at)) {
                for pin in 0..self.part(at.0).pins.len() {
                    let far = (at.0, pin);
                    let net = self.pin(far).net;
                    if self.passes_on(far) && !self.is_ground(net) && self.carries(net, at.0) && found.insert(net) {
                        next.push(net);
                    }
                }
            }
        }
        found
    }

    /// Those of the power path that the whole current of the board or of a converter goes along: from one part that
    /// passes it on to the next, and to the converter. What a bead feeds is quiet, but takes little, unless that is a
    /// regulator.
    pub fn main_path(&self, supplies: impl IntoIterator<Item = NetId>) -> BTreeSet<NetId> {
        let regulators = self.regulators();
        let rails = self.rails(self.every_net());
        let gives = |part: usize, net: NetId| rails.iter().any(|rail| rail.net == net && rail.source == Some(part));
        let takes = |net: NetId| {
            self.on(net)
                .any(|(part, _)| regulators.contains(&part) && !gives(part, net))
        };
        let feeds_regulator = |(part, own): At| {
            let far = (0..self.part(part).pins.len()).filter(|pin| *pin != own);
            far.map(|pin| self.pin((part, pin)).net)
                .any(|net| !self.is_ground(net) && takes(net))
        };
        let is_main = |net: &NetId| {
            self.on(*net).any(|at| match self.sort(at.0) {
                // The bypass pin of a linear regulator carries nothing.
                Sort::Chip => regulators.contains(&at.0) && (self.is_for_power(at) || self.is_converter(at.0)),
                Sort::Bead => feeds_regulator(at),
                _ => self.passes_on(at),
            })
        };
        self.power_path(supplies).into_iter().filter(is_main).collect()
    }

    /// The pins that follow each other along the way of the supplies: from the connector that one comes in at over each
    /// part that passes it on to the chips that make another supply of it, and from those to the connector that it leaves
    /// at.
    pub fn supply_way(&self) -> Vec<[PinName; 2]> {
        let rails = self.rails(self.every_net());
        let (main, regulators) = (self.main_part(), self.regulators());
        let mut found = Vec::new();
        for net in self.carried(self.supply_nets(rails.iter().map(|rail| rail.net))) {
            let of = |sort| self.of_sort(net, sort);
            let connector = of(Sort::Connector).next();
            let coil = of(Sort::Coil).next();
            let passer = coil.or_else(|| self.on(net).find(|&at| self.passes_on(at)));
            let gives = |at: &At| rails.iter().any(|rail| rail.net == net && rail.source == Some(at.0));
            let makes_another = |at: &At| regulators.contains(&at.0) && Some(at.0) != main && !gives(at);
            // Where a chip lives on it, the supply has arrived. What else takes it takes a small part of it.
            let is_switch_node = self.is_switched(net) && of(Sort::Chip).next().is_some();
            let is_fed = of(Sort::Chip).any(|at| self.lives_on(at) && !gives(&at));
            let others = self.on(net).filter(|&at| self.passes_on(at)).chain(connector);
            let next = of(Sort::Chip)
                .filter(makes_another)
                .chain(others.filter(|_| !is_switch_node && !is_fed));
            let source = || of(Sort::Chip).find(gives);
            let Some(from) = passer.or_else(source).or(connector) else {
                continue;
            };
            let next: BTreeSet<At> = next.filter(|to| to.0 != from.0).collect();
            found.extend(next.into_iter().map(|to| [from, to].map(|at| self.pin_name(at))));
        }
        found
    }

    /// Whether a chip is fed there. One that only measures a supply isn't.
    fn lives_on(&self, at: At) -> bool {
        // A board that never saw its schematic doesn't say what its pins do.
        matches!(self.pin(at).kind, PinKind::PowerIn | PinKind::Unspecified)
    }

    fn is_for_power(&self, at: At) -> bool {
        // Many symbols call the input of a regulator no more than an input.
        let pin = self.pin(at);
        matches!(pin.kind, PinKind::PowerIn | PinKind::PowerOut) || self.net(pin.net).volts.is_some()
    }

    /// The chips that make a supply for others, linear ones too, and the parts that the supply comes in through. What
    /// the board is about isn't among them, though it may make a supply of its own.
    pub fn supply_parts(&self) -> BTreeSet<usize> {
        let main = self.main_part();
        let on_the_way = self
            .supply_way()
            .into_iter()
            .filter_map(|[from, _]| part_with(self.board, &from.part));
        let is_connector = |part: &usize| self.sort(*part) == Sort::Connector;
        let all = self
            .regulators()
            .into_iter()
            .chain(on_the_way.filter(|part| !is_connector(part)));
        all.filter(|&part| Some(part) != main).collect()
    }

    /// The chips that make a supply for others, linear ones too.
    pub(crate) fn regulators(&self) -> HashSet<usize> {
        let is_chip = |part: &usize| self.sort(*part) == Sort::Chip;
        let rails = self.rails(self.every_net()).into_iter();
        let feeding = rails.filter(|rail| rail.loads.iter().any(is_chip));
        let feeding = feeding.filter_map(|rail| rail.source).filter(is_chip);
        let converters = self.all(Sort::Chip).filter(|&part| self.is_converter(part));
        feeding.chain(converters).collect()
    }

    /// The chip with the most pins, if it has enough to be what the board is about.
    pub fn main_part(&self) -> Option<usize> {
        let pins = |part: usize| self.parts[part].pins.len();
        let most = self.all(Sort::Chip).max_by_key(|&part| pins(part))?;
        let is_alone = || self.all(Sort::Chip).filter(|&part| pins(part) == pins(most)).count() == 1;
        let is_main = pins(most) >= MAIN || pins(most) >= LARGEST && is_alone() && !self.regulators().contains(&most);
        is_main.then_some(most)
    }

    pub(crate) fn every_net(&self) -> impl Iterator<Item = NetId> + use<> {
        (1..self.nets.len() as u32).map(NetId)
    }

    /// Whether a chip switches the current of a coil, which has a capacitor at its other end. The chip behind that only
    /// takes what it gives.
    fn is_converter(&self, part: usize) -> bool {
        !self.driven_over_coils(part).is_empty()
    }

    /// The nets behind the coils that a chip switches the current of.
    fn driven_over_coils(&self, part: usize) -> BTreeSet<NetId> {
        let is_held = |net: &NetId| {
            let mut capacitors = self.capacitors_to_ground(*net);
            capacitors.any(|part| self.part(part).amount.is_none_or(|farads| farads >= LEAST_HELD))
        };
        let is_for_power = |coil: &At| self.part(coil.0).amount.is_none_or(|henries| henries >= LEAST_COIL);
        let coils_of = |net: NetId| {
            let coils = self.of_sort(net, Sort::Coil).filter(is_for_power);
            coils.filter_map(move |coil| self.across(coil.0, net))
        };
        // An antenna is fed over a coil as well, but its pin is an input.
        let switches = self.part(part).pins.iter().filter(|pin| pin.kind != PinKind::Input);
        let nets = switches.map(|pin| pin.net).filter(|&net| self.is_switched(net));
        nets.flat_map(coils_of).filter(is_held).collect()
    }

    /// Whether current of any size goes through a pin to another one of its part.
    fn passes_on(&self, at: At) -> bool {
        let nets = || self.part(at.0).pins.iter().map(|pin| pin.net).collect::<HashSet<_>>();
        let is_passer = matches!(
            self.sort(at.0),
            Sort::Coil | Sort::Bead | Sort::Fuse | Sort::Jumper | Sort::Diode | Sort::Transistor
        );
        let is_link = self.sort(at.0) == Sort::Resistor && self.part(at.0).amount.is_some_and(|ohms| ohms <= SHUNT);
        (is_passer || is_link) && !self.pin(at).says(&["G", "GATE", "B", "BASE"]) && nets().len() <= MOST_NETS
    }

    /// Whether a net that is reached through a part takes the current on. A diode or a transistor may as well hold or
    /// switch a signal, which ends there.
    fn carries(&self, net: NetId, through: usize) -> bool {
        let is_for_power = |at: At| matches!(self.sort(at.0), Sort::Coil | Sort::Bead | Sort::Fuse);
        let others = || self.on(net).filter(|at| at.0 != through && self.passes_on(*at));
        let is_switched_out =
            || self.sort(through) == Sort::Transistor && self.of_sort(net, Sort::Connector).next().is_some();
        self.on(net).any(is_for_power) || others().next().is_some() || is_switched_out()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit::sketch::board;

    #[test]
    fn the_current_is_followed_over_what_passes_it_on_and_no_further() {
        let board = board(
            "J1 Conn:Screw 2 | 1=VIN 2=GND
             Q1 Device:Q_PMOS P | G=GATE S=FUSED D=VIN
             R1 Device:R 10k | 1=GATE 2=GND
             F1 Device:Fuse 2A | 1=FUSED 2=LINKED
             R5 Device:R 0R | 1=LINKED 2=BEAD
             FB1 Device:FerriteBead 600R | 1=BEAD 2=+12V
             C1 Device:C 10u | 1=+12V 2=GND
             U1 Regulator:Buck MP2359 | IN=+12V! GND=GND SW=SW FB=SENSE
             D1 Device:D_Schottky B5819 | K=SW A=GND
             L1 Device:L 10u | 1=SW 2=+3V3
             C2 Device:C 22u | 1=+3V3 2=GND
             FB2 Device:FerriteBead 600R | 1=+3V3 2=VDDA
             C3 Device:C 1u | 1=VDDA 2=GND
             D2 Device:LED red | A=+3V3 K=LED
             R2 Device:R 1k | 1=LED 2=GND
             D3 Device:D BAT54 | K=+3V3 A=ADC
             R3 Device:R 1k | 1=ADC 2=SENSOR
             Q2 Device:Q_NMOS BSS138 | G=+3V3 S=SDA D=SDA_5V
             R4 Device:R 4k7 | 1=SDA 2=+3V3
             J2 Conn:Pins 2 | 1=SDA_5V 2=SENSOR
             U2 MCU:STM32 F4 | VDD=+3V3! VSS=GND SDA=SDA",
        );
        let circuit = Circuit::read(&board, &ecad_model::Schematic::default());
        let net = |name: &str| board.net(name).unwrap();
        let path = circuit.power_path(["+12V", "GND"].map(net));
        let names = |nets: &BTreeSet<NetId>| -> Vec<&str> {
            let mut names: Vec<_> = nets.iter().map(|net| &*board.nets[net.0 as usize].name).collect();
            names.sort();
            names
        };
        assert_eq!(
            names(&path),
            ["+12V", "+3V3", "BEAD", "FUSED", "LINKED", "SW", "VDDA", "VIN"]
        );
        let main = circuit.main_path(["+12V", "GND"].map(net));
        assert_eq!(names(&main), ["+12V", "+3V3", "BEAD", "FUSED", "LINKED", "SW", "VIN"]);
        let way = circuit.supply_way();
        let way: Vec<String> = way
            .iter()
            .map(|pins| pins.each_ref().map(|pin| &pin.part[3..]).join(" "))
            .collect();
        assert_eq!(way, ["Q1 J1", "Q1 F1", "F1 R5", "R5 FB1", "FB1 U1", "L1 U1"]);
    }

    #[test]
    fn the_way_goes_on_to_the_connector_that_a_supply_leaves_at() {
        let board = board(
            "U1 Regulator:Buck MP2359 | IN=+12V! GND=GND SW=SW FB=SENSE
             L1 Device:L 10u | 1=SW 2=+3V8
             C1 Device:C 22u | 1=+3V8 2=GND
             R1 Device:R 0R2 | 1=+3V8 2=FILTERED
             L2 Device:L 1u | 1=FILTERED 2=3V8_OUT
             J1 Conn:Screw 2 | 1=3V8_OUT 2=GND
             U2 Regulator:Buck MP2359 | IN=+12V! GND=GND SW=SW2 FB=SENSE2
             L3 Device:L 10u | 1=SW2 2=+3V3
             C2 Device:C 22u | 1=+3V3 2=GND
             U3 MCU:STM32 F4 | VDD=+3V3! VSS=GND
             J2 Conn:Pins 2 | 1=+3V3 2=GND",
        );
        let circuit = Circuit::read(&board, &ecad_model::Schematic::default());
        let pins = circuit.supply_way();
        let way = |[from, to]: &[PinName; 2]| format!("{} {}", &from.part[3..], &to.part[3..]);
        let way: Vec<String> = pins.iter().map(way).collect();
        // What the chip lives on has arrived, though a connector takes some of it.
        for link in ["L1 R1", "L2 R1", "L2 J1"] {
            assert!(way.contains(&link.to_owned()), "{link} of {way:?}");
        }
        assert!(!way.iter().any(|link| link.contains("J2")), "{way:?}");
    }

    #[test]
    fn the_bypass_of_a_linear_regulator_is_not_on_the_main_path() {
        let board = board(
            "J1 Conn:Screw 2 | 1=+5V 2=GND
             U1 Regulator:MIC5219 | IN=+5V GND=GND BYP=LDO_BYP OUT=+3V3^
             C1 Device:C 470p | 1=LDO_BYP 2=GND
             C2 Device:C 10u | 1=+3V3 2=GND
             U2 MCU:STM32 F4 | VDD=+3V3! VSS=GND",
        );
        let circuit = Circuit::read(&board, &ecad_model::Schematic::default());
        let net = |name: &str| board.net(name).unwrap();
        let supplies = || ["+5V", "+3V3"].map(net);
        assert!(circuit.power_path(supplies()).contains(&net("LDO_BYP")));
        assert!(!circuit.main_path(supplies()).contains(&net("LDO_BYP")));
        assert!(circuit.main_path(supplies()).contains(&net("+5V")));
    }

    #[test]
    fn the_parts_of_the_supply_are_its_regulators_and_what_it_comes_in_through() {
        let board = board(
            "J1 Conn:Screw 2 | 1=VIN 2=GND
             F1 Device:Fuse 2A | 1=VIN 2=+5V
             U1 Regulator:MIC5219 | IN=+5V! GND=GND OUT=+3V3^
             C1 Device:C 10u | 1=+3V3 2=GND
             U2 MCU:STM32 F4 | VDD=+3V3! VSS=GND SDA=SDA SCL=SCL A=A B=B
             U3 Sensor:BME280 | VDD=+3V3! GND=GND SDA=SDA SCL=SCL",
        );
        let circuit = Circuit::read(&board, &ecad_model::Schematic::default());
        let parts: Vec<&str> = circuit
            .supply_parts()
            .into_iter()
            .map(|part| circuit.name(part))
            .collect();
        assert_eq!(parts, ["F1", "U1"]);
    }

    #[test]
    fn a_bead_between_the_plug_and_the_regulator_is_on_the_main_path() {
        let board = board(
            "J1 Connector:USB_C USB | VBUS=+5V_USB GND=GND
             FB1 Device:FerriteBead 100R | 1=+5V_USB 2=+5V
             U1 Regulator_Linear:MIC5219-3.3 MIC5219 | IN=+5V! GND=GND! OUT=+3V3^
             U2 MCU:STM32 STM32 | VDD=+3V3! VSS=GND! VDDA=+3V3A!
             FB2 Device:FerriteBead 100R | 1=+3V3 2=+3V3A",
        );
        let net = |name: &str| NetId(board.nets.iter().position(|net| *net.name == *name).unwrap() as u32);
        let schematic = ecad_model::Schematic::default();
        let circuit = Circuit::read(&board, &schematic);
        let main = circuit.main_path(["+5V", "+3V3"].map(net));
        assert!(main.contains(&net("+5V_USB")), "{main:?}");
        assert!(!main.contains(&net("+3V3A")), "{main:?}");
    }

    #[test]
    fn what_an_amplifier_drives_over_its_coils_is_on_the_path_and_no_signal() {
        let board = board(
            "J1 Conn:Screw 2 | 1=+15V 2=GND
             U1 Audio:Amplifier TPA3130 | PVCC=+15V! GND=GND OUT=SW BST=BOOT IN=AUDIO
             C1 Device:C 220n | 1=SW 2=BOOT
             L1 Device:L 10u | 1=SW 2=SPEAKER
             C2 Device:C 1u | 1=SPEAKER 2=GND
             J2 Conn:Screw 2 | 1=SPEAKER 2=GND
             U2 RF:Radio | VDD=+15V! GND=GND RF=OUTPUT
             L2 Device:L 3.9n | 1=OUTPUT 2=MATCHED
             C3 Device:C 1p | 1=MATCHED 2=GND
             J3 Conn:Coaxial | 1=MATCHED 2=GND
             U3 MCU:STM32 | VDD=+15V! GND=GND PA9=TONE
             L3 Device:L 220n | 1=TONE 2=FILTERED
             C4 Device:C 330p | 1=FILTERED 2=GND",
        );
        let circuit = Circuit::read(&board, &ecad_model::Schematic::default());
        let net = |name: &str| board.net(name).unwrap();
        let expected: BTreeSet<NetId> = ["+15V", "SW", "SPEAKER"].map(net).into();
        assert_eq!(circuit.power_path([net("+15V")]), expected);
        assert_eq!(circuit.main_path([net("+15V")]), expected);
        let coil = |pin: &PinName| part_with(&board, &pin.part).is_some_and(|part| circuit.name(part) == "L1");
        let is_led_to = circuit.supply_way().iter().flatten().any(coil);
        assert!(!is_led_to, "the coil belongs at the amplifier and not at the speaker");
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
