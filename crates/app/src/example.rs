//! A made-up board to show until files can be opened. Nothing in it comes from a real design.

use std::{collections::BTreeMap, sync::Arc};

use ecad_model::*;
use ecad_sim::{Demand, Setup};

use crate::{
    design::Design,
    supply::{Rail, Supplies},
};

/// Reference, value, footprint, what it is, sheet, place in millimetres, and its pins as
/// `name=net`, numbered in order. An empty net leaves the pin loose.
type Part = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    usize,
    (f64, f64),
    &'static str,
);

const SHEETS: [&str; 5] = ["Top level", "Power", "Processor", "USB and debug", "Connectors"];

const PARTS: &[Part] = &[
    (
        "U1",
        "BLE module",
        "RF:Module_15x12",
        "Bluetooth module with antenna",
        2,
        (46., 11.4),
        "GND=GND VDD=VDD SWDIO=SWD.IO SWCLK=SWD.CLK RESET=~{RESET} A0=ANALOG.A0 A1=ANALOG.A1 A2=ANALOG.A2 A3=ANALOG.A3 A4=ANALOG.A4 A5=ANALOG.A5 SCK=SPI.SCK SDO=SPI.SDO SDI=SPI.SDI RX=UART.RX TX=UART.TX SCL=I2C.SCL SDA=I2C.SDA CS=FLASH.CS IO0=FLASH.IO0 IO1=FLASH.IO1 IO2=FLASH.IO2 IO3=FLASH.IO3 CLK=FLASH.CLK D5=GPIO.D5 D6=GPIO.D6 D9=GPIO.D9 D10=GPIO.D10 D11=GPIO.D11 D12=GPIO.D12 D13=GPIO.D13 LED=LED.STATUS BTN=BTN.USER GND=GND",
    ),
    (
        "U2",
        "Power manager",
        "Package_DFN_QFN:QFN-32_5x5",
        "Charger, two buck converters and two load switches",
        1,
        (28.6, 11.4),
        "VOUT1=VSYS PVSS1=GND SW1=SW1 PVDD=VSYS SW2=SW2 PVSS2=GND GPIO0=PMIC.INT GPIO1=ENABLE GPIO2= GPIO3= GPIO4= VDDIO=VDD SDA=I2C.SDA SCL=I2C.SCL SHPHLD=SHIP VSET2=VSET2 VSET1=GND NTC=GND VBAT=+BATT VSYS=VSYS VBUS=VBUS VBUSOUT=USB.VBUS CC1=USB.CC1 CC2=USB.CC2 LED0=LED.RED LED1=LED.GREEN LED2=LED.BLUE LSIN1=GND LSOUT1=GND LSIN2=GND LSOUT2=GND VOUT2=VDD AVSS=GND",
    ),
    (
        "U3",
        "USB protection",
        "Package_TO_SOT_SMD:SOT-563",
        "Guards the USB pair against static",
        3,
        (9.6, 11.6),
        "1=USB.D+ 2=USB.D- 3=GND 4=USB.CC1 5=USB.CC2 6=USB.VBUS",
    ),
    (
        "U4",
        "2 MB flash",
        "Package_SON:USON-8_2x3",
        "Serial flash memory",
        2,
        (40.5, 13.4),
        "CS=FLASH.CS IO1=FLASH.IO1 IO2=FLASH.IO2 GND=GND IO0=FLASH.IO0 CLK=FLASH.CLK IO3=FLASH.IO3 VCC=VDD",
    ),
    (
        "U5",
        "Debug controller",
        "Package_DFN_QFN:QFN-48_6x6",
        "USB microcontroller that programs the module",
        3,
        (17.8, 14.8),
        "VDD=DBG.VDD D-=USB.D- D+=USB.D+ VBUS=USB.VBUS XC1=XTAL2.IN XC2=XTAL2.OUT GND=GND RESET=DBG.RESET TX=UART.RX RX=UART.TX SWDIO=SWD.IO SWCLK=SWD.CLK P1=DBG.LED P2=~{RESET} P3= P4= P5= P6= P7= P8= DEC1=DBG.DEC1 DEC2=DBG.DEC2 DEC3=DBG.DEC3 GND=GND",
    ),
    (
        "U6",
        "Level shifter",
        "Package_DFN_QFN:VQFN-14_3x3",
        "Lets the two processors run at different voltages",
        3,
        (36.2, 11.5),
        "VCCA=DBG.VDD A1=SWD.IO A2=SWD.CLK A3=UART.RX A4=UART.TX GND=GND OE=SHIFT.OE VCCB=VDD B1=TRG.SWDIO B2=TRG.SWCLK B3=TRG.RX B4=TRG.TX",
    ),
    (
        "J1",
        "Conn_01x16",
        "Connector_PinHeader_2.54mm:Castellated_1x16",
        "Left header",
        4,
        (33.4, 20.9),
        "Pin_1=~{RESET} Pin_2=VDD Pin_3= Pin_4=GND Pin_5=ANALOG.A0 Pin_6=ANALOG.A1 Pin_7=ANALOG.A2 Pin_8=ANALOG.A3 Pin_9=ANALOG.A4 Pin_10=ANALOG.A5 Pin_11=SPI.SCK Pin_12=SPI.SDO Pin_13=SPI.SDI Pin_14=UART.RX Pin_15=UART.TX Pin_16=SHIP",
    ),
    (
        "J2",
        "Conn_01x12",
        "Connector_PinHeader_2.54mm:Castellated_1x12",
        "Right header",
        4,
        (38.2, 1.9),
        "Pin_1=+BATT Pin_2=ENABLE Pin_3=VSYS Pin_4=GPIO.D13 Pin_5=GPIO.D12 Pin_6=GPIO.D11 Pin_7=GPIO.D10 Pin_8=GPIO.D9 Pin_9=GPIO.D6 Pin_10=GPIO.D5 Pin_11=I2C.SCL Pin_12=I2C.SDA",
    ),
    (
        "J3",
        "USB-C",
        "Connector_USB:USB_C_16P",
        "USB socket",
        3,
        (3.4, 11.4),
        "A1=GND A4=USB.VBUS A5=USB.CC1 A6=USB.D+ A7=USB.D- A8= B1=GND B4=USB.VBUS B5=USB.CC2 B6=USB.D+ B7=USB.D- B8= SH=GND",
    ),
    (
        "J4",
        "Battery",
        "Connector_JST:JST_PH_2P",
        "Lithium cell",
        1,
        (17.9, 5.),
        "Pin_1=+BATT Pin_2=GND",
    ),
    (
        "J5",
        "Sensor",
        "Connector_JST:JST_SH_4P",
        "I²C sensor port",
        4,
        (8.9, 3.2),
        "Pin_1=GND Pin_2=VDD Pin_3=I2C.SDA Pin_4=I2C.SCL",
    ),
    (
        "J6",
        "Antenna",
        "Connector_JST:JST_SH_2P",
        "Tag antenna",
        4,
        (8.7, 20.8),
        "Pin_1=NFC.1 Pin_2=NFC.2",
    ),
    (
        "D1",
        "Red",
        "LED_SMD:LED_0603",
        "Status light",
        2,
        (45.8, 18.2),
        "A=LED.K1 K=GND",
    ),
    (
        "D2",
        "Schottky",
        "Diode_SMD:SOD-323",
        "Keeps the battery from feeding the USB socket",
        1,
        (13.4, 4.4),
        "K=VBUS A=USB.VBUS",
    ),
    (
        "D3",
        "RGB",
        "LED_SMD:LED_ARGB_1616",
        "Charge light",
        1,
        (23.6, 11.4),
        "A=VSYS R=LED.RED G=LED.GREEN B=LED.BLUE",
    ),
    (
        "L1",
        "2.2uH",
        "Inductor_SMD:L_1008",
        "Coil for the first converter",
        1,
        (29.6, 17.6),
        "1=SW1 2=VSYS",
    ),
    (
        "L2",
        "2.2uH",
        "Inductor_SMD:L_1008",
        "Coil for the second converter",
        1,
        (32.4, 6.2),
        "1=SW2 2=VDD",
    ),
    (
        "Y1",
        "32.768kHz",
        "Crystal:Crystal_3215",
        "Clock crystal",
        2,
        (42., 4.7),
        "1=XTAL1.IN 2=XTAL1.OUT",
    ),
    (
        "Y2",
        "32MHz",
        "Crystal:Crystal_2016",
        "Debug controller crystal",
        3,
        (12.6, 16.7),
        "1=XTAL2.IN 2=GND 3=XTAL2.OUT 4=GND",
    ),
    (
        "SW1",
        "Reset",
        "Button_Switch_SMD:SW_3x4",
        "Reset button",
        2,
        (36.7, 17.),
        "1=~{RESET} 2=GND",
    ),
    (
        "SW2",
        "User",
        "Button_Switch_SMD:SW_3x4",
        "User button",
        2,
        (36.7, 5.9),
        "1=BTN.USER 2=GND",
    ),
    ("C1", "100nF", "Capacitor_SMD:C_0402", "", 1, (32., 12.2), "1=VDD 2=GND"),
    (
        "C2",
        "10uF",
        "Capacitor_SMD:C_0603",
        "",
        1,
        (29.8, 15.2),
        "1=VSYS 2=GND",
    ),
    (
        "C3",
        "10uF",
        "Capacitor_SMD:C_0603",
        "",
        1,
        (26.8, 15.2),
        "1=VSYS 2=GND",
    ),
    ("C4", "10uF", "Capacitor_SMD:C_0603", "", 1, (29.5, 5.3), "1=VSYS 2=GND"),
    (
        "C5",
        "1uF",
        "Capacitor_SMD:C_0402",
        "",
        1,
        (27.9, 5.3),
        "1=USB.VBUS 2=GND",
    ),
    ("C6", "1uF", "Capacitor_SMD:C_0402", "", 1, (25.8, 5.3), "1=VBUS 2=GND"),
    (
        "C7",
        "10uF",
        "Capacitor_SMD:C_0603",
        "",
        1,
        (21.4, 12.4),
        "1=+BATT 2=GND",
    ),
    ("C8", "10uF", "Capacitor_SMD:C_0603", "", 1, (31.2, 17.4), "1=VDD 2=GND"),
    (
        "C9",
        "12pF",
        "Capacitor_SMD:C_0402",
        "",
        2,
        (41.2, 6.9),
        "1=XTAL1.IN 2=GND",
    ),
    (
        "C10",
        "12pF",
        "Capacitor_SMD:C_0402",
        "",
        2,
        (43., 6.9),
        "1=XTAL1.OUT 2=GND",
    ),
    (
        "C11",
        "2.2uF",
        "Capacitor_SMD:C_0402",
        "",
        1,
        (31.8, 7.),
        "1=+BATT 2=GND",
    ),
    (
        "C12",
        "100nF",
        "Capacitor_SMD:C_0402",
        "",
        2,
        (41.1, 16.1),
        "1=VDD 2=GND",
    ),
    (
        "C13",
        "300pF",
        "Capacitor_SMD:C_0402",
        "",
        4,
        (9.9, 18.2),
        "1=NFC.1 2=GND",
    ),
    (
        "C14",
        "300pF",
        "Capacitor_SMD:C_0402",
        "",
        4,
        (7.9, 18.2),
        "1=NFC.2 2=GND",
    ),
    (
        "C15",
        "100nF",
        "Capacitor_SMD:C_0402",
        "",
        3,
        (20., 18.2),
        "1=DBG.VDD 2=GND",
    ),
    (
        "C16",
        "4.7uF",
        "Capacitor_SMD:C_0603",
        "",
        3,
        (14.9, 18.2),
        "1=DBG.VDD 2=GND",
    ),
    (
        "C17",
        "100nF",
        "Capacitor_SMD:C_0402",
        "",
        3,
        (16.3, 10.9),
        "1=DBG.DEC1 2=GND",
    ),
    (
        "C18",
        "12pF",
        "Capacitor_SMD:C_0402",
        "",
        3,
        (10.8, 15.8),
        "1=XTAL2.IN 2=GND",
    ),
    (
        "C19",
        "100nF",
        "Capacitor_SMD:C_0402",
        "",
        3,
        (21.4, 17.),
        "1=DBG.DEC2 2=GND",
    ),
    (
        "C20",
        "12pF",
        "Capacitor_SMD:C_0402",
        "",
        3,
        (12.7, 18.6),
        "1=XTAL2.OUT 2=GND",
    ),
    (
        "C21",
        "1uF",
        "Capacitor_SMD:C_0402",
        "",
        3,
        (13.4, 14.2),
        "1=DBG.DEC3 2=GND",
    ),
    (
        "C22",
        "4.7uF",
        "Capacitor_SMD:C_0603",
        "",
        3,
        (13.8, 13.2),
        "1=USB.VBUS 2=GND",
    ),
    (
        "C24",
        "100nF",
        "Capacitor_SMD:C_0402",
        "",
        3,
        (39., 9.4),
        "1=DBG.VDD 2=GND",
    ),
    (
        "C25",
        "100nF",
        "Capacitor_SMD:C_0402",
        "",
        3,
        (34.6, 8.2),
        "1=VDD 2=GND",
    ),
    (
        "R1",
        "100k",
        "Resistor_SMD:R_0402",
        "",
        3,
        (36.7, 14.5),
        "1=SHIFT.OE 2=GND",
    ),
    ("R2", "4.7k", "Resistor_SMD:R_0402", "", 4, (8., 7.3), "1=VDD 2=I2C.SDA"),
    (
        "R3",
        "4.7k",
        "Resistor_SMD:R_0402",
        "",
        4,
        (8.9, 7.3),
        "1=VDD 2=I2C.SCL",
    ),
    ("R4", "330k", "Resistor_SMD:R_0402", "", 1, (32.1, 8.8), "1=VSET2 2=GND"),
    (
        "R5",
        "1k",
        "Resistor_SMD:R_0402",
        "",
        2,
        (50.5, 18.6),
        "1=LED.STATUS 2=LED.K1",
    ),
    (
        "R6",
        "10k",
        "Resistor_SMD:R_0402",
        "",
        2,
        (48.3, 18.2),
        "1=BTN.USER 2=VDD",
    ),
    (
        "R7",
        "10k",
        "Resistor_SMD:R_0402",
        "",
        2,
        (50.5, 17.6),
        "1=~{RESET} 2=VDD",
    ),
    (
        "R8",
        "1k",
        "Resistor_SMD:R_0402",
        "",
        3,
        (24., 14.),
        "1=DBG.LED 2=DBG.RESET",
    ),
];

