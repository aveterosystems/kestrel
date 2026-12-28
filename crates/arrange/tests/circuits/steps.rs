//! Whole boards as the assistant drew them, one request after another on the same sheet. `---` is between two requests.

use std::collections::BTreeSet;
use std::time::Instant;

use ecad_arrange::{Request, Watch, arrange};

use crate::common::Folder;
use crate::read_back::{asked, draw, erc, ours, picture, save, theirs};
use crate::style::{blocks_of, style};
use crate::words::request;

const BOARDS: &[(&str, &str)] = &[
    ("motors", MOTORS),
    ("humidity", HUMIDITY),
    ("lamp", LAMP),
    ("esp", include_str!("trials/esp.txt")),
    ("amp", include_str!("trials/amp.txt")),
    ("charger", include_str!("trials/charger.txt")),
    ("imu", include_str!("trials/imu.txt")),
    ("motor", include_str!("trials/motor.txt")),
    ("sensor", include_str!("trials/sensor.txt")),
    ("rs485", include_str!("trials/rs485.txt")),
];

/// Everything that several requests ask for in one.
fn at_once(steps: &[Request]) -> Request {
    let mut all = Request::default();
    for step in steps {
        for net in &mut all.nets {
            net.pins.retain(|pin| !step.cut.contains(pin));
        }
        all.parts.extend(step.parts.iter().cloned());
        all.nets.extend(step.nets.iter().cloned());
        all.unused.extend(step.unused.iter().cloned());
        all.power.extend(step.power.iter().cloned());
    }
    all
}

/// The pins that a request joins, without those of KiCad's own symbols, and each of several under one number.
fn wanted(request: &Request) -> BTreeSet<BTreeSet<String>> {
    let each = |pin: String| {
        let (part, number) = pin.split_once('.').unwrap();
        let several = ecad_nets::stacked(number);
        several.map_or(vec![pin.clone()], |all| {
            all.iter().map(|one| format!("{part}.{one}")).collect()
        })
    };
    let sets = asked(request).into_iter();
    let sets = sets.map(|set| {
        let parts = set.into_iter().filter(|pin| !pin.starts_with('#'));
        parts.flat_map(each).collect::<BTreeSet<_>>()
    });
    sets.filter(|set| set.len() > 1).collect()
}

#[test]
#[ignore = "needs KiCad and its libraries"]
fn boards_are_joined_as_asked_step_by_step_and_at_once() {
    let only = std::env::var("ONLY").unwrap_or_default();
    let mut overlapping = Vec::new();
    for (name, text) in BOARDS.iter().filter(|board| board.0.contains(&only)) {
        let steps: Vec<Request> = text.split("---").map(request).collect();
        let all = at_once(&steps);
        for (name, steps) in [
            (format!("{name}-steps"), &steps[..]),
            (format!("{name}-whole"), std::slice::from_ref(&all)),
        ] {
            let folder = Folder::new(&name);
            let start = Instant::now();
            let (mut loaded, mut drawing) = draw(&folder, &steps[0]).unwrap();
            for step in &steps[1..] {
                loaded = ecad_kicad::load_schematic(&save(&loaded, &drawing)).unwrap();
                drawing = arrange(&loaded.schematic, step, Watch::default()).unwrap();
            }
            let took = start.elapsed().as_secs_f64();
            println!(
                "{name} | {} | {took:.1} s",
                style(&drawing.schematic, &blocks_of(steps))
            );
            let path = save(&loaded, &drawing);
            picture(&name, &path);
            assert_eq!(ours(&drawing.schematic), wanted(&all), "{name}");
            let kicads = theirs(&path).into_values().filter(|pins| pins.len() > 1).collect();
            assert_eq!(wanted(&all), kicads, "{name} in KiCad");
            overlapping.extend((drawing.figures.overlaps > 0).then_some(name.clone()));
            let texts = &drawing.schematic.sheets[0].texts;
            let titles: BTreeSet<_> = texts.iter().map(|title| &title.text).collect();
            assert_eq!(titles.len(), texts.len(), "{name} has a title twice");
            println!("    {:?}", erc(&path));
        }
    }
    assert!(
        overlapping.is_empty(),
        "Something lies on something else in {overlapping:?}"
    );
}

