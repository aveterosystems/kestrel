use super::{found, needs};
use crate::Kind;

const NONE: [&str; 0] = [];

#[test]
fn a_crystal_has_two_pins_two_capacitors_and_a_resistor() {
    let crystal = "
        U1 Lib:Chip | VDD=+3V3! XIN=XI XOUT=XO GND=GND
        Y1 Device:Crystal 12MHz | 1=XI 2=XB
        R1 Device:R 1k | 1=XO 2=XB
        R2 Device:R 1M | 1=XI 2=XB
        C1 Device:C 15p | 1=XI 2=GND
        C2 Device:C 15p | 1=XB 2=GND";
    assert_eq!(needs(crystal, Kind::Crystal), ["Y1.1 U1.XIN", "Y1.2 U1.XOUT"]);
    assert_eq!(needs(crystal, Kind::CrystalCapacitor), ["C1 Y1.1", "C2 Y1.2"]);
    assert_eq!(needs(crystal, Kind::CrystalResistor), ["R1 U1.XOUT", "R2 Y1.1"]);
    assert_eq!(needs(crystal, Kind::Group), ["U1 C1 Y1 C2 R1 R2"]);
    // An oscillator comes in the same case, but takes a supply.
    let oscillator = "
        U1 Lib:Chip | VDD=+3V3! CLK=CLK GND=GND
        Y1 Oscillator:X 12MHz | VDD=+3V3! OUT=CLK> GND=GND
        C1 Device:C 100n | 1=+3V3 2=GND";
    assert_eq!(needs(oscillator, Kind::Crystal), NONE);
}

#[test]
fn a_small_resistor_between_two_paired_pins_measures_a_current() {
    let with = |ohms: &str, minus: &str| {
        format!(
            "U1 Lib:Monitor | VS=+3V3! IN+=+12V IN-={minus} GND=GND
             J1 Connector:X | 1=+12V 2=GND
             R1 Device:R {ohms} | 1=+12V 2=LOAD"
        )
    };
    assert_eq!(needs(&with("10m", "LOAD"), Kind::Sense), ["R1.1 U1.IN+", "R1.2 U1.IN-"]);
    // One that is a wire, one that is too large, and one that nobody looks at.
    for (ohms, minus) in [("0", "LOAD"), ("100", "LOAD"), ("10m", "OTHER")] {
        assert_eq!(needs(&with(ohms, minus), Kind::Sense), NONE, "{ohms} {minus}");
    }
}

#[test]
fn protection_stands_between_the_connector_and_the_chip() {
    let with = |library: &str| {
        format!(
            "J1 Connector:USB_C | D=DP GND=GND
             D1 {library} | K=DP A=GND
             R1 Device:R 22 | 1=DP 2=IN
             U1 Lib:Chip | VDD=+3V3! DP=IN GND=GND"
        )
    };
    let protected = with("Power_Protection:X");
    assert_eq!(needs(&protected, Kind::Protection), ["D1 J1.D", "J1.D D1.K U1.DP"]);
    assert_eq!(needs(&with("Device:D"), Kind::Protection), NONE);
    // Without a connector there is nothing to be close to.
    assert_eq!(
        needs(&protected.replace("J1 Connector:USB_C", "TP1 Lib:X"), Kind::Protection),
        NONE
    );
}