const CLASSES: [(&str, f64, f64, f64, f64, f64, f64); 3] = [
    ("Default", 0.15, 0.25, 0.45, 0.2, 0.125, 0.2),
    ("Power", 0.15, 0.4, 0.6, 0.3, 0.3, 0.2),
    ("USB pair", 0.2, 0.125, 0.45, 0.2, 0.125, 0.15),
];

/// Name, thickness in micrometres, material, permittivity, loss.
type Ply = (&'static str, f64, &'static str, Option<f64>, Option<f64>);
const STACK: [Ply; 15] = [
    ("F.Cu", 35., "Copper", None, None),
    ("", 100., "FR4", Some(4.5), Some(0.02)),
    ("In1.Cu", 35., "Copper", None, None),
    ("core", 300., "FR4", Some(4.6), Some(0.02)),
    ("In2.Cu", 35., "Copper", None, None),
    ("", 100., "FR4", Some(4.5), Some(0.02)),
    ("In3.Cu", 35., "Copper", None, None),
    ("core", 300., "FR4", Some(4.6), Some(0.02)),
    ("In4.Cu", 35., "Copper", None, None),
    ("", 100., "FR4", Some(4.5), Some(0.02)),
    ("In5.Cu", 35., "Copper", None, None),
    ("core", 300., "FR4", Some(4.6), Some(0.02)),
    ("In6.Cu", 35., "Copper", None, None),
    ("", 100., "FR4", Some(4.5), Some(0.02)),
    ("B.Cu", 35., "Copper", None, None),
];

