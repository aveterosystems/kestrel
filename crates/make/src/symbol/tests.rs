//! Parts whose symbols can be told by hand, and tables as they come out of datasheets.

use ecad_model::{Nm, PinDef, PinKind, Point, Rect, SymbolDef};

use super::{
    drawing::{self, body},
    pin::{Known, Side, by_unit},
    room::Room,
    *,
};

const STEP: Nm = 2_540_000;

fn pins(table: &str) -> Vec<Pin> {
    from_table(table).unwrap()
}

fn made(name: &str, table: &str) -> Made {
    let part = Part {
        name: name.into(),
        pins: pins(table),
        ..Part::default()
    };
    make(&part).unwrap()
}

fn pin<'a>(symbol: &'a SymbolDef, name: &str) -> &'a PinDef {
    let mut pins = symbol.units.iter().flat_map(|unit| &unit.pins);
    pins.find(|pin| &*pin.name == name)
        .unwrap_or_else(|| panic!("no pin {name}"))
}

/// The names on one side from the top or from the left.
fn side(symbol: &SymbolDef, angle: f64) -> Vec<&str> {
    let mut on: Vec<_> = symbol.units[0]
        .pins
        .iter()
        .filter(|pin| pin.visible && pin.angle == angle)
        .collect();
    on.sort_by_key(|pin| (pin.at.y, pin.at.x));
    on.iter().map(|pin| &*pin.name).collect()
}

/// Table 52 on page 46 of the BMP390 datasheet, BST-BMP390-DS002-07.
const BMP390: &str = "Pin\tName\tI/O Type\tDescription
1\tVDDIO\tSupply\tDigital interface supply
2\tSCK\tIn\tSerial clock
3\tVSS\tSupply\tGround
4\tSDI\tIn/Out\tSerial data input
5\tSDO\tIn/Out\tSerial data output
6\tCSB\tIn\tChip select
7\tINT\tOut\tInterrupt
8\tVSS\tSupply\tGround
9\tVSS\tSupply\tGround
10\tVDD\tSupply\tAnalog supply";

#[test]
fn a_sensor_is_drawn_as_the_convention_has_it() {
    let made = made("BMP390", BMP390);
    let symbol = &made.symbol;
    assert_eq!(side(symbol, 0.), ["SCK", "SDI", "CSB"]);
    assert_eq!(side(symbol, 180.), ["SDO", "INT"]);
    assert_eq!(side(symbol, 270.), ["VDDIO", "VDD"]);
    assert_eq!(side(symbol, 90.), ["VSS"]);
    assert_eq!(&*pin(symbol, "VSS").number, "[3,8,9]");
    assert_eq!(pin(symbol, "SDI").kind, PinKind::Bidirectional);
    assert!(made.notes.is_empty(), "{:?}", made.notes);
    assert_eq!(ecad_check::symbol::check(symbol), []);
    let on_grid = |pin: &PinDef| pin.at.x % STEP == 0 && pin.at.y % STEP == 0;
    assert!(symbol.units[0].pins.iter().all(on_grid));
}

#[test]
fn a_ground_goes_down_by_its_kind_too() {
    let made = made("A", "Pin\tName\tType\n1\tVDD\tPower\n2\tCOM\tGround\n3\tEP\tPower");
    assert_eq!(side(&made.symbol, 90.), ["COM", "EP"]);
}

#[test]
fn a_regulator_has_its_input_across_from_its_output() {
    let made = made("LDO", "1 VIN\n2 GND\n3 EN\n4 NC\n5 VOUT");
    assert_eq!(side(&made.symbol, 0.), ["VIN", "EN"]);
    assert_eq!(side(&made.symbol, 180.), ["VOUT"]);
    let absent = pin(&made.symbol, "NC");
    assert_eq!((absent.kind, absent.visible), (PinKind::NoConnect, false));
    // On the edge of the body, where no wire comes.
    assert_eq!(absent.at.x, body(&made.symbol.units[0]).unwrap().max.x);
}

#[test]
fn units_are_drawn_apart_and_supplies_last() {
    let table = "Number,Name,Type,Unit
1,OUT,Output,A\n2,-,Input,A\n3,+,Input,A\n7,OUT,Output,B\n6,-,Input,B\n5,+,Input,B\n8,V+,Power,\n4,V-,Power,";
    let symbol = made("LM358", table).symbol;
    assert_eq!(symbol.units.len(), 3);
    assert_eq!(symbol.units[2].pins.len(), 2);
    assert!(symbol.properties.iter().any(|p| &*p.name == LOCKED));

    let gates = made(
        "Gates",
        "Number,Name,Type,Unit\n1,A,Input,1\n2,Y,Output,1\n3,A,Input,2\n4,Y,Output,2",
    )
    .symbol;
    assert!(ecad_edit::symbol::is_interchangeable(&gates));
}

