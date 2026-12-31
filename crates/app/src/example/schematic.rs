//! The example's parts and nets as sheets.

use std::sync::Arc;

use ecad_model::*;

use crate::example::parts::{PARTS, Part, SHEETS};

/// How far apart pins are, and how long they are.
const PITCH: f64 = 2.54;

/// Room between the edge of the paper and what is on it.
const EDGE: f64 = 25.4;

pub(crate) fn sheets(title: Title) -> Schematic {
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
            border: None,
            fill: None,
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
        ..Schematic::default()
    }
}

/// Draws one sheet: the chips in rows, the small parts below them, and a label on every pin, by which they join.
fn sheet(number: usize, path: &str, title: Title) -> Sheet {
    let (mut library, mut symbols, mut labels, mut no_connects) = (vec![], vec![], vec![], vec![]);
    let (mut x, mut y, mut low) = (EDGE, EDGE, 0f64);
    let mut parts: Vec<&Part> = PARTS.iter().filter(|p| p.4 == number).collect();
    parts.sort_by_key(|p| std::cmp::Reverse(p.6.split(' ').count()));
    let mut small = false;
    for part in parts {
        let (reference, pins) = (part.0, part.6);
        let pins: Vec<(&str, &str)> = pins.split(' ').map(|p| p.split_once('=').unwrap_or((p, ""))).collect();
        let two = pins.len() == 2;
        let (cell, tall) = if two {
            (15.24, 38.1)
        } else {
            (83.82, 2. * body(pins.len()).1 + 15.24)
        };
        if x + cell > 390. || (two && !small && x > EDGE) {
            (x, y, low) = (EDGE, y + low, 0.);
        }
        small = two;
        low = low.max(tall);
        // On the grid that pins and wires share.
        let on_grid = |v: f64| (v / 1.27).round() * 1.27;
        let centre = (on_grid(x + cell / 2.), on_grid(y + tall / 2.));
        x += cell;
        let def = symbol_def(&format!("Example:{reference}"), reference, &pins);
        for (pin, &(_, net)) in def.units[0].pins.iter().zip(&pins) {
            let at = pin.at + Point::mm(centre.0, centre.1);
            if net.is_empty() {
                no_connects.push(at);
            } else {
                labels.push(label(net, at, pin.angle));
            }
        }
        symbols.push(symbol(part, centre, pins.len(), (library.len(), &def), path));
        library.push(Arc::new(def));
    }
    Sheet {
        uuid: number.to_string().into(),
        file: format!("{}.kicad_sch", SHEETS[number]).into(),
        title,
        library: library.into(),
        symbols: symbols.into(),
        labels: labels.into(),
        no_connects: no_connects.into(),
        ..Default::default()
    }
}

/// A label points away from its pin, and reads from the left or from below.
fn label(net: &str, at: Point, pin_angle: f64) -> Label {
    let (angle, align) = match pin_angle as i64 {
        0 => (0., HAlign::Right),
        180 => (0., HAlign::Left),
        270 => (90., HAlign::Left),
        _ => (90., HAlign::Right),
    };
    Label {
        kind: LabelKind::Global(PortShape::Passive),
        text: net.into(),
        at,
        angle,
        style: words(align, true),
        properties: vec![],
        src: None,
    }
}

/// A part on its sheet. Its reference and value stand beside a small part, and above a chip.
fn symbol(part: &Part, (x, y): (f64, f64), pins: usize, (def, drawn): (usize, &SymbolDef), path: &str) -> Symbol {
    let &(reference, value, footprint, about, ..) = part;
    let (w, h) = body(pins);
    let (reference_at, value_at) = if pins == 2 {
        ((x + w + 1.6, y - 1.27), (x + w + 1.6, y + 1.27))
    } else {
        ((x - w, y - h - 3.4), (x - w, y - h - 1.4))
    };
    let left = HAlign::Left;
    Symbol {
        uuid: reference.into(),
        def: Some(def),
        id: drawn.id.clone(),
        place: Placement {
            at: Point::mm(x, y),
            angle: 0.,
        },
        mirror: Mirror::None,
        unit: 1,
        body: 1,
        in_bom: true,
        on_board: true,
        in_positions: true,
        in_simulation: true,
        do_not_fit: false,
        properties: vec![
            property("Reference", reference, reference_at, left, true),
            property("Value", value, value_at, left, true),
            property("Footprint", footprint, (x, y), left, false),
            property("Description", about, (x, y), left, false),
        ],
        instances: vec![SymbolInstance {
            path: path.into(),
            reference: reference.into(),
            unit: 1,
            variants: Vec::new(),
        }],
        src: None,
    }
}