pub fn design() -> Design {
    let (board, schematic) = build();
    let mut d = Design::new(board, schematic);
    let mut setup = Setup::default();
    let mut s = Supplies {
        design: &d,
        setup: &mut setup,
    };
    let part = |name: &str| d.facts.part_of.get(name).copied();
    for (net, volts, from, loads) in SUPPLIES {
        let (Some(net), Some(from)) = (d.board.net(net), part(from)) else {
            continue;
        };
        s.feed(net, from, *volts);
        let rail = Rail {
            net,
            volts: Some(*volts),
            source: Some(from),
            loads: vec![],
        };
        for (name, amps) in *loads {
            if let Some(p) = part(name) {
                s.draw(&rail, p, Some(Demand::Amps(*amps)));
            }
        }
    }
    for (name, watts) in WARM {
        if let Some(p) = part(name) {
            s.warm(p, Some(*watts));
        }
    }
    d.setup = setup;
    d
}

/// What feeds the example's power nets, and what each part takes from them in amperes.
type Supplied = (&'static str, f64, &'static str, &'static [(&'static str, f64)]);
const SUPPLIES: &[Supplied] = &[
    (
        "VDD",
        3.3,
        "L2",
        &[("U1", 0.18), ("U4", 0.025), ("U6", 0.01), ("J5", 0.1)],
    ),
    ("USB.VBUS", 5., "J3", &[("U2", 0.5), ("U5", 0.04)]),
];
/// What its parts give off, in watts.
const WARM: &[(&str, f64)] = &[("U1", 0.45), ("U2", 0.38), ("U5", 0.12), ("L2", 0.06)];

