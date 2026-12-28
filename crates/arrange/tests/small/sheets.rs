//! Nets that go on on another sheet.

use ecad_arrange::add_sheet;
use ecad_nets::{Item, Nets, Page, pins};

use super::*;

/// A chip whose pins say what their nets are called.
fn chip() -> std::sync::Arc<ecad_model::SymbolDef> {
    let mut chip = ecad_model::SymbolDef::clone(&amplifiers());
    chip.id = "Chip:Memory".into();
    chip.units[0].pins[0].name = "SDA".into();
    chip.units[0].pins[1].name = "SCL".into();
    chip.into()
}

fn with_second_sheet(schematic: &Schematic) -> Schematic {
    add_sheet(schematic, "Second", "second.kicad_sch").unwrap().1
}

pub fn everywhere(name: &str, pins: &[&str]) -> Join {
    Join {
        everywhere: true,
        ..Join::of(Some(name), pins)
    }
}

/// A chip and a resistor beside it, joined by a wire under a name that the pin of the chip says already.
fn bus(sheet: u32, chip_name: &str, resistor_name: &str, nets: Vec<Join>) -> Request {
    Request {
        sheet,
        parts: vec![NewPart::new(chip(), chip_name), NewPart::new(resistor(), resistor_name)],
        nets,
        power: vec![supply("GND", true), supply("+1V1", false)],
        ..Request::default()
    }
}

/// The pins on the net of one, on all sheets.
pub fn all_joined_to(schematic: &Schematic, wanted: &str) -> Vec<String> {
    let nets = Nets::build(schematic);
    let name = |(instance, item): &(u32, Item)| {
        let Item::Pin(n, k) = *item else { return None };
        let page = Page::new(schematic, *instance as usize)?;
        let symbol = &page.sheet().symbols[n as usize];
        let pin = pins(page.sheet(), symbol, page.unit(symbol)).nth(k as usize)?;
        Some(format!("{}.{}", page.reference(symbol), pin.number)).filter(|name| !name.starts_with('#'))
    };
    let mut sets = nets.all().map(|net| {
        let mut set: Vec<String> = nets.items(net).iter().filter_map(name).collect();
        set.sort();
        set
    });
    sets.find(|set| set.iter().any(|pin| pin == wanted)).unwrap_or_default()
}

/// The label is what joins it, however well a pin says the name.
#[test]
fn a_name_for_all_sheets_is_never_left_off() {
    let first = draw(
        &empty(),
        &bus(0, "U1", "R1", vec![everywhere("I2C_SDA", &["U1.3", "R1.1"])]),
    );
    assert!(first.unnamed.is_empty(), "{:?}", first.unnamed);
    let both = with_second_sheet(&first.schematic);
    let second = draw(
        &both,
        &bus(1, "U2", "R2", vec![everywhere("I2C_SDA", &["U2.3", "R2.1"])]),
    );
    assert!(second.unnamed.is_empty(), "{:?}", second.unnamed);
    let joined = all_joined_to(&second.schematic, "U1.3");
    assert_eq!(joined, ["R1.1", "R2.1", "U1.3", "U2.3"]);
}

/// The same for one that got a wire first and its name later.
#[test]
fn a_net_goes_on_on_another_sheet_later() {
    let wired = draw(
        &empty(),
        &bus(0, "U1", "R1", vec![Join::of(Some("SDA"), &["U1.3", "R1.1"])]),
    );
    assert_eq!(wired.unnamed.len(), 1);
    let later = Request {
        nets: vec![everywhere("SDA", &["U1.3"])],
        ..Request::default()
    };
    let named = draw(&wired.schematic, &later);
    assert!(named.unnamed.is_empty());
    let both = with_second_sheet(&named.schematic);
    let second = draw(&both, &bus(1, "U2", "R2", vec![everywhere("SDA", &["U2.3", "R2.1"])]));
    assert_eq!(
        all_joined_to(&second.schematic, "U1.3"),
        ["R1.1", "R2.1", "U1.3", "U2.3"]
    );
}