#[test]
fn an_antenna_has_its_matching_in_order() {
    let radio = "
        U1 Lib:Radio | VDD=+3V3! RF=A GND=GND
        C1 Device:C 1p | 1=A 2=GND
        L1 Device:L 2n | 1=A 2=B
        C2 Device:C 1p | 1=B 2=GND
        AE1 Device:Antenna | A=B GND=GND";
    let matching = needs(radio, Kind::Matching);
    assert_eq!(
        matching,
        [
            "AE1.A C2.1 L1.1 C1.1 U1.RF",
            "C1 L1.1",
            "C2 AE1.A",
            "L1 AE1.A",
            "U1 L1.1"
        ]
    );
    let straight = "U1 Lib:Radio | VDD=+3V3! RF=A GND=GND
        J1 Connector_Coaxial:U.FL | 1=A 2=GND";
    assert_eq!(needs(straight, Kind::Matching), ["U1 J1.1"]);
    assert_eq!(needs(radio, Kind::Antenna), ["AE1"]);
    // The same filter before a chip that has no antenna.
    let filter = radio.replace("AE1 Device:Antenna", "U2 Lib:Chip").replace("RF=", "IN=");
    assert_eq!(needs(&filter, Kind::Matching), NONE);
    let module = "U1 RF_Module:ESP32-WROOM-32 | VDD=+3V3! GND=GND IO=X";
    assert_eq!(needs(module, Kind::Antenna), ["U1", "U1"]);
}

#[test]
fn a_resistor_in_a_line_belongs_at_its_driver() {
    let with = |ohms: &str| {
        format!(
            "U1 Lib:Chip | VDD=+3V3! RX=B GND=GND
             U2 Lib:Chip | VDD=+3V3! TX=A> GND=GND
             R1 Device:R {ohms} | 1=B 2=A"
        )
    };
    assert_eq!(needs(&with("33"), Kind::Series), ["R1 U2.TX"]);
    assert_eq!(needs(&with("100k"), Kind::Series), NONE);
    assert_eq!(needs(&with("0"), Kind::Series), NONE);
    let light = "
        U1 Lib:Chip | VDD=+3V3! IO=A> GND=GND
        R1 Device:R 330 | 1=A 2=B
        D1 Device:LED | A=B K=GND";
    assert_eq!(needs(light, Kind::Series), NONE);
    assert_eq!(needs(light, Kind::Group), ["D1 R1", "R1 D1.A"]);
}

#[test]
fn pulls_resets_and_settings() {
    let chip = "
        U1 Lib:Chip | VDD=+3V3! NRST=RESET SDA=SDA ILIM=LIM IN1=HALF GND=GND
        R1 Device:R 4.7k | 1=+3V3 2=SDA
        R2 Device:R 10k | 1=+3V3 2=RESET
        R3 Device:R 20k | 1=LIM 2=GND
        R4 Device:R 10k | 1=+3V3 2=HALF
        R5 Device:R 10k | 1=HALF 2=GND
        C1 Device:C 100n | 1=RESET 2=GND
        C2 Device:C 100n | 1=+3V3 2=GND";
    assert_eq!(needs(chip, Kind::Pull), ["R1 U1.SDA", "R2 U1.NRST"]);
    assert_eq!(needs(chip, Kind::Reset), ["C1 U1.NRST"]);
    // Two that divide a voltage pull nothing.
    assert_eq!(needs(chip, Kind::Setting), ["R3 U1.ILIM", "R4 U1.IN1", "R5 U1.IN1"]);
}

#[test]
fn plugs_from_the_side_are_at_an_edge() {
    let parts = "
        J1 Connector:USB_C_Receptacle | VBUS=+5V GND=GND
        J2 Connector:PinHeader_1x02_Vertical | 1=+5V 2=GND
        SW1 Switch:SW_Push_Angle | 1=A 2=GND
        SW2 Switch:SW_Push | 1=A 2=GND";
    assert_eq!(needs(parts, Kind::Edge), ["J1", "SW1"]);
}

#[test]
fn pairs_are_lines_and_not_the_ends_of_one_capacitor() {
    let count = |extra: &str| {
        let lines = format!(
            "J1 Connector:USB | D+=USB_D+ D-=USB_D- GND=GND
             U1 Lib:Chip | VDD=+3V3! DP=USB_D+ DM=USB_D- GND=GND
             {extra}"
        );
        found(&lines).1.pairs.len()
    };
    assert_eq!(count(""), 1);
    assert_eq!(count("C1 Device:C 1u | 1=USB_D+ 2=USB_D-"), 0);
}