/// The same board with this many more nets and tracks, to see how the tables cope.
pub fn big(rows: u32) -> Design {
    let (mut board, schematic) = build();
    let first = board.nets.len() as u32;
    let nets = Arc::make_mut(&mut board.nets);
    nets.extend((0..rows).map(|i| Net {
        name: format!("/Bus/LANE{}.{i}", i % 64).into(),
        class: i % 3,
    }));
    Arc::make_mut(&mut board.tracks).extend((0..rows).map(|i| {
        let (x, y) = ((i * 7 % 5800) as f64 / 100., (i * 13 % 2200) as f64 / 100.);
        let long = 0.3 + (i % 90) as f64 / 10.;
        line(
            (x, y),
            (x + long, y),
            0.1 + (i % 5) as f64 * 0.05,
            LayerId((i % 8) as u8),
            NetId(first + i),
        )
    }));
    Design::new(board, schematic)
}

fn line(a: (f64, f64), b: (f64, f64), width: f64, layer: LayerId, net: NetId) -> Track {
    Track {
        shape: TrackShape::Line {
            start: Point::mm(a.0, a.1),
            end: Point::mm(b.0, b.1),
        },
        width: mm(width),
        layer,
        net,
        locked: false,
        src: None,
    }
}

fn build() -> (Board, Schematic) {
    let layer = |name: &str, kind, side| Layer {
        name: name.into(),
        title: None,
        kind,
        side,
    };
    let mut layers: Vec<Layer> = STACK
        .iter()
        .filter(|s| s.0.ends_with(".Cu"))
        .map(|s| {
            let side = match s.0 {
                "F.Cu" => Side::Top,
                "B.Cu" => Side::Bottom,
                _ => Side::Inner,
            };
            layer(s.0, LayerKind::Copper(CopperUse::Signal), side)
        })
        .collect();
    for (name, kind) in [
        ("SilkS", LayerKind::Silk),
        ("Mask", LayerKind::Mask),
        ("Paste", LayerKind::Paste),
    ] {
        layers.push(layer(&format!("F.{name}"), kind, Side::Top));
        layers.push(layer(&format!("B.{name}"), kind, Side::Bottom));
    }
    let edge = LayerId(layers.len() as u8);
    layers.push(layer("Edge.Cuts", LayerKind::Edge, Side::Top));

    let mask = |name: &str| StackLayer {
        name: name.into(),
        kind: StackKind::Finish,
        thickness: 10_000,
        material: None,
        colour: Some("Black".into()),
        permittivity: Some(3.3),
        loss_tangent: None,
        roughness: None,
    };
    let mut copper = 0;
    let mut stackup = vec![mask("F.Mask")];
    stackup.extend(STACK.iter().map(|&(name, thick, material, er, loss)| {
        let kind = if name.ends_with(".Cu") {
            copper += 1;
            StackKind::Copper(LayerId(copper - 1))
        } else if name == "core" {
            StackKind::Core
        } else {
            StackKind::Prepreg
        };
        StackLayer {
            name: name.into(),
            kind,
            thickness: (thick * 1e3) as Nm,
            material: Some(material.into()),
            colour: None,
            permittivity: er,
            loss_tangent: loss,
            roughness: None,
        }
    }));
    stackup.push(mask("B.Mask"));

    let mut nets = vec![
        Net::default(),
        Net {
            name: "GND".into(),
            class: 1,
        },
    ];
    let mut find = |name: &str| {
        if name.is_empty() {
            return NetId::NONE;
        }
        let at = nets.iter().position(|n| &*n.name == name).unwrap_or_else(|| {
            let class = match name {
                "VSYS" | "VDD" | "+BATT" | "VBUS" | "USB.VBUS" | "SW1" | "SW2" => 1,
                "USB.D+" | "USB.D-" => 2,
                _ => 0,
            };
            nets.push(Net {
                name: name.into(),
                class,
            });
            nets.len() - 1
        });
        NetId(at as u32)
    };

    let mut footprints = vec![];
    let mut ends: BTreeMap<NetId, Vec<(f64, f64)>> = BTreeMap::new();
    for &(reference, value, library, about, _, at, pins) in PARTS {
        let pins: Vec<&str> = pins.split(' ').collect();
        let pads: Vec<Pad> = pins
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let (function, net) = p.split_once('=').unwrap_or((p, ""));
                let net = find(net);
                let (spot, size) = pad_place(library, i, pins.len());
                if net != NetId::NONE {
                    ends.entry(net).or_default().push((at.0 + spot.0, at.1 + spot.1));
                }
                pad(i + 1, function, net, spot, size, library.contains("Castellated"))
            })
            .collect();
        let property = |name: &str, value: &str| Property {
            name: name.into(),
            value: value.into(),
            text: None,
        };
        footprints.push(Arc::new(Footprint {
            library: library.into(),
            uuid: reference.into(),
            place: Placement {
                at: Point::mm(at.0, at.1),
                angle: 0.,
            },
            side: Side::Top,
            locked: reference.starts_with('J'),
            properties: vec![property("Reference", reference), property("Value", value)],
            description: Some(if about.is_empty() { plain(reference) } else { about }.into()),
            path: None,
            flags: FootprintFlags {
                smd: true,
                ..Default::default()
            },
            pads,
            shapes: vec![],
            texts: vec![],
            zones: vec![],
            models: vec![],
            net_ties: vec![],
            clearance: None,
            src: None,
        }));
    }

    let (vdd, vsys) = (find("VDD"), find("VSYS"));

    // Each net runs from pad to pad: a diagonal, then a straight, changing layer half way when long.
    let (mut tracks, mut vias) = (vec![], vec![]);
    for (&net, ends) in ends.iter().filter(|(n, _)| **n != NetId(1)) {
        let class = &CLASSES[nets[net.0 as usize].class as usize];
        let mut ends = ends.clone();
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (i, pair) in ends.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let d = dx.abs().min(dy.abs());
            let knee = (a.0 + d * dx.signum(), a.1 + d * dy.signum());
            let far = dx.hypot(dy) > 9.;
            let under = [LayerId(7), LayerId(2), LayerId(4)][(net.0 as usize + i) % 3];
            let second = if far { under } else { LayerId(0) };
            if d > 0. {
                tracks.push(line(a, knee, class.2, LayerId(0), net));
            }
            tracks.push(line(knee, b, class.2, second, net));
            if far {
                for at in [knee, b] {
                    vias.push(via(at, class.3, class.4, net));
                }
            }
        }
    }
    for i in 0..60 {
        let at = (2. + (i % 20) as f64 * 2.85, 2.2 + (i / 20) as f64 * 9.);
        vias.push(via(at, 0.45, 0.2, NetId(1)));
    }

    // Every ground pad goes straight down to the ground planes.
    vias.extend(ends[&NetId(1)].iter().map(|at| via(*at, 0.45, 0.2, NetId(1))));

    let ring = |g: f64| {
        let (w, h) = (58.4 - g, 22.9 - g);
        vec![vec![Point::mm(g, g), Point::mm(w, g), Point::mm(w, h), Point::mm(g, h)]]
    };
    let zone = |net, on: &[u8]| {
        Arc::new(Zone {
            name: None,
            net,
            layers: on.iter().map(|l| LayerId(*l)).collect(),
            outline: ring(0.3),
            fills: on
                .iter()
                .map(|l| ZoneFill {
                    layer: LayerId(*l),
                    outline: ring(0.3).concat(),
                    island: false,
                })
                .collect(),
            priority: 0,
            clearance: mm(0.2),
            min_width: mm(0.2),
            join: PadJoin::Spokes,
            spoke_gap: mm(0.3),
            spoke_width: mm(0.3),
            keepout: None,
            teardrop: false,
            locked: false,
            src: None,
        })
    };
    let zones = vec![zone(NetId(1), &[1, 3, 5, 6]), zone(vdd, &[2]), zone(vsys, &[4])];

    let outline = Shape {
        kind: ShapeKind::Rect {
            a: Point::ZERO,
            b: Point::mm(58.4, 22.9),
            radius: mm(2.5),
        },
        width: mm(0.1),
        style: LineStyle::Solid,
        fill: Fill::None,
        layer: edge,
        net: NetId::NONE,
        src: None,
    };
    let title = Title {
        title: "Example Feather".into(),
        paper: "A4".into(),
        ..Default::default()
    };
    let classes = CLASSES
        .iter()
        .map(|&(name, gap, track, size, drill, pair, between)| NetClass {
            name: name.into(),
            clearance: Some(mm(gap)),
            track_width: Some(mm(track)),
            via_size: Some(mm(size)),
            via_drill: Some(mm(drill)),
            pair_width: Some(mm(pair)),
            pair_gap: Some(mm(between)),
        })
        .collect();
    let board = Board {
        thickness: mm(1.6),
        title: title.clone(),
        layers: layers.into(),
        stackup: stackup.into(),
        limits: Limits {
            track_width: Some(mm(0.1)),
            hole: Some(mm(0.2)),
            annular_ring: Some(mm(0.05)),
            edge_clearance: Some(mm(0.127)),
            ..Default::default()
        }
        .into(),
        classes: Arc::new(classes),
        nets: nets.into(),
        tracks: tracks.into(),
        vias: vias.into(),
        zones: zones.into(),
        footprints: footprints.into(),
        shapes: vec![outline].into(),
        ..Default::default()
    };
    (board, sheets(title))
}

