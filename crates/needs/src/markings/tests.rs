//! The markings of small circuits, each written as `name: words`.

use ecad_model::*;
use ecad_sim::{Basis, Demand, Load, Loads, Pins, Supply};

use super::{MarkingKind, markings};
use crate::circuit::sketch::board;

fn all_of(board: &Board, loads: &Loads, kind: MarkingKind) -> Vec<String> {
    let found = markings(board, &Schematic::default(), loads).all.into_iter();
    let found = found.filter(|marking| marking.kind == kind);
    found
        .map(|marking| format!("{}: {}", marking.name(board), marking.words.replace('\n', " | ")))
        .collect()
}

fn of(lines: &str, kind: MarkingKind) -> Vec<String> {
    all_of(&board(lines), &Loads::default(), kind)
}

const RELAY: &str = "
    J2 TerminalBlock:MKDS_1x03 RELAY1 | Pin_1=/K1_COM Pin_2=/K1_NO Pin_3=/K1_NC
    J1 Connector:USB_C_Receptacle TYPE-C-31-M-12 | VBUS=VBUS D+=/USB_DP GND=GND
    K1 Relay:G2RL G2RL-1 | A1=VBUS A2=Net-(D1-A) COM=/K1_COM NO=/K1_NO NC=/K1_NC
    D2 Device:LED green | K=Net-(D1-A) A=Net-(D2-A)
    R1 Device:R 1k | 1=Net-(D2-A) 2=VBUS
    SW1 Switch:SW_Push SW_Push | 1=/BOOT 2=GND";

#[test]
fn a_relay_board_says_what_its_terminals_buttons_and_lights_are() {
    assert_eq!(of(RELAY, MarkingKind::Pin), ["J2.1: COM", "J2.2: NO", "J2.3: NC"]);
    assert_eq!(
        of(RELAY, MarkingKind::Function),
        ["J2: RELAY1", "J1: USB-C", "D2: K1 ON", "SW1: BOOT"]
    );
    assert!(of(RELAY, MarkingKind::Warning).is_empty());
}

#[test]
fn a_light_is_not_for_what_else_is_on_its_ground() {
    let lines = "
        D2 Device:LED green | K=GND A=Net-(D2-A)
        R3 Device:R 1k | 1=/STATUS 2=Net-(D2-A)
        R1 Device:R 5k1 | 1=/CC1 2=GND";
    assert_eq!(of(lines, MarkingKind::Function), ["D2: STATUS"]);
}

#[test]
fn a_supply_has_its_poles_or_its_voltage() {
    for (line, pins) in [
        ("J1 Conn:Conn_ 7-12V | Pin_1=/VIN_RAW Pin_2=GND", ["J1.1: +", "J1.2: -"]),
        ("J1 Conn:Conn_ Cell | Pin_1=GND Pin_2=VBAT", ["J1.1: -", "J1.2: +"]),
        ("J1 Conn:Conn_ 3V3 | Pin_1=+3V3 Pin_2=GND", ["J1.1: +3V3", "J1.2: GND"]),
        (
            "J1 Conn:Conn_ MOTOR | Pin_1=/MOTA_1 Pin_2=/MOTA_2",
            ["J1.1: MOTA_1", "J1.2: MOTA_2"],
        ),
        (
            "J1 Conn:Conn_ BUS | Pin_1=/A/RS485_A Pin_2=/A/RS485_B",
            ["J1.1: A", "J1.2: B"],
        ),
        (
            "J1 Conn:Conn_ X | Pin_1=/~{CS} Pin_2=/RX{slash}IO3",
            ["J1.1: ~{CS}", "J1.2: RX/IO3"],
        ),
    ] {
        assert_eq!(of(line, MarkingKind::Pin), pins, "{line}");
    }
    // Nobody can say what is on a net without a name, nor on a pin that is joined to nothing.
    let line = "J1 Conn:Conn_ X | Pin_1=Net-(J1-Pin_1) Pin_2=unconnected-(J1-Pin_2-Pad2) Pin_3=SDA";
    assert_eq!(of(line, MarkingKind::Pin), ["J1.3: SDA"]);
}

#[test]
fn pins_are_named_for_what_is_behind_their_resistors_or_not_for_their_supplies_alone() {
    let connector = "J1 Conn:Conn_ X | Pin_1=+3V3 Pin_2=Net-(J1-Pin_2) Pin_3=GND";
    let resistor = "R1 Device:R 22 | 1=Net-(J1-Pin_2) 2=/TIM2_CH1";
    assert!(of(connector, MarkingKind::Pin).is_empty());
    let lines = format!("{connector}\n{resistor}");
    assert_eq!(
        of(&lines, MarkingKind::Pin),
        ["J1.1: +3V3", "J1.2: TIM2_CH1", "J1.3: GND"]
    );
}

