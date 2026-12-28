//! Parts made up for the tests, so that they run without KiCad, and a schematic to put them on.

use std::sync::Arc;

use ecad_arrange::{Drawing, Join, NewPart, Pin, Request};
use ecad_model::*;
use ecad_nets::{Item, Nets, Page, pins};

const STEP: Nm = 1_270_000;

fn text(value: &str, at: Point) -> SchText {
    SchText {
        text: value.into(),
        at,
        angle: 0.0,
        style: TextStyle {
            size: (STEP, STEP),
            thickness: None,
            bold: false,
            italic: false,
            mirrored: false,
            h: HAlign::Centre,
            v: VAlign::Middle,
            face: None,
        },
        visible: true,
        boxed: None,
        src: None,
    }
}

/// A box with pins on its edge: number, name, place in steps of the grid, and the way from there to the box.
struct Pinned(&'static str, &'static str, Nm, Nm, f64, PinKind);

fn unit(unit: u32, half: (Nm, Nm), pins: &[Pinned]) -> UnitDef {
    let corner = Point::new(half.0 * STEP, half.1 * STEP);
    let body = SchShape {
        kind: ShapeKind::Rect {
            a: Point::ZERO - corner,
            b: corner,
            radius: 0,
        },
        width: 0,
        style: LineStyle::Solid,
        colour: None,
        fill: SchFill::None,
        src: None,
    };
    let pin = |p: &Pinned| PinDef {
        kind: p.5,
        shape: PinShape::Line,
        at: Point::new(p.2 * STEP, p.3 * STEP),
        angle: p.4,
        length: STEP,
        name: p.1.into(),
        number: p.0.into(),
        name_size: STEP,
        number_size: STEP,
        visible: true,
    };
    UnitDef {
        unit,
        body: 1,
        shapes: vec![body],
        pins: pins.iter().map(pin).collect(),
        ..UnitDef::default()
    }
}

fn def(id: &str, letters: &str, units: Vec<UnitDef>) -> Arc<SymbolDef> {
    let field = |name: &str, value: &str| SchProperty {
        name: name.into(),
        text: text(value, Point::ZERO),
    };
    Arc::new(SymbolDef {
        id: id.into(),
        in_bom: true,
        on_board: true,
        power: letters == "#PWR",
        properties: vec![
            field("Reference", letters),
            field("Value", id.rsplit(':').next().unwrap()),
        ],
        units,
        written: Some(Written {
            text: format!("(symbol \"{id}\")").into(),
            version: 20251024,
        }),
        ..SymbolDef::default()
    })
}

pub fn resistor() -> Arc<SymbolDef> {
    two_ended("Device:R", "R")
}

pub fn capacitor() -> Arc<SymbolDef> {
    two_ended("Device:C", "C")
}

fn two_ended(id: &str, letters: &str) -> Arc<SymbolDef> {
    let pins = [
        Pinned("1", "~", 0, -3, 270.0, PinKind::Passive),
        Pinned("2", "~", 0, 3, 90.0, PinKind::Passive),
    ];
    def(id, letters, vec![unit(1, (1, 2), &pins)])
}

/// Two amplifiers and a unit with their supply.
pub fn amplifiers() -> Arc<SymbolDef> {
    let amplifier = |n: u32, [plus, minus, out]: [&'static str; 3]| {
        let pins = [
            Pinned(plus, "+", -5, -2, 0.0, PinKind::Input),
            Pinned(minus, "-", -5, 2, 0.0, PinKind::Input),
            Pinned(out, "~", 5, 0, 180.0, PinKind::Output),
        ];
        unit(n, (4, 4), &pins)
    };
    let supply = [
        Pinned("8", "V+", 0, -5, 270.0, PinKind::PowerIn),
        Pinned("4", "V-", 0, 5, 90.0, PinKind::PowerIn),
    ];
    let units = vec![
        amplifier(1, ["3", "2", "1"]),
        amplifier(2, ["5", "6", "7"]),
        unit(3, (1, 4), &supply),
    ];
    def("Amplifier:Two", "U", units)
}

/// Drawn like those of a careless library: the pin says nothing of where the symbol reaches, the number shows, and both
/// texts lie on the pin.
pub fn supply(name: &str, is_ground: bool) -> Arc<SymbolDef> {
    sign(name, is_ground, PinKind::PowerIn)
}