fn via(at: (f64, f64), size: f64, drill: f64, net: NetId) -> Via {
    Via {
        at: Point::mm(at.0, at.1),
        size: mm(size),
        drill: mm(drill),
        kind: ViaKind::Through,
        span: (LayerId(0), LayerId(7)),
        pads: (0..8).map(LayerId).collect(),
        net,
        locked: false,
        src: None,
    }
}

fn plain(reference: &str) -> &'static str {
    match reference.as_bytes()[0] {
        b'C' => "Ceramic capacitor",
        b'R' => "Resistor, 1%",
        _ => "",
    }
}

/// Where a pad sits: in a row for headers, side by side for small parts, else round a chip.
fn pad_place(library: &str, i: usize, count: usize) -> ((f64, f64), (f64, f64)) {
    if library.contains("Castellated") {
        return (((i as f64 - (count as f64 - 1.) / 2.) * 2.54, 0.), (1.7, 2.6));
    }
    if library.contains("USB_C") {
        return ((2.6, (i as f64 - (count as f64 - 1.) / 2.) * 0.5), (1.1, 0.3));
    }
    if count == 2 {
        let half = if library.contains("0402") { 0.48 } else { 0.8 };
        let size = if library.contains("0402") {
            (0.56, 0.62)
        } else {
            (0.8, 0.95)
        };
        return ((if i == 0 { -half } else { half }, 0.), size);
    }
    // The odd pad out in a flat package is the one under the chip.
    if library.contains("QFN") && i + 1 == count && count % 2 == 1 {
        return ((0., 0.), (3.5, 3.5));
    }
    let count = count.next_multiple_of(4);
    let side = count / 4;
    let along = (i % side) as f64 - (side as f64 - 1.) / 2.;
    let pitch = if count > 24 { 0.5 } else { 0.65 };
    let out = side as f64 * pitch / 2. + 0.55;
    match i / side {
        0 => ((-out, along * pitch), (0.8, 0.28)),
        1 => ((along * pitch, out), (0.28, 0.8)),
        2 => ((out, -along * pitch), (0.8, 0.28)),
        _ => ((-along * pitch, -out), (0.28, 0.8)),
    }
}