#[test]
fn the_usual_plug_for_debugging_needs_no_pins() {
    let pins = "Pin_1=+3V3 Pin_2=/SWDIO Pin_3=GND Pin_4=/SWCLK Pin_5=GND";
    let few = format!("J1 Conn:Conn_ X | {pins}");
    assert_eq!(of(&few, MarkingKind::Pin).len(), 5);
    let usual = format!("J1 Conn:Conn_ X | {pins} Pin_6=/SWO Pin_7=GND");
    assert!(of(&usual, MarkingKind::Pin).is_empty());
}

#[test]
fn a_part_that_somebody_named_gets_no_other_name() {
    let mut board = board(
        "J1 Conn:Conn_01x02 Conn_01x02 | Pin_1=+12V Pin_2=GND
         J2 Conn:Conn_01x03 Conn_01x03 | Pin_1=/MATRIX Pin_2=/CTX Pin_3=GND",
    );
    board.layers = silkscreen();
    let named = |texts: Vec<Text>| {
        let board = Board {
            texts: texts.into(),
            ..board.clone()
        };
        let found = markings(&board, &Schematic::default(), &Loads::default());
        let functions = found.all.iter().filter(|marking| marking.kind == MarkingKind::Function);
        (functions.count(), found.unknown.len())
    };
    assert_eq!(named(vec![]), (1, 1));
    assert_eq!(
        named(vec![
            text("POWER", Point::mm(1.0, 3.0)),
            text("AUX", Point::mm(1.0, 13.0))
        ]),
        (0, 0)
    );
    assert_eq!(
        named(vec![text("+", Point::mm(1.0, 3.0)), text("AUX", Point::mm(30.0, 10.0))]),
        (1, 1)
    );
}

#[test]
fn a_connector_without_a_telling_value_is_named_for_its_nets() {
    for (line, function) in [
        (
            "J1 Conn:Conn_01x04 Conn_01x04 | Pin_1=+3V3 Pin_2=GND Pin_3=/SDA Pin_4=/SCL",
            "J1: I2C",
        ),
        (
            "J1 Conn:Conn_01x04 Conn_01x04 | Pin_1=/DBG_TX Pin_2=/DBG_RX Pin_3=GND",
            "J1: UART",
        ),
        ("J1 Conn:Conn_01x02 Conn_01x02 | Pin_1=+12V Pin_2=GND", "J1: 12V IN"),
        ("TP1 Connector:TestPoint TestPoint | 1=/VREF", "TP1: VREF"),
        ("J4 Connector:Conn_01x01 Conn_01x01 | Pin_1=/CLKOUT", "J4: CLKOUT"),
    ] {
        assert_eq!(of(line, MarkingKind::Function), [function], "{line}");
    }
    let matrix = board("J1 Conn:Conn_01x03 Conn_01x03 | Pin_1=/MATRIX Pin_2=/CTX Pin_3=GND");
    let found = markings(&matrix, &Schematic::default(), &Loads::default());
    assert_eq!(found.unknown, [0]);
}

#[test]
fn a_light_shows_a_signal_or_power() {
    for (from, to, wanted) in [
        ("/STATUS", "GND", "D1: STATUS"),
        ("+3V3", "GND", "D1: POWER"),
        ("+3V3", "/ERR", "D1: ERR"),
        ("/MCU_LED_RUN", "GND", "D1: RUN"),
    ] {
        let lines = format!(
            "D1 Device:LED red | A=Net-(D1-A) K={to}
             R1 Device:R 1k | 1={from} 2=Net-(D1-A)"
        );
        assert_eq!(of(&lines, MarkingKind::Function), [wanted]);
    }
    for net in ["/LED", "/LED2", "/LEDGK"] {
        let line = format!("D1 Device:LED red | A={net} K=GND");
        let found = of(&line, MarkingKind::Function);
        assert!(found.is_empty(), "{net} says no more than the light itself");
    }
}

/// 24 V into the first pin of J2 and a load on its second.
fn relay_loads(volts: f64, basis: Basis) -> Loads {
    let on = |net: &str| Pins {
        part: "J2".into(),
        net: net.into(),
        pads: vec![],
    };
    Loads {
        sources: ["K1_COM", "K1_NO"]
            .map(|net| Supply {
                volts,
                from: on(net),
                basis: basis.clone(),
                ..Supply::default()
            })
            .to_vec(),
        loads: vec![Load {
            draws: Demand::Amps(5.0),
            from: on("K1_NO"),
            basis,
            ..Load::default()
        }],
        parts: vec![],
    }
}

#[test]
fn a_rating_is_printed_where_somebody_gave_it() {
    let board = board(RELAY);
    let functions = |loads: &Loads| all_of(&board, loads, MarkingKind::Function)[0].clone();
    assert_eq!(
        functions(&relay_loads(24.0, Basis::default())),
        "J2: RELAY1 | 24V 5A MAX"
    );
    assert_eq!(
        functions(&relay_loads(24.0, Basis::Assumed("a guess".into()))),
        "J2: RELAY1"
    );
}