#[test]
fn buses_count_up_and_groups_stay_together() {
    let table = "Number,Name,Type,Group\n1,D10,I/O,\n2,D2,I/O,\n3,D1,I/O,\n4,WR#,Input,\n5,SDO,Output,SPI\n6,SCK,Input,SPI\n7,CS#,Input,SPI";
    let symbol = made("Bus", table).symbol;
    assert_eq!(side(&symbol, 0.), ["~{WR}", "SDO", "SCK", "~{CS}"]);
    assert_eq!(side(&symbol, 180.), ["D1", "D2", "D10"]);
    // With a gap before the group.
    assert_eq!(pin(&symbol, "SDO").at.y - pin(&symbol, "~{WR}").at.y, 2 * STEP);
}

#[test]
fn tables_are_read_as_they_come() {
    let expected = [
        ("1", "OUT", Some(PinKind::Output)),
        ("2, 3", "GND", Some(PinKind::PowerIn)),
    ];
    for table in [
        "1\tOUT\tO\n2, 3\tGND\tG",
        "| Pin | Name | Type |\n|---|---|---|\n| 1 | OUT | Output |\n| 2, 3 | GND | Ground |",
        "1;OUT;output\n2, 3;GND;supply",
        "Pin   Name   Type\n1    OUT   O\n2, 3   GND   P",
        "Name\tNo.\tI/O\tDescription\nOUT\t1\tO\tThe output, 5 V\n\t\t\tat most\nGND\t2, 3\tP\tGround",
        "\"1\"\t\"OUT\"\t\"O\"\r\n\"2, 3\"\t\"GND\"\t\"P\"\r\n",
    ] {
        let pins = pins(table);
        let found: Vec<_> = pins.iter().map(|pin| (&*pin.number, &*pin.name, pin.kind)).collect();
        assert_eq!(found, expected, "{table}");
    }
    let plain = pins("A1 VCC\nB2 GND");
    assert_eq!((&*plain[1].number, &*plain[1].name), ("B2", "GND"));
}