/// Says that a net has a supply, and doesn't name it. Its text stands clear of its pin.
pub fn power_flag() -> Arc<SymbolDef> {
    let mut flag = SymbolDef::clone(&sign("PWR_FLAG", false, PinKind::PowerOut));
    flag.units[0].pins[0].angle = 90.0;
    flag.properties.iter_mut().for_each(|field| field.text.at.y -= 3 * STEP);
    Arc::new(flag)
}

fn sign(name: &str, is_ground: bool, kind: PinKind) -> Arc<SymbolDef> {
    let mut pins = unit(1, (1, 1), &[Pinned("1", "~", 0, 0, 0.0, kind)]);
    pins.pins[0].length = 0;
    let beyond = Point::new(0, if is_ground { STEP } else { -STEP });
    pins.shapes[0].kind.each_point(|p| *p = *p + beyond);
    def(&format!("power:{name}"), "#PWR", vec![pins])
}

/// An amplifier that makes ten times as much of its input, with its other half at rest.
pub fn amplifier() -> Request {
    let part = |reference: &str| NewPart::new(resistor(), reference);
    Request {
        parts: vec![NewPart::new(amplifiers(), "U1"), part("R1"), part("R2")],
        nets: vec![
            Join::of(Some("IN"), &["U1.3"]),
            Join::of(Some("OUT"), &["U1.1", "R1.1"]),
            Join::of(None, &["U1.2", "R1.2", "R2.1"]),
            Join::of(None, &["U1.6", "U1.7"]),
            Join::of(Some("VCC"), &["U1.8"]),
            Join::of(Some("GND"), &["U1.4", "R2.2", "U1.5"]),
        ],
        power: vec![supply("GND", true), supply("VCC", false)],
        ..Request::default()
    }
}

/// A schematic with one empty sheet.
pub fn empty() -> Schematic {
    let mut sheet = Sheet {
        uuid: "top".into(),
        file: "top.kicad_sch".into(),
        ..Sheet::default()
    };
    sheet.title.paper = "A4".into();
    Schematic {
        sheets: vec![Arc::new(sheet)].into(),
        instances: vec![SheetInstance {
            sheet: 0,
            parent: None,
            name: "top".into(),
            path: "/top".into(),
            page: "1".into(),
        }]
        .into(),
        ..Schematic::default()
    }
}

/// The pins that are joined to one, in order.
pub fn joined_to(schematic: &Schematic, wanted: &str) -> Vec<String> {
    let nets = Nets::build(schematic);
    let page = Page::new(schematic, 0).unwrap();
    let name = |item: Item| {
        let Item::Pin(n, k) = item else { return None };
        let symbol = &page.sheet().symbols[n as usize];
        let pin = pins(page.sheet(), symbol, page.unit(symbol)).nth(k as usize)?;
        Some(format!("{}.{}", page.reference(symbol), pin.number)).filter(|name| !name.starts_with('#'))
    };
    let sets = nets.all().map(|net| {
        let mut set: Vec<String> = nets
            .items(net)
            .iter()
            .filter(|item| item.0 == 0)
            .filter_map(|item| name(item.1))
            .collect();
        set.sort();
        set
    });
    sets.into_iter()
        .find(|set| set.iter().any(|pin| pin == wanted))
        .unwrap_or_default()
}

/// How it looks, without the uuids, which are new each time.
pub fn look(drawing: &Drawing) -> String {
    let sheet = &drawing.schematic.sheets[0];
    let symbols = sheet
        .symbols
        .iter()
        .map(|s| format!("{} {:?} {:?}", s.id, s.place, s.mirror));
    let wires = sheet.wires.iter().map(|w| format!("{:?} {:?}", w.start, w.end));
    let labels = sheet
        .labels
        .iter()
        .map(|l| format!("{} {:?} {}", l.text, l.at, l.angle));
    symbols.chain(wires).chain(labels).collect::<Vec<_>>().join("\n")
}

pub fn cut(part: &str, pins: &[&str]) -> Request {
    Request {
        again: vec![part.into()],
        cut: pins.iter().map(|pin| Pin::read(pin)).collect(),
        power: vec![supply("GND", true), supply("VCC", false)],
        ..Request::default()
    }
}