#[test]
fn a_warning_needs_more_than_60_volts_or_30_that_alternate() {
    let board = board(RELAY);
    let warnings = |volts| all_of(&board, &relay_loads(volts, Basis::default()), MarkingKind::Warning);
    assert!(warnings(60.0).is_empty());
    assert_eq!(warnings(61.0), ["J2 warning: DANGER 61V"]);
    let named = "J1 Conn:Conn_ MAINS | Pin_1=/230VAC Pin_2=/N";
    assert_eq!(of(named, MarkingKind::Warning), ["J1 warning: DANGER 230V"]);
    let bell = "J1 Conn:Conn_ BELL | Pin_1=/30VAC Pin_2=/N";
    assert!(of(bell, MarkingKind::Warning).is_empty());
    let supply = bell.replace("30VAC", "48VAC");
    assert_eq!(of(&supply, MarkingKind::Warning), ["J1 warning: DANGER 48V"]);
}

#[test]
fn what_several_lights_would_share_is_left_to_somebody() {
    let two = board(
        "D1 Device:LED red | A=+5V K=GND
         D2 Device:LED red | A=+3V3 K=GND
         D3 Device:LED red | A=/ERR K=GND",
    );
    assert_eq!(all_of(&two, &Loads::default(), MarkingKind::Function), ["D3: ERR"]);
    let found = markings(&two, &Schematic::default(), &Loads::default());
    assert_eq!(found.unknown, [0, 1]);
}

#[test]
fn what_somebody_wrote_beside_a_part_or_as_title_is_not_written_twice() {
    let mut board = board("J1 Conn:Conn_ RS-485 | Pin_1=/A Pin_2=/B");
    board.title.title = "Relay board".into();
    board.layers = silkscreen();
    let functions = |board: &Board| all_of(board, &Loads::default(), MarkingKind::Function);
    let titles = |board: &Board| all_of(board, &Loads::default(), MarkingKind::Title);
    let far = Point::mm(12.1, 0.0);
    std::sync::Arc::make_mut(&mut board.texts).extend([text("Rs485", far), text("RELAY BOARD", far)]);
    assert_eq!((functions(&board).len(), titles(&board).len()), (1, 0));
    std::sync::Arc::make_mut(&mut board.texts)[0].at = Point::mm(11.9, 0.0);
    assert!(functions(&board).is_empty());
    // Our own doesn't stand in its own way.
    std::sync::Arc::make_mut(&mut board.texts)[0].src = Some(7);
    std::sync::Arc::make_mut(&mut board.markings).insert(7, 1);
    assert_eq!(functions(&board).len(), 1);
}

fn silkscreen() -> std::sync::Arc<Vec<Layer>> {
    std::sync::Arc::new(vec![Layer {
        name: "F.SilkS".into(),
        title: None,
        kind: LayerKind::Silk,
        side: Side::Top,
    }])
}

fn text(words: &str, at: Point) -> Text {
    let style = TextStyle {
        size: (mm(1.0), mm(1.0)),
        thickness: None,
        bold: false,
        italic: false,
        mirrored: false,
        h: HAlign::Centre,
        v: VAlign::Middle,
        face: None,
    };
    Text {
        text: words.into(),
        at,
        angle: 0.0,
        style,
        room: None,
        layer: LayerId(0),
        knockout: false,
        outlines: None,
        visible: true,
        src: None,
    }
}

#[test]
fn the_title_follows_the_title_block_and_else_the_project() {
    let mut board = Board::default();
    let title = |board: &Board| all_of(board, &Loads::default(), MarkingKind::Title);
    assert!(title(&board).is_empty());
    std::sync::Arc::make_mut(&mut board.variables).insert("PROJECTNAME".into(), "relay".into());
    assert_eq!(title(&board), ["board: ${PROJECTNAME}"]);
    board.title.title = "Relay board".into();
    board.title.revision = "B".into();
    assert_eq!(title(&board), ["board: ${TITLE} | Rev ${REVISION}"]);
}

#[test]
fn a_part_that_looks_the_same_upside_down_gets_a_mark() {
    let mut board = board("D1 Device:D 1N4148 | K=A A=B\n U1 Lib:X X | 1=A 2=B 3=C 4=D\n R1 Device:R 1k | 1=A 2=B");
    let marks = |board: &Board| all_of(board, &Loads::default(), MarkingKind::Mark);
    // The drawings of the sketch stand in a row, so U1 fits both ways round.
    assert_eq!(marks(&board), ["D1 mark: K", "U1 mark: 1"]);
    board.layers = silkscreen();
    let line = Shape {
        kind: ShapeKind::Line {
            start: Point::mm(-1.0, -1.0),
            end: Point::mm(-1.0, 1.0),
        },
        width: mm(0.12),
        style: LineStyle::Solid,
        fill: Fill::None,
        layer: LayerId(0),
        net: NetId::NONE,
        src: None,
    };
    std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut board.footprints)[0])
        .shapes
        .push(line);
    assert_eq!(marks(&board), ["U1 mark: 1"]);
}
