use super::{found, needs};
use crate::{Ask, Kind};

const NONE: [&str; 0] = [];

const BUCK: &str = "
    J1 Connector:Barrel_Jack | 1=+12V 2=GND
    U1 Lib:Buck | VIN=+12V! SW=SW BST=BST FB=FB GND=GND PGND=GND
    L1 Device:L 4.7u | 1=SW 2=+5V
    C1 Device:C 10u | 1=+12V 2=GND
    C2 Device:C 22u | 1=+5V 2=GND
    C3 Device:C 100n | 1=BST 2=SW
    R1 Device:R 52k | 1=+5V 2=FB
    R2 Device:R 10k | 1=FB 2=GND
    R3 Device:R 2.2 | 1=SW 2=SNUB
    C4 Device:C 470p | 1=SNUB 2=GND
    U2 Lib:Chip | VDD=+5V! GND=GND";

#[test]
fn a_buck_converter_has_its_parts_around_it() {
    assert_eq!(needs(BUCK, Kind::Inductor), ["L1 U1.SW"]);
    assert_eq!(needs(BUCK, Kind::Input), ["C1 U1.VIN"]);
    assert_eq!(needs(BUCK, Kind::Output), ["C2 L1.2"]);
    assert_eq!(needs(BUCK, Kind::Bootstrap), ["C3 U1.BST"]);
    assert_eq!(needs(BUCK, Kind::Snubber), ["C4 U1.SW", "R3 U1.SW"]);
    assert_eq!(needs(BUCK, Kind::Feedback), ["R1 U1.FB", "R2 U1.FB"]);
    // The current is switched on the side of the input alone, and the ground for power is where it comes back.
    assert_eq!(needs(BUCK, Kind::HotLoop), ["C1.1 U1.VIN U1.PGND C1.2", "U1 L1"]);
    assert_eq!(needs(BUCK, Kind::Group), ["U1 L1 C3 R3 C4 R1 R2 C1 C2"]);
}

/// As in the data sheet of the LM5166, page 19.
#[test]
fn a_resistor_in_series_leaves_a_capacitor_at_its_supply() {
    let damped = BUCK.replace(
        "C2 Device:C 22u | 1=+5V 2=GND",
        "C2 Device:C 47u | 1=ESR 2=GND\n    R4 Device:R 0.2 | 1=+5V 2=ESR",
    );
    assert_eq!(needs(&damped, Kind::Output), ["C2 L1.2"]);
    assert_eq!(needs(&damped, Kind::Series), ["R4 C2.1"]);
    assert_eq!(needs(&damped, Kind::HotLoop), needs(BUCK, Kind::HotLoop));
    let input = format!("{BUCK}\n    C5 Device:C 100u | 1=DAMP 2=GND\n    R5 Device:R 1 | 1=+12V 2=DAMP");
    assert_eq!(needs(&input, Kind::Series), ["R5 C5.1"]);
    assert_eq!(needs(&input, Kind::Input), ["C1 U1.VIN", "C5 U1.VIN"]);
    // A pin between the two is what the filter is for.
    let filter = "
        U1 Lib:Chip | VDD=+3V3! EN=EN GND=GND
        R1 Device:R 10k | 1=+3V3 2=EN
        C1 Device:C 100n | 1=EN 2=GND";
    assert_eq!(needs(filter, Kind::Setting), ["C1 U1.EN"]);
}

#[test]
fn a_diode_and_a_transistor_are_part_of_the_loop() {
    let diode = "
        U1 Lib:Buck | VIN=+12V! SW=SW GND=GND
        D1 Device:D_Schottky | K=SW A=GND
        L1 Device:L 47u | 1=SW 2=+5V
        C1 Device:C 10u | 1=+12V 2=GND
        C2 Device:C 22u | 1=+5V 2=GND";
    assert_eq!(
        needs(diode, Kind::HotLoop),
        ["C1.1 U1.VIN U1.SW D1.K D1.A C1.2", "U1 L1"]
    );
    let transistors = "
        U1 Lib:Controller | VIN=+12V! HG=HG LG=LG GND=GND
        Q1 Device:Q_NMOS | G=HG D=+12V S=SW
        Q2 Device:Q_NMOS | G=LG D=SW S=GND
        L1 Device:L 4.7u | 1=SW 2=+5V
        C1 Device:C 10u | 1=+12V 2=GND
        C2 Device:C 22u | 1=+5V 2=GND";
    assert_eq!(
        needs(transistors, Kind::HotLoop),
        ["C1.1 Q1.D Q1.S Q2.D Q2.S C1.2", "U1 L1"]
    );
    assert_eq!(needs(transistors, Kind::Inductor), ["L1 Q1.S"]);
}