#[test]
fn what_is_wrong_with_a_list_is_said() {
    let error = |table: &str| {
        let pins = from_table(table)?;
        make(&Part {
            name: "X".into(),
            pins,
            ..Part::default()
        })
        .map(|_| ())
    };
    assert!(error("").unwrap_err().contains("empty"));
    assert!(error("A\tB\nC\tD").unwrap_err().contains("No column has a number"));
    assert_eq!(error("Pin\tName\n1\tA\n1\tB").unwrap_err(), "Pin 1 is there twice.");
    assert_eq!(error("1\tIN\n1\tOUT").unwrap_err(), "Pin 1 is there twice.");
    assert!(
        error("Pin\tName\n1-\tA")
            .unwrap_err()
            .contains("Couldn't read the pin number")
    );
    assert!(error("Pin\tName\n1-99999999\tA").is_err());
    let nameless = make(&Part {
        pins: pins("1 A"),
        ..Part::default()
    });
    assert_eq!(nameless.unwrap_err(), "The symbol has no name.");
    let wrong = serde_json::from_str::<Pin>(r#"{"number": 1, "name": "A", "kind": "sideways"}"#);
    assert!(wrong.unwrap_err().to_string().contains("isn't a kind of pin"));
}

#[test]
fn many_pads_of_one_supply_are_told_in_few_words() {
    let numbers = |list: &str| {
        let symbol = made("X", &format!("Pin\tName\n{list}\tGND\n99\tVCC")).symbol;
        let pins = symbol.units[0].pins.iter().filter(|pin| &*pin.name == "GND");
        pins.map(|pin| pin.number.to_string()).collect::<Vec<_>>()
    };
    assert_eq!(numbers("3"), ["3"]);
    assert_eq!(numbers("9,8,3,10"), ["[3,8,9,10]"]);
    assert_eq!(numbers("4-9"), ["[4-9]"]);
    assert_eq!(numbers("AA2 B1 A3 A1 A2"), ["[A1,A2,A3,B1,AA2]"]);
    assert_eq!(numbers("07 06 05"), ["[05,06,07]"]);
    assert_eq!(numbers("1,3,5,7,9,11,13,15,17"), ["[1,3,5,7,9,11,13,15]", "17"]);
}

#[test]
fn what_a_pin_does_is_left_open_when_nothing_says_it() {
    let made = made("X", "1 FOO\n2 GND");
    assert_eq!(pin(&made.symbol, "FOO").kind, PinKind::Unspecified);
    assert_eq!(made.notes, ["What pin 1 does isn't known: left unspecified."]);
}

#[test]
fn a_copy_gets_the_pad_under_the_body() {
    let charger = made("Charger", "1 VIN\n2 STAT\n3 GND\n4 VOUT").symbol;
    let add = |name: &str, kind| Change {
        name: "Charger_EP".into(),
        footprint: "Package_DFN_QFN:DFN-8-1EP".into(),
        add: vec![Pin {
            number: "9".into(),
            name: name.into(),
            kind,
            ..Pin::default()
        }],
        ..Change::default()
    };
    // The pad is one more ground pin.
    let joined = changed(&charger, &add("GND", None)).unwrap().symbol;
    assert_eq!(&*pin(&joined, "GND").number, "[3,9]");
    // Or a pin of its own, next to the one that is there.
    let own = changed(&charger, &add("EP", None)).unwrap().symbol;
    let (ground, pad) = (pin(&own, "GND"), pin(&own, "EP"));
    assert_eq!((pad.at.y, pad.kind, pad.angle), (ground.at.y, PinKind::Passive, 90.));
    assert_eq!((pad.at.x - ground.at.x).abs(), STEP);
    assert_eq!(ecad_check::symbol::check(&own), []);
    let field = |name: &str| {
        own.properties
            .iter()
            .find(|p| &*p.name == name)
            .map(|p| p.text.text.to_string())
    };
    assert_eq!(field("Value").as_deref(), Some("Charger_EP"));
    assert_eq!(field("Footprint").as_deref(), Some("Package_DFN_QFN:DFN-8-1EP"));
    // The pins that were there haven't changed.
    assert_eq!(pin(&own, "VIN"), pin(&charger, "VIN"));
}

#[test]
fn a_pin_more_goes_where_its_name_can_be_read() {
    let known = |name: &str| {
        let pin = Pin {
            number: "9".into(),
            name: name.into(),
            ..Pin::default()
        };
        by_unit(&[pin], &mut vec![]).unwrap().remove(0).remove(0)
    };
    // As KiCad draws a charger: PROG and STAT come close to the ground pin.
    let all = [
        ("VDD", (0, -3), 270.),
        ("VBAT", (4, -1), 180.),
        ("STAT", (4, 1), 180.),
        ("PROG", (-4, 1), 0.),
        ("VSS", (0, 3), 90.),
    ];
    let all = all.map(|(name, (x, y), angle)| drawing::pin(&known(name), Point::new(x * STEP, y * STEP), angle, STEP));
    let room = Room {
        body: Rect::around([Point::new(-3 * STEP, -2 * STEP), Point::new(3 * STEP, 2 * STEP)]),
        all: &all,
        offset: Some(508_000),
    };
    let place = |side| {
        let pad = known("EP");
        room.place(&Known { side, ..pad }, STEP).unwrap().at
    };
    assert_eq!(place(None), Point::new(-4 * STEP, 0));
    // A table that says it is a ground pin asks for the bottom, which it would have anyway.
    assert_eq!(place(Some(Side::Bottom)), Point::new(-4 * STEP, 0));
    // It stays where it was asked for.
    assert_eq!(place(Some(Side::Top)).y, -3 * STEP);
}

#[test]
fn pins_can_change_places_but_not_share_a_pad() {
    let symbol = made("X", "1 A\n2 B\n3 C").symbol;
    let change = |numbers: &[(&str, &str)]| {
        let numbers = numbers.iter().map(|(from, to)| Renumbered {
            from: (*from).into(),
            to: (*to).into(),
        });
        changed(
            &symbol,
            &Change {
                name: "Y".into(),
                numbers: numbers.collect(),
                ..Change::default()
            },
        )
    };
    let turned = change(&[("1", "2"), ("2", "1")]).unwrap().symbol;
    assert_eq!((&*pin(&turned, "A").number, &*pin(&turned, "B").number), ("2", "1"));
    assert_eq!(change(&[("1", "2")]).unwrap_err(), "Pin 2 would be there twice.");
    assert_eq!(change(&[("7", "8")]).unwrap_err(), "The symbol has no pin 7.");
}
