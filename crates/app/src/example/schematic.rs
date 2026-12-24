//! The example's parts and nets as sheets.

use std::sync::Arc;

use ecad_model::*;

use crate::example::parts::{PARTS, Part, SHEETS};

/// How far apart pins are, and how long they are.
const PITCH: f64 = 2.54;

/// Room between the edge of the paper and what is on it.
const EDGE: f64 = 25.4;

pub(super) fn sheets(title: Title) -> Schematic {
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