/// A box with its pins down both sides, or a small upright part when it has only two.
fn symbol_def(id: &str, reference: &str, pins: &[(&str, &str)]) -> SymbolDef {
    let two = pins.len() == 2;
    let capacitor = two && reference.starts_with('C');
    let pin_defs = pins.iter().enumerate();
    let unit = UnitDef {
        unit: 1,
        body: 1,
        shapes: outline(pins.len(), capacitor),
        texts: vec![],
        pins: pin_defs
            .map(|(i, pin)| pin_def(i, pins.len(), pin.0, reference))
            .collect(),
    };
    let letters = reference.trim_end_matches(|c: char| c.is_ascii_digit());
    SymbolDef {
        id: id.into(),
        properties: vec![property("Reference", letters, (0., 0.), HAlign::Left, false)],
        show_pin_numbers: !two,
        show_pin_names: !two,
        pin_name_offset: mm(0.508),
        in_bom: true,
        on_board: true,
        units: vec![unit],
        ..Default::default()
    }
}

/// Two plates for a capacitor, else a box.
fn outline(pins: usize, capacitor: bool) -> Vec<SchShape> {
    let shape = |kind, fill| SchShape {
        kind,
        width: 0,
        style: LineStyle::Solid,
        fill,
        colour: None,
        src: None,
    };
    if capacitor {
        let plate = |y| ShapeKind::Line {
            start: Point::mm(-2., y),
            end: Point::mm(2., y),
        };
        return [-0.6, 0.6].map(|y| shape(plate(y), SchFill::None)).into();
    }
    let (w, h) = body(pins);
    let kind = ShapeKind::Rect {
        a: Point::mm(-w, -h),
        b: Point::mm(w, h),
        radius: 0,
    };
    vec![shape(kind, SchFill::Background)]
}

/// One pin of a part that has `count`: above or below a small part, or down the left side of a chip and then the
/// right.
fn pin_def(i: usize, count: usize, name: &str, reference: &str) -> PinDef {
    let (w, h) = body(count);
    let half = count.div_ceil(2);
    let end = if reference.starts_with('C') { 0.6 } else { h };
    let y = (i % half) as f64 * PITCH - (half as f64 - 1.) * PITCH / 2.;
    let (at, angle, length) = match (count == 2, i < half) {
        (true, true) => ((0., -5.08), 270., 5.08 - end),
        (true, false) => ((0., 5.08), 90., 5.08 - end),
        (false, true) => ((-w - 5.08, y), 0., 5.08),
        (false, false) => ((w + 5.08, y), 180., 5.08),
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
}

/// Half the width and height of a symbol's body.
fn body(pins: usize) -> (f64, f64) {
    if pins == 2 {
        (1.016, 2.54)
    } else {
        (12.7, pins.div_ceil(2) as f64 * PITCH / 2. + PITCH / 2.)
    }
}

fn words(align: HAlign, small: bool) -> TextStyle {
    let size = mm(if small { 1. } else { 1.27 });
    TextStyle {
        size: (size, size),
        thickness: None,
        bold: false,
        italic: false,
        mirrored: false,
        h: align,
        v: VAlign::Middle,
        face: None,
    }
}

fn property(name: &str, text: &str, at: (f64, f64), align: HAlign, visible: bool) -> SchProperty {
    SchProperty {
        name: name.into(),
        text: SchText {
            text: text.into(),
            at: Point::mm(at.0, at.1),
            angle: 0.,
            style: words(align, false),
            visible,
            boxed: None,
            src: None,
        },
    }
}
