//! Arranging a sheet that somebody has drawn: only places change.

use std::collections::BTreeMap;
use std::sync::Arc;

use ecad_arrange::{Drawing, Join, NewPart, Request, Watch, rearrange};
use ecad_edit::schematic::History;
use ecad_model::*;
use ecad_nets::{Nets, Page, pins, touches};

use crate::{draw, in_groups, parts::*};

/// The amplifier with a note beside a part, a red wire and the parts all over the place.
fn by_hand() -> Schematic {
    let mut schematic = draw(&empty(), &in_groups()).schematic;
    let mut sheet = Sheet::clone(&schematic.sheets[0]);
    let part = sheet.symbols.iter().find(|s| &*s.id == "Device:R").unwrap();
    let mut note = sheet.texts[0].clone();
    note.text = "1 % or better".into();
    note.style.bold = false;
    note.style.size = (mm(1.27), mm(1.27));
    note.at = part.place.at + Point::mm(-3.0, 7.0);
    note.src = None;
    Arc::make_mut(&mut sheet.texts).push(note);
    Arc::make_mut(&mut sheet.wires)
        .iter_mut()
        .for_each(|wire| wire.colour = Some(RED));
    schematic.sheets = vec![Arc::new(sheet)].into();
    schematic
}

const RED: [u8; 4] = [255, 0, 0, 255];

fn again(schematic: &Schematic, only: &[&str]) -> Drawing {
    let only: Vec<Arc<str>> = only.iter().map(|name| uuid(schematic, name)).collect();
    rearrange(schematic, 0, &only, Watch::default()).unwrap()
}

fn symbol<'a>(schematic: &'a Schematic, reference: &str) -> &'a Symbol {
    let mut symbols = schematic.sheets[0].symbols.iter();
    symbols.find(|s| &*s.instances[0].reference == reference).unwrap()
}

fn uuid(schematic: &Schematic, reference: &str) -> Arc<str> {
    symbol(schematic, reference).uuid.clone()
}

/// The name of the net of each pin.
fn names(schematic: &Schematic) -> BTreeMap<String, String> {
    let nets = Nets::build(schematic);
    let page = Page::new(schematic, 0).unwrap();
    let mut names = BTreeMap::new();
    for (n, symbol) in page
        .sheet()
        .symbols
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.id.starts_with("power:"))
    {
        for (k, pin) in pins(page.sheet(), symbol, page.unit(symbol)).enumerate() {
            let net = nets.net(0, ecad_nets::Item::Pin(n as u32, k as u32));
            let name = net.map_or("", |net| nets.name(net));
            names.insert(
                format!("{}.{}", symbol.instances[0].reference, pin.number),
                name.to_owned(),
            );
        }
    }
    names
}

/// What is on the sheet, without where each thing is kept in its file.
fn drawn(schematic: &Schematic) -> String {
    let sheet = &schematic.sheets[0];
    let texts: Vec<_> = sheet.texts.iter().map(|text| (&text.text, text.at)).collect();
    format!("{:?}\n{:?}\n{:?}\n{texts:?}", sheet.symbols, sheet.wires, sheet.labels)
}

fn texts(schematic: &Schematic) -> Vec<Arc<str>> {
    let mut texts: Vec<_> = schematic.sheets[0].texts.iter().map(|t| t.text.clone()).collect();
    texts.sort();
    texts
}

#[test]
fn a_sheet_is_arranged_with_all_that_is_on_it_and_undone_in_one_step() {
    let before = by_hand();
    let drawing = again(&before, &[]);
    let after = &drawing.schematic;
    assert_eq!(names(after), names(&before));
    assert_eq!(texts(after), texts(&before));
    assert!(after.sheets[0].wires.iter().all(|wire| wire.colour == Some(RED)));
    let mut history = History::new(before.clone());
    history.apply_as_one(&drawing.outcomes, "Arrange sheet");
    assert_eq!(drawn(history.schematic()), drawn(after));
    history.undo();
    assert_eq!(drawn(history.schematic()), drawn(&before));
}