#[test]
fn a_boost_converter_switches_at_its_output() {
    let boost = "
        U1 Lib:Boost | VIN=+3V3! SW=SW FB=FB GND=GND
        L1 Device:L 4.7u | 1=+3V3 2=SW
        D1 Device:D_Schottky | A=SW K=+12V
        C1 Device:C 10u | 1=+3V3 2=GND
        C2 Device:C 22u | 1=+12V 2=GND";
    assert_eq!(needs(boost, Kind::Input), ["C1 L1.1"]);
    assert_eq!(needs(boost, Kind::Output), ["C2 D1.K"]);
    assert_eq!(
        needs(boost, Kind::HotLoop),
        ["C2.1 D1.K D1.A U1.SW U1.GND C2.2", "U1 L1"]
    );
}

#[test]
fn a_loop_comes_back_by_a_pin_named_ground() {
    let sensed = BUCK.replace("GND=GND PGND=GND\n    L1", "RTN=GND EN=GND GND=GND\n    L1");
    assert_eq!(needs(&sensed, Kind::HotLoop), ["C1.1 U1.VIN U1.GND C1.2", "U1 L1"]);
}

#[test]
fn a_buck_boost_converter_has_two_switch_nodes_and_two_loops() {
    let both = "
        U1 Lib:BuckBoost | VIN=+5V! LX1=LXA LX2=LXB VOUT=+3V3^ PGND=GND
        L1 Device:L 1u | 1=LXA 2=LXB
        C1 Device:C 10u | 1=+5V 2=GND
        C2 Device:C 22u | 1=+3V3 2=GND";
    assert_eq!(needs(both, Kind::Input), ["C1 U1.VIN"]);
    assert_eq!(needs(both, Kind::Output), ["C2 U1.VOUT"]);
    let loops = needs(both, Kind::HotLoop);
    assert_eq!(loops[..2], ["C1.1 U1.VIN U1.PGND C1.2", "C2.1 U1.VOUT U1.PGND C2.2"]);
}

#[test]
fn a_coil_that_filters_a_supply_is_no_converter() {
    let filter = "
        U1 Lib:Chip | VDD=+3V3! VDDA=+3V3A! GND=GND
        L1 Device:L 10u | 1=+3V3 2=+3V3A
        C1 Device:C 100n | 1=+3V3 2=GND
        C2 Device:C 100n | 1=+3V3A 2=GND";
    for kind in [Kind::Inductor, Kind::HotLoop, Kind::Input, Kind::Output] {
        assert_eq!(needs(filter, kind), NONE, "{kind:?}");
    }
    assert_eq!(needs(filter, Kind::Decoupling), ["C1 U1.VDD", "C2 U1.VDDA"]);
}

#[test]
fn a_charge_pump_has_flying_capacitors() {
    let pump = "
        U1 Lib:Pump | VCC=+5V! C1+=A C1-=B GND=GND
        C1 Device:C 100n | 1=A 2=B";
    assert_eq!(needs(pump, Kind::Flying), ["C1 U1.C1+"]);
    // The filter of a sense amplifier is named alike.
    let sense = pump.replace("C1+=", "CSP=").replace("C1-=", "CSN=");
    assert_eq!(needs(&sense, Kind::Flying), NONE);
    assert_eq!(needs(&sense, Kind::Setting).len(), 1);
}

#[test]
fn linear_regulators_switches_and_references_are_told_apart() {
    let with = |library: &str| {
        format!(
            "U1 {library} | VIN=+5V! GND=GND VOUT=+3V3^
             U2 Lib:Chip | VDD=+3V3! GND=GND
             C1 Device:C 1u | 1=+5V 2=GND
             C2 Device:C 1u | 1=+3V3 2=GND"
        )
    };
    let reason = |library: &str| {
        let (_, findings) = found(&with(library));
        let is_input = |need: &&crate::Need| need.kind == Kind::Input;
        (
            findings.needs.iter().find(is_input).unwrap().reason.clone(),
            findings.hot.len(),
        )
    };
    assert_eq!(
        reason("Regulator_Linear:X").0,
        "C1 is at the input of the linear regulator U1."
    );
    assert_eq!(
        reason("Power_Management:X").0,
        "C1 is at the input of the power switch U1."
    );
    assert_eq!(
        reason("Reference_Voltage:X").0,
        "C1 is at the input of the voltage reference U1."
    );
    assert_eq!(
        ["Regulator_Linear:X", "Power_Management:X", "Reference_Voltage:X"].map(|l| reason(l).1),
        [1, 0, 0]
    );
    // An amplifier has an input and an output as well, but passes no supply on.
    let amplifier = "
        U1 Amplifier:X | IN=SIG VCC=+5V! GND=GND OUT=AMP>
        C1 Device:C 100n | 1=+5V 2=GND";
    assert_eq!(needs(amplifier, Kind::Input), NONE);
    assert_eq!(needs(amplifier, Kind::Decoupling), ["C1 U1.VCC"]);
}