/// The same figures for schematics in a folder, `esp.kicad_sch` for the board `esp`.
#[test]
#[ignore = "needs a folder with schematics in MEASURE"]
fn sheets_are_measured() {
    let Some(folder) = std::env::var_os("MEASURE").map(std::path::PathBuf::from) else {
        return;
    };
    for (name, text) in BOARDS {
        let path = folder.join(format!("{name}.kicad_sch"));
        if path.exists() {
            let steps: Vec<Request> = text.split("---").map(request).collect();
            let loaded = ecad_kicad::load_schematic(&path).unwrap();
            println!("{name} | {}", style(&loaded.schematic, &blocks_of(&steps)));
        }
    }
}

const MOTORS: &str = "
power GND VCC +5V
[Supply input]
J1 Connector:Screw_Terminal_01x02 7-12V IN
Q1 Transistor_FET:DMP3099L DMP3099L
R1 Device:R 10k
D1 Diode:BZT52Bxx BZT52B10
C1 Device:C_Polarized 100uF 25V
[5 V buck]
U1 Regulator_Switching:AP63205WU AP63205WU
C2 Device:C 10uF 25V
C3 Device:C 100nF
C4 Device:C 100nF
L1 Device:L 6.8uH
C5 Device:C 22uF 10V
C6 Device:C 22uF 10V
[Power LED]
R2 Device:R 1k
D2 Device:LED green
[]
#FLG01 power:PWR_FLAG PWR_FLAG
#FLG02 power:PWR_FLAG PWR_FLAG
VIN_RAW = J1.1 Q1.3
GND = J1.2 R1.1 C1.2 U1.4 C2.2 C3.2 C5.2 C6.2 D2.1 #FLG02.1
VM_GATE = Q1.1 R1.2 D1.2
VM = Q1.2 D1.1 C1.1 U1.3 U1.2 C2.1 C3.1 #FLG01.1
BUCK_SW = U1.5 C4.2 L1.1
BUCK_BST = U1.6 C4.1
+5V = L1.2 U1.1 C5.1 C6.1 R2.1
LED_PWR = R2.2 D2.2
---
power GND VCC +5V
[Motor driver]
U2 Driver_Motor:DRV8833PWP DRV8833PWP
C7 Device:C 10uF 25V
C8 Device:C 100nF
C9 Device:C 10nF 25V
C10 Device:C 2.2uF
R3 Device:R 10k
J2 Connector:Screw_Terminal_01x02 MOTOR A
J3 Connector:Screw_Terminal_01x02 MOTOR B
[Microcontroller]
U3 MCU_Microchip_ATtiny:ATtiny1616-S ATtiny1616-S
C11 Device:C 100nF
C12 Device:C 1uF
J4 Connector_Generic:Conn_01x03 UPDI
[I2C]
J5 Connector_Generic:Conn_01x04 I2C
R4 Device:R 4.7k
R5 Device:R 4.7k
VM = U2.12 C7.1 C8.1 C9.2
VCP = U2.11 C9.1
VINT = U2.14 C10.1
GND = U2.13 U2.17 U2.3 U2.6 C7.2 C8.2 C10.2 U3.20 C11.2 C12.2 J4.3 J5.1
MOTA_1 = U2.2 J2.1
MOTA_2 = U2.4 J2.2
MOTB_1 = U2.7 J3.1
MOTB_2 = U2.5 J3.2
+5V = U3.1 C11.1 C12.1 J4.2 J5.2 R3.1 R4.1 R5.1
AIN1 = U2.16 U3.2
AIN2 = U2.15 U3.3
BIN1 = U2.9 U3.19
BIN2 = U2.10 U3.6
DRV_SLEEP = U2.1 U3.4
DRV_FAULT = U2.8 U3.5 R3.2
UPDI = U3.16 J4.1
SDA = U3.10 J5.3 R4.2
SCL = U3.11 J5.4 R5.2
x = U3.17 U3.18 U3.9 U3.8 U3.7 U3.12 U3.13 U3.14 U3.15
---
power GND VCC +5V
[5 V buck]
#FLG03 power:PWR_FLAG PWR_FLAG
[Motor driver]
#FLG04 power:PWR_FLAG PWR_FLAG
R6 Device:R 100k
+5V = #FLG03.1
VINT = U2.14 #FLG04.1
DRV_SLEEP = U2.1 R6.1
GND = R6.2
";