#[test]
fn a_note_goes_with_its_part() {
    let before = by_hand();
    let after = again(&before, &[]).schematic;
    let note = after.sheets[0]
        .texts
        .iter()
        .find(|t| &*t.text == "1 % or better")
        .unwrap();
    let far = ["R1", "R2"].map(|name| symbol(&after, name).place.at.distance(note.at));
    assert!(far[0].min(far[1]) < 40e6, "{far:?}");
}

#[test]
fn only_the_selected_part_moves() {
    let before = by_hand();
    let after = again(&before, &["R2"]).schematic;
    assert_eq!(names(&after), names(&before));
    for name in ["U1", "R1"] {
        assert_eq!(symbol(&after, name).place, symbol(&before, name).place, "{name}");
    }
}

#[test]
fn a_locked_part_stays() {
    let mut before = by_hand();
    let mut sheet = Sheet::clone(&before.sheets[0]);
    let place = sheet
        .symbols
        .iter()
        .position(|s| &*s.instances[0].reference == "R1")
        .unwrap();
    Arc::make_mut(&mut sheet.symbols)[place].src = Some(77);
    Arc::make_mut(&mut sheet.locked).insert(77);
    before.sheets = vec![Arc::new(sheet)].into();
    let after = again(&before, &[]).schematic;
    assert_eq!(names(&after), names(&before));
    assert_eq!(symbol(&after, "R1").place, symbol(&before, "R1").place);
    let only = [uuid(&before, "R1")];
    let refused = rearrange(&before, 0, &only, Watch::default()).unwrap_err();
    assert_eq!(refused.to_string(), "All the parts are locked. Unlock some first.");
}

#[test]
fn a_sheet_that_is_too_small_is_refused() {
    let mut before = by_hand();
    let mut sheet = Sheet::clone(&before.sheets[0]);
    sheet.title.paper = "User 70 70".into();
    // Without a frame around everything the sheet is shared as it is.
    let mut line = sheet.shapes[0].clone();
    line.kind = ShapeKind::Polygon(vec![vec![Point::ZERO, Point::mm(0.0, 5.0)]]);
    Arc::make_mut(&mut sheet.shapes).push(line);
    before.sheets = vec![Arc::new(sheet)].into();
    let refused = rearrange(&before, 0, &[], Watch::default()).unwrap_err().to_string();
    assert!(refused.starts_with("No room on this sheet."), "{refused}");
}

#[test]
fn parts_stay_between_the_lines_that_divide_the_sheet() {
    let mut before = by_hand();
    let mut sheet = Sheet::clone(&before.sheets[0]);
    let right = symbol(&before, "U1").place.at.x.max(symbol(&before, "R1").place.at.x) + mm(60.0);
    let line = SchShape {
        kind: ShapeKind::Polygon(vec![vec![Point::new(right, 0), Point::new(right, mm(210.0))]]),
        width: 0,
        style: LineStyle::Solid,
        fill: SchFill::None,
        colour: None,
        src: None,
    };
    Arc::make_mut(&mut sheet.shapes).push(line);
    before.sheets = vec![Arc::new(sheet)].into();
    let after = again(&before, &[]).schematic;
    assert_eq!(after.sheets[0].shapes[0].kind, before.sheets[0].shapes[0].kind);
    assert!(after.sheets[0].symbols.iter().all(|s| s.place.at.x < right));
}

/// Two resistors, one below the other, with a wire between them that has a name in its middle.
fn named_in_the_middle() -> Schematic {
    let request = Request {
        parts: vec![NewPart::new(resistor(), "R1"), NewPart::new(resistor(), "R2")],
        nets: vec![Join::of(Some("SENSE"), &["R1.2", "R2.1"])],
        ..Request::default()
    };
    let mut schematic = draw(&empty(), &request).schematic;
    let mut sheet = Sheet::clone(&schematic.sheets[0]);
    let step = |n: i64| n * mm(1.27);
    let at = |y: i64| Point::new(step(80), step(y));
    for (symbol, y) in Arc::make_mut(&mut sheet.symbols).iter_mut().zip([60, 100]) {
        symbol.place = Placement { at: at(y), angle: 0.0 };
        symbol.mirror = Default::default();
    }
    let ends = |sheet: &Sheet, symbol: usize| -> Vec<Point> {
        let symbol = &sheet.symbols[symbol];
        pins(sheet, symbol, 1).map(|pin| symbol.apply(pin.at)).collect()
    };
    let mut wire = by_hand().sheets[0].wires[0].clone();
    (wire.start, wire.end, wire.src) = (ends(&sheet, 0)[1], ends(&sheet, 1)[0], None);
    sheet.wires = vec![wire].into();
    let mut label = by_hand().sheets[0].labels.first().unwrap().clone();
    (label.text, label.at, label.src) = ("SENSE".into(), at(80), None);
    sheet.labels = vec![label].into();
    sheet.junctions = Vec::new().into();
    schematic.sheets = vec![Arc::new(sheet)].into();
    schematic
}