#[test]
fn supplies_say_their_voltage_maker_and_loads() {
    let (board, findings) = found(BUCK);
    let name = |part: usize| board.footprints[part].reference().to_owned();
    let supplies = findings.supplies.iter().map(|supply| {
        let loads: Vec<String> = supply.loads.iter().map(|&l| name(l)).collect();
        (
            &*board.nets[supply.net.0 as usize].name,
            supply.volts,
            supply.maker.map(name),
            loads,
        )
    });
    let owned = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    assert_eq!(
        supplies.collect::<Vec<_>>(),
        [
            ("+12V", Some(12.0), Some("J1".into()), owned(&["U1"])),
            ("+5V", Some(5.0), Some("U1".into()), owned(&["U2"])),
        ]
    );
}

#[test]
fn capacitors_get_a_pin_each_with_the_large_one_apart() {
    let chip = "
        U1 Lib:Chip | VDD=+3V3! VDDA=+3V3! GND=GND
        U2 Lib:Chip | VCC=+3V3! GND=GND
        C1 Device:C 100n | 1=+3V3 2=GND
        C2 Device:C 100n | 1=+3V3 2=GND
        C3 Device:C 100n | 1=+3V3 2=GND
        C4 Device:C 47u | 1=+3V3 2=GND";
    let small = needs(chip, Kind::Decoupling);
    let pins: Vec<&str> = small.iter().filter_map(|need| need.split(' ').nth(1)).collect();
    let mut each = pins.clone();
    each.sort_unstable();
    assert_eq!(each, ["U1.VDD", "U1.VDDA", "U2.VCC"]);
    assert!(needs(chip, Kind::Bulk)[0].starts_with("C4 "));
    // A capacitor from a signal to ground decouples nothing, nor does one at a pin that only looks at a supply.
    let signal = "
        U1 Lib:Chip | VDD=+3V3! VBUS_SENSE=SEEN GND=GND
        C1 Device:C 100n | 1=SEEN 2=GND";
    assert_eq!(needs(signal, Kind::Decoupling), NONE);
    assert_eq!(needs(signal, Kind::Setting), ["C1 U1.VBUS_SENSE"]);
}

#[test]
fn a_connector_waits_for_the_chips_unless_it_feeds_something() {
    let with = |connector: &str, more: &str| {
        let circuit = format!(
            "U1 Lib:Micro | VCC=+3V3! PA0/UPDI=UPDI SDA=SDA GND=GND
             J1 Connector:PinHeader_1x03 | {connector}
             C1 Device:C 100n | 1=+3V3 2=GND
             C2 Device:C 1u | 1=+3V3 2=GND
             {more}"
        );
        needs(&circuit, Kind::Decoupling)
    };
    let third = "C3 Device:C 100n | 1=+3V3 2=GND";
    // The one for a programmer never has any, and one with nothing but the supply has what is left.
    let programmer = "1=UPDI 2=+3V3 3=GND";
    assert_eq!(with(programmer, third), ["C1 U1.VCC", "C2 U1.VCC", "C3 U1.VCC"]);
    let supply = "1=+3V3 2=GND";
    assert_eq!(with(supply, ""), ["C1 U1.VCC", "C2 U1.VCC"]);
    assert_eq!(
        with(supply, third).iter().filter(|need| need.ends_with("J1.1")).count(),
        1
    );
    // A module on the other side of the connector draws current as a chip does.
    assert!(with("1=SDA 2=+3V3 3=GND", "").contains(&"C2 J1.2".to_owned()));
    // With no chip to serve, the capacitor is there for the connector.
    let alone = "
        J1 Connector:PinHeader_1x03 | 1=UPDI 2=+3V3 3=GND
        TP1 Lib:X | 1=UPDI
        C1 Device:C 100n | 1=+3V3 2=GND";
    assert_eq!(needs(alone, Kind::Decoupling), ["C1 J1.2"]);
}

#[test]
fn a_large_capacitor_is_where_the_supply_comes_in() {
    let entry = "
        J1 Connector:Screw_Terminal | 1=+5V 2=GND
        U1 Lib:Chip | VCC=+5V! GND=GND
        C1 Device:C 10u | 1=+5V 2=GND
        C2 Device:C 100u | 1=+5V 2=GND";
    let bulk = needs(entry, Kind::Bulk);
    assert!(bulk.iter().any(|need| need.ends_with("J1.1")), "{bulk:?}");
}