fn pad(number: usize, function: &str, net: NetId, at: (f64, f64), size: (f64, f64), hole: bool) -> Pad {
    Pad {
        number: number.to_string().into(),
        kind: if hole { PadKind::Through } else { PadKind::Smd },
        shape: PadShape::RoundRect { ratio: 0.2 },
        at: Point::mm(at.0, at.1),
        angle: 0.,
        size: (mm(size.0), mm(size.1)),
        offset: Point::ZERO,
        drill: hole.then(|| (mm(1.), mm(1.))),
        layers: if hole {
            (0..8).map(LayerId).collect()
        } else {
            [LayerId(0)].into_iter().collect()
        },
        net,
        function: Some(function.into()),
        mask_margin: None,
        paste_margin: None,
        paste_ratio: None,
        clearance: None,
        src: None,
    }
}

fn words(h: HAlign, small: bool) -> TextStyle {
    let size = mm(if small { 1. } else { 1.27 });
    TextStyle {
        size: (size, size),
        thickness: None,
        bold: false,
        italic: false,
        mirrored: false,
        h,
        v: VAlign::Middle,
        face: None,
    }
}

fn property(name: &str, text: &str, at: (f64, f64), h: HAlign, visible: bool) -> SchProperty {
    SchProperty {
        name: name.into(),
        text: SchText {
            text: text.into(),
            at: Point::mm(at.0, at.1),
            angle: 0.,
            style: words(h, false),
            visible,
            boxed: None,
            src: None,
        },
    }
}