#[test]
fn no_end_of_a_wire_is_left_where_a_part_was() {
    let before = named_in_the_middle();
    assert_eq!(names(&before)["R2.1"], "/SENSE");
    let after = again(&before, &["R2"]).schematic;
    assert_eq!(names(&after), names(&before));
    let sheet = &after.sheets[0];
    let mut ends: Vec<Point> = sheet.labels.iter().map(|label| label.at).collect();
    for symbol in sheet.symbols.iter() {
        ends.extend(pins(sheet, symbol, 1).map(|pin| symbol.apply(pin.at)));
    }
    for (n, wire) in sheet.wires.iter().enumerate() {
        let others = sheet.wires.iter().enumerate().filter(|(k, _)| *k != n);
        for end in [wire.start, wire.end] {
            let mut joined = others.clone().map(|(_, other)| other);
            assert!(
                ends.contains(&end) || joined.any(|other| touches(other.start, other.end, end, 0)),
                "{end:?} {:?}",
                sheet.wires
            );
        }
    }
}

#[test]
fn a_bold_note_below_a_part_goes_with_it() {
    let mut before = named_in_the_middle();
    let mut sheet = Sheet::clone(&before.sheets[0]);
    let mut note = by_hand().sheets[0].texts[0].clone();
    assert!(note.style.bold);
    (note.text, note.src) = ("1 % or better".into(), None);
    note.at = symbol(&before, "R2").place.at + Point::mm(-3.0, 9.0);
    sheet.texts = vec![note].into();
    before.sheets = vec![Arc::new(sheet)].into();
    let after = again(&before, &[]).schematic;
    let note = after.sheets[0].texts[0].at;
    let part = symbol(&after, "R2").place.at;
    assert!(part.y < note.y && part.distance(note) < 15e6, "{part:?} {note:?}");
}

/// Memories have many supply pins, of which several stand in one place. They touch there, whatever is cut.
#[test]
fn pins_in_one_place_come_off_their_net_together() {
    let mut chip = ecad_model::SymbolDef::clone(&amplifiers());
    chip.id = "Chip:Stacked".into();
    chip.units[0].pins[1].at = chip.units[0].pins[0].at;
    let numbers = [0, 1].map(|n| format!("U1.{}", chip.units[0].pins[n].number));
    let [one, other] = numbers.each_ref().map(|name| &**name);
    let request = Request {
        parts: vec![NewPart::new(chip.into(), "U1"), NewPart::new(resistor(), "R1")],
        nets: vec![Join::of(Some("SUPPLY"), &[one, other, "R1.1"])],
        ..Request::default()
    };
    let drawn = draw(&empty(), &request);
    let mut both = vec![one.to_owned(), other.to_owned()];
    both.sort();
    let all = [vec!["R1.1".to_owned()], both.clone()].concat();
    assert_eq!(joined_to(&drawn.schematic, one), all);
    let cut = Request {
        cut: vec![ecad_arrange::Pin::read(one), ecad_arrange::Pin::read(other)],
        ..Request::default()
    };
    let off = draw(&drawn.schematic, &cut);
    assert_eq!(joined_to(&off.schematic, one), both);
    assert_eq!(joined_to(&off.schematic, "R1.1"), ["R1.1"]);
    // They go on another net in the same step as well.
    let over = Request {
        nets: vec![Join::of(Some("OTHER"), &[one, "R1.2"])],
        ..cut
    };
    let over = draw(&drawn.schematic, &over);
    assert_eq!(
        joined_to(&over.schematic, "R1.2"),
        [vec!["R1.2".to_owned()], both].concat()
    );
}