/// How far each capacitor may be from its pin, in millimetres.
fn limits(lines: &str) -> Vec<(String, Option<i64>)> {
    let near = |need: &crate::Need| match &need.ask {
        Ask::Near { what, limit, .. } if what.part().starts_with("id-C") => {
            Some((what.part()[3..].to_owned(), limit.map(|limit| limit / 1_000_000)))
        }
        _ => None,
    };
    let mut limits: Vec<_> = found(lines).1.needs.iter().filter_map(near).collect();
    limits.sort();
    limits
}

#[test]
fn a_capacitor_at_a_supply_has_a_limit_where_a_source_gives_one() {
    let of = |list: &[(&str, Option<i64>)]| -> Vec<(String, Option<i64>)> {
        list.iter().map(|(name, limit)| (name.to_string(), *limit)).collect()
    };
    let regulator = "
        U1 Regulator_Linear:LP2985 | IN=+5V! OUT=+3V3^ GND=GND
        C1 Device:C 1u | 1=+5V 2=GND
        C2 Device:C 2.2u | 1=+3V3 2=GND
        J1 Connector:Header | 1=+3V3 2=GND 3=SDA
        J2 Connector:Header | 1=SDA 2=GND";
    assert_eq!(limits(regulator), of(&[("C1", Some(10)), ("C2", Some(10))]));
    assert_eq!(limits(BUCK)[0], ("C1".to_owned(), Some(20)));
    // Nothing but connectors, and what one of them feeds is further away than its pins.
    let adapter = "
        J1 Connector:Socket | 1=+3V3 2=GND 3=TX
        J2 Connector:Socket | 1=+3V3 2=GND 3=TX
        C1 Device:C 100n | 1=+3V3 2=GND
        C2 Device:C 22u | 1=+3V3 2=GND";
    assert_eq!(limits(adapter), of(&[("C1", Some(50)), ("C2", Some(50))]));
    // Where a supply comes in, no source has a figure.
    let entry = "
        J1 Connector:Barrel_Jack | 1=+3V3 2=GND
        C1 Device:C 22u | 1=+3V3 2=GND";
    assert_eq!(limits(entry), of(&[("C1", None)]));
}

#[test]
fn without_a_drawing_a_capacitor_belongs_to_the_chip_numbered_from_the_same_hundred() {
    let circuit = "
        U200 Lib:Micro | VCC=+3V3! SDA=SDA GND=GND
        U300 Lib:Codec | VCC=+3V3! SDA=SDA GND=GND
        C301 Device:C 100n | 1=+3V3 2=GND
        C201 Device:C 100n | 1=+3V3 2=GND";
    assert_eq!(needs(circuit, Kind::Decoupling), ["C201 U200.VCC", "C301 U300.VCC"]);
}

/// As at the outputs of a TPA3130D2, whose symbol may call them anything.
#[test]
fn the_filter_of_an_output_is_at_its_coil_and_not_at_the_connector() {
    let amplifier = "
        U1 Lib:Amplifier | VCC=+15V! OUTP=DRIVEN BSP=BOOT GND=GND
        L1 Device:L 10u | 1=DRIVEN 2=SPEAKER
        C1 Device:C 220n | 1=BOOT 2=DRIVEN
        C2 Device:C 1u | 1=SPEAKER 2=GND
        R1 Device:R 3.3 | 1=SPEAKER 2=DAMP
        C3 Device:C 10n | 1=DAMP 2=GND
        J1 Connector:Screw_Terminal | 1=SPEAKER 2=GND";
    assert_eq!(needs(amplifier, Kind::Inductor), ["L1 U1.OUTP"]);
    assert_eq!(needs(amplifier, Kind::Output), ["C2 L1.2"]);
    assert_eq!(needs(amplifier, Kind::Snubber), ["C3 R1.2", "R1 L1.2"]);
    // A coil that filters the supply of a chip isn't driven, and the capacitor belongs to the pin.
    let filtered = "
        J1 Connector:Barrel_Jack | 1=+5V 2=GND
        U1 Lib:Chip | VDDA=ANALOG! GND=GND
        L1 Device:L 10u | 1=+5V 2=ANALOG
        C1 Device:C 10u | 1=+5V 2=GND
        C2 Device:C 1u | 1=ANALOG 2=GND";
    assert_eq!(needs(filtered, Kind::Inductor), NONE);
    assert_eq!(needs(filtered, Kind::Decoupling), ["C1 J1.1", "C2 U1.VDDA"]);
}