/// How far apart pins are, and how long they are.
const PITCH: f64 = 2.54;
/// Room between the edge of the paper and what is on it.
const EDGE: f64 = 25.4;

/// Half the width and height of a symbol's body.
fn body(pins: usize) -> (f64, f64) {
    if pins == 2 {
        (1.016, 2.54)
    } else {
        (12.7, pins.div_ceil(2) as f64 * PITCH / 2. + PITCH / 2.)
    }
}

/// A box with its pins down both sides, or a small upright part when it has only two.
fn symbol(id: &str, reference: &str, pins: &[(&str, &str)]) -> SymbolDef {
    let (w, h) = body(pins.len());
    let two = pins.len() == 2;
    let shape = |kind, fill| SchShape {
        kind,
        width: 0,
        style: LineStyle::Solid,
        fill,
        colour: None,
        src: None,
    };
    let shapes = if two && reference.starts_with('C') {
        let plate = |y| {
            shape(
                ShapeKind::Line {
                    start: Point::mm(-2., y),
                    end: Point::mm(2., y),
                },
                SchFill::None,
            )
        };
        vec![plate(-0.6), plate(0.6)]
    } else {
        let kind = ShapeKind::Rect {
            a: Point::mm(-w, -h),
            b: Point::mm(w, h),
            radius: 0,
        };
        vec![shape(kind, SchFill::Background)]
    };
    let half = pins.len().div_ceil(2);
    let pins = pins.iter().enumerate().map(|(i, &(name, _))| {
        let end = if reference.starts_with('C') { 0.6 } else { h };
        let (at, angle, length) = match (two, i < half) {
            (true, true) => ((0., -5.08), 270., 5.08 - end),
            (true, false) => ((0., 5.08), 90., 5.08 - end),
            (false, left) => {
                let y = (i % half) as f64 * PITCH - (half as f64 - 1.) * PITCH / 2.;
                if left {
                    ((-w - 5.08, y), 0., 5.08)
                } else {
                    ((w + 5.08, y), 180., 5.08)
                }
            }
        };
        PinDef {
            kind: match name {
                "VDD" | "VDDIO" | "VBAT" | "VCC" | "VCCA" | "VCCB" => PinKind::PowerIn,
                "VOUT1" | "VOUT2" => PinKind::PowerOut,
                _ => PinKind::Passive,
            },
            shape: PinShape::Line,
            at: Point::mm(at.0, at.1),
            angle,
            length: mm(length),
            name: name.into(),
            number: (i + 1).to_string().into(),
            name_size: mm(1.27),
            number_size: mm(1.27),
            visible: true,
        }
    });
    SymbolDef {
        id: id.into(),
        show_pin_numbers: !two,
        show_pin_names: !two,
        pin_name_offset: mm(0.508),
        in_bom: true,
        on_board: true,
        units: vec![UnitDef {
            unit: 1,
            body: 1,
            shapes,
            texts: vec![],
            pins: pins.collect(),
        }],
        ..Default::default()
    }
}