/// Pins that stand on a sheet already join a net that only another sheet has, whether by a label or by a supply.
#[test]
fn parts_that_are_there_join_a_net_of_another_sheet() {
    for (name, is_everywhere) in [("I2C_SCL", true), ("+1V1", false)] {
        let net = |pins: &[&str]| Join {
            everywhere: is_everywhere,
            ..Join::of(Some(name), pins)
        };
        let first = draw(&empty(), &bus(0, "U1", "R1", vec![net(&["U1.2", "R1.1"])]));
        let both = with_second_sheet(&first.schematic);
        let apart = draw(&both, &bus(1, "U2", "R2", vec![]));
        let join = |pins: &[&str]| Request {
            sheet: 1,
            nets: vec![net(pins)],
            power: vec![supply("GND", true), supply("+1V1", false)],
            ..Request::default()
        };
        let one = draw(&apart.schematic, &join(&["U2.2"]));
        assert_eq!(
            all_joined_to(&one.schematic, "U1.2"),
            ["R1.1", "U1.2", "U2.2"],
            "{name}"
        );
        let two = draw(&apart.schematic, &join(&["U2.2", "R2.1"]));
        assert_eq!(
            all_joined_to(&two.schematic, "U1.2"),
            ["R1.1", "R2.1", "U1.2", "U2.2"],
            "{name}"
        );
        // Those that a wire joins on this sheet go along.
        let wired = Request {
            sheet: 1,
            nets: vec![Join::of(None, &["U2.2", "R2.1"])],
            ..Request::default()
        };
        let wired = draw(&apart.schematic, &wired);
        let named = draw(&wired.schematic, &join(&["U2.2"]));
        assert_eq!(
            all_joined_to(&named.schematic, "U1.2"),
            ["R1.1", "R2.1", "U1.2", "U2.2"],
            "{name}"
        );
        // They come off again, and what is left stays joined.
        let off = Request {
            sheet: 1,
            cut: vec![ecad_arrange::Pin::read("U2.2")],
            ..Request::default()
        };
        let off = draw(&two.schematic, &off);
        assert_eq!(
            all_joined_to(&off.schematic, "U1.2"),
            ["R1.1", "R2.1", "U1.2"],
            "{name}"
        );
        let gone = Request {
            sheet: 1,
            cut: vec![ecad_arrange::Pin::read("U2.2"), ecad_arrange::Pin::read("R2.1")],
            ..Request::default()
        };
        let gone = draw(&two.schematic, &gone);
        assert_eq!(all_joined_to(&gone.schematic, "U1.2"), ["R1.1", "U1.2"], "{name}");
    }
}

/// A pin comes off its net and goes on one of another sheet in the same step, by itself or with a new part.
#[test]
fn a_pin_moves_to_a_net_of_another_sheet_in_one_step() {
    let first = draw(
        &empty(),
        &bus(0, "U1", "R1", vec![everywhere("FAULT", &["U1.2", "R1.1"])]),
    );
    let both = with_second_sheet(&first.schematic);
    let local = vec![Join::of(Some("LOCAL"), &["U2.2", "R2.1"])];
    let apart = draw(&both, &bus(1, "U2", "R2", local));
    let moved = Request {
        sheet: 1,
        cut: vec![ecad_arrange::Pin::read("U2.2")],
        nets: vec![everywhere("FAULT", &["U2.2"])],
        ..Request::default()
    };
    let alone = draw(&apart.schematic, &moved);
    assert_eq!(all_joined_to(&alone.schematic, "U1.2"), ["R1.1", "U1.2", "U2.2"]);
    assert_eq!(all_joined_to(&alone.schematic, "R2.1"), ["R2.1"]);
    let with_part = Request {
        parts: vec![NewPart::new(resistor(), "R3")],
        nets: vec![
            everywhere("FAULT", &["U2.2", "R3.1"]),
            Join::of(Some("+1V1"), &["R3.2"]),
        ],
        power: vec![supply("GND", true), supply("+1V1", false)],
        ..moved
    };
    let with_part = draw(&apart.schematic, &with_part);
    assert_eq!(
        all_joined_to(&with_part.schematic, "U1.2"),
        ["R1.1", "R3.1", "U1.2", "U2.2"]
    );
    // A name that no other sheet has yet holds for the next one that says it.
    let new = Request {
        sheet: 1,
        nets: vec![everywhere("SOURCE", &["U2.3"])],
        ..Request::default()
    };
    let new = draw(&apart.schematic, &new);
    let back = Request {
        nets: vec![everywhere("SOURCE", &["U1.3"])],
        ..Request::default()
    };
    let back = draw(&new.schematic, &back);
    assert_eq!(all_joined_to(&back.schematic, "U2.3"), ["U1.3", "U2.3"]);
}