const HUMIDITY: &str = "
power GND VCC VBUS +3V3
[USB-C 5 V input]
J1 Connector:USB_C_Receptacle_PowerOnly_6P USB-C power
R1 Device:R 5.1k
R2 Device:R 5.1k
#FLG01 power:PWR_FLAG PWR_FLAG
#FLG02 power:PWR_FLAG PWR_FLAG
[3.3 V supply]
U1 Regulator_Linear:AP2112K-3.3 AP2112K-3.3
C1 Device:C 1u
C2 Device:C 1u
VBUS = J1.A9 J1.B9 #FLG01.1 U1.1 U1.3 C1.1
GND = J1.A12 J1.B12 J1.SH #FLG02.1 R1.2 R2.2 U1.2 C1.2 C2.2
CC1 = J1.A5 R1.1
CC2 = J1.B5 R2.1
+3V3 = U1.5 C2.1
---
power GND VCC +3V3
[Microcontroller]
U2 MCU_Microchip_ATtiny:ATtiny412-SS ATtiny412-SS
C3 Device:C 100n
J2 Connector:Conn_01x03_Pin UPDI
[Status LED]
D1 Device:LED Green
R3 Device:R 1k
[Sensor]
U3 Sensor_Humidity:SHT4x SHT40
C4 Device:C 100n
[I2C]
R4 Device:R 4.7k
R5 Device:R 4.7k
J3 Connector:Conn_01x04_Pin I2C
+3V3 = U2.1 C3.1 J2.2 U3.3 C4.1 R4.1 R5.1 J3.1
GND = U2.8 C3.2 J2.3 D1.1 U3.4 C4.2 J3.2
UPDI = U2.6 J2.1
SDA = U2.4 U3.1 R4.2 J3.3
SCL = U2.5 U3.2 R5.2 J3.4
LED = U2.7 R3.1
LED_A = R3.2 D1.2
x = U2.2 U2.3
";

const LAMP: &str = "
power GND VCC VBUS +3V3
[USB-C input]
J1 Connector:USB_C_Receptacle_PowerOnly_6P USB_C_Receptacle_PowerOnly_6P
R1 Device:R 5k1
R2 Device:R 5k1
D1 Device:D_TVS SMF5.0CA
[3.3 V supply]
U1 Regulator_Linear:AP2112K-3.3 AP2112K-3.3
C1 Device:C 10u
C2 Device:C 10u
[Power LED]
D2 Device:LED green
R3 Device:R 1k
[Output]
J2 Connector_Generic:Conn_01x02 Conn_01x02
[]
#FLG01 power:PWR_FLAG PWR_FLAG
#FLG02 power:PWR_FLAG PWR_FLAG
VBUS = J1.A9 J1.B9 D1.1 U1.1 U1.3 C1.1 #FLG01.1
GND = J1.A12 J1.B12 J1.SH R1.2 R2.2 D1.2 U1.2 C1.2 C2.2 D2.1 J2.2 #FLG02.1
CC1 = J1.A5 R1.1
CC2 = J1.B5 R2.1
+3V3 = U1.5 C2.1 R3.1 J2.1
LED_A = R3.2 D2.2
";