/// Draws one sheet: the chips in rows, the small parts below them, and a label on every pin, by which they join.
fn sheet(i: usize, path: &str, title: Title) -> Sheet {
    let (mut library, mut symbols, mut labels, mut no_connects) = (vec![], vec![], vec![], vec![]);
    let (mut x, mut y, mut low) = (EDGE, EDGE, 0f64);
    let mut parts: Vec<&Part> = PARTS.iter().filter(|p| p.4 == i).collect();
    parts.sort_by_key(|p| std::cmp::Reverse(p.6.split(' ').count()));
    let mut small = false;
    for &&(reference, value, library_name, about, _, _, pins) in &parts {
        let pins: Vec<(&str, &str)> = pins.split(' ').map(|p| p.split_once('=').unwrap_or((p, ""))).collect();
        let two = pins.len() == 2;
        let (w, h) = body(pins.len());
        let (cell, tall) = if two { (15.24, 38.1) } else { (83.82, 2. * h + 15.24) };
        if x + cell > 390. || (two && !small && x > EDGE) {
            (x, y, low) = (EDGE, y + low, 0.);
        }
        small = two;
        low = low.max(tall);
        // On the grid that pins and wires share.
        let on_grid = |v: f64| (v / 1.27).round() * 1.27;
        let (cx, cy) = (on_grid(x + cell / 2.), on_grid(y + tall / 2.));
        x += cell;
        let def = symbol(&format!("Example:{reference}"), reference, &pins);
        for (pin, &(_, net)) in def.units[0].pins.iter().zip(&pins) {
            let at = pin.at + Point::mm(cx, cy);
            if net.is_empty() {
                no_connects.push(at);
                continue;
            }
            // A label points away from the pin, and reads from the left or from below.
            let (angle, h) = match pin.angle as i64 {
                0 => (0., HAlign::Right),
                180 => (0., HAlign::Left),
                270 => (90., HAlign::Left),
                _ => (90., HAlign::Right),
            };
            labels.push(Label {
                kind: LabelKind::Global(PortShape::Passive),
                text: net.into(),
                at,
                angle,
                style: words(h, true),
                properties: vec![],
                src: None,
            });
        }
        let (side, left) = (cx + w + 1.6, HAlign::Left);
        let named = if two {
            [
                ("Reference", reference, (side, cy - 1.27)),
                ("Value", value, (side, cy + 1.27)),
            ]
        } else {
            [
                ("Reference", reference, (cx - w, cy - h - 3.4)),
                ("Value", value, (cx - w, cy - h - 1.4)),
            ]
        };
        let mut properties: Vec<_> = named.map(|(n, text, at)| property(n, text, at, left, true)).into();
        let hidden = [("Footprint", library_name), ("Description", about)];
        properties.extend(hidden.map(|(n, text)| property(n, text, (cx, cy), left, false)));
        symbols.push(Symbol {
            uuid: reference.into(),
            def: Some(library.len()),
            id: def.id.clone(),
            place: Placement {
                at: Point::mm(cx, cy),
                angle: 0.,
            },
            mirror: Mirror::None,
            unit: 1,
            body: 1,
            in_bom: true,
            on_board: true,
            in_positions: true,
            do_not_fit: false,
            properties,
            instances: vec![SymbolInstance {
                path: path.into(),
                reference: reference.into(),
                unit: 1,
            }],
            src: None,
        });
        library.push(Arc::new(def));
    }
    Sheet {
        uuid: i.to_string().into(),
        file: format!("{}.kicad_sch", SHEETS[i]).into(),
        title,
        library: library.into(),
        symbols: symbols.into(),
        labels: labels.into(),
        no_connects: no_connects.into(),
        ..Default::default()
    }
}

fn sheets(title: Title) -> Schematic {
    let title = Title {
        paper: "A3".into(),
        ..title
    };
    let path = |i: usize| {
        if i == 0 {
            "/root".to_owned()
        } else {
            format!("/root/{i}")
        }
    };
    let mut sheets: Vec<_> = (0..SHEETS.len()).map(|i| sheet(i, &path(i), title.clone())).collect();
    // The top one holds the others.
    let child = |i: usize| {
        let (x, y) = (EDGE + ((i - 1) % 2) as f64 * 63.5, EDGE + ((i - 1) / 2) as f64 * 44.45);
        let file = sheets[i].file.clone();
        ChildSheet {
            uuid: i.to_string().into(),
            name: SHEETS[i].into(),
            at: Point::mm(x, y),
            size: (mm(50.8), mm(30.48)),
            pins: vec![],
            in_bom: true,
            on_board: true,
            do_not_fit: false,
            properties: vec![
                property("Sheetname", SHEETS[i], (x, y - 1.6), HAlign::Left, true),
                property("Sheetfile", &file, (x, y + 32.1), HAlign::Left, true),
            ],
            file,
            src: None,
        }
    };
    let children: Vec<_> = (1..SHEETS.len()).map(child).collect();
    sheets[0].children = children.into();
    let instances = (0..SHEETS.len())
        .map(|i| SheetInstance {
            sheet: i,
            parent: (i > 0).then_some(0),
            name: SHEETS[i].into(),
            path: path(i).into(),
            page: (i + 1).to_string().into(),
        })
        .collect::<Vec<_>>();
    Schematic {
        sheets: Arc::new(sheets.into_iter().map(Arc::new).collect()),
        instances: instances.into(),
    }
}
