//! The parts: one package for each kind of footprint, where each part sits, which pins each net joins, and the bill
//! of materials.

use std::collections::{BTreeMap, HashMap};

use ecad_model::{Board, Footprint, Pad, Point, Side};

use super::dictionary::Dictionary;
use super::xml::{Xml, name, number, place};
use crate::image::pad_shape;

/// Which package each part has, and what each is called, by its place in the board's list.
pub(super) struct Packages {
    names: Vec<String>,
    /// References, each once: a second part with the same one gets a number after it.
    references: Vec<String>,
}

/// The packages, written once each. A part on the bottom has its own, as the board holds it turned over already.
///
/// shortcut: a package on the bottom is drawn as it lies there rather than as the top one mirrored, write
/// OtherSideView once an assembler's program asks for it.
pub(super) fn packages(board: &Board, xml: &mut Xml, dictionary: &mut Dictionary) -> Packages {
    let mut seen: HashMap<(String, Side, Vec<&str>), String> = HashMap::new();
    let mut taken: HashMap<String, usize> = HashMap::new();
    let mut names = vec![];
    for part in board.footprints.iter() {
        let pins = part.pads.iter().map(|p| &*p.number).collect();
        let kind = part.library.rsplit(':').next().unwrap_or_default();
        let key = (kind.to_owned(), part.side, pins);
        if let Some(known) = seen.get(&key) {
            names.push(known.clone());
            continue;
        }
        let count = taken.entry(kind.to_owned()).or_default();
        *count += 1;
        let package = name(&format!("{kind}_{count}"));
        package_of(part, &package, xml, dictionary);
        seen.insert(key, package.clone());
        names.push(package);
    }
    Packages {
        names,
        references: references(board),
    }
}

/// Where each part is, and what it is.
pub(super) fn components(board: &Board, packages: &Packages, origin: Point, xml: &mut Xml) {
    let (top, bottom) = outer_layers(board);
    for (i, part) in board.footprints.iter().enumerate() {
        let is_through = part.pads.iter().any(|p| p.drill.is_some());
        let layer = if part.side == Side::Bottom { &bottom } else { &top };
        xml.open(
            "Component",
            &[
                ("refDes", packages.references[i].clone()),
                ("packageRef", packages.names[i].clone()),
                ("part", part_name(part)),
                ("layerRef", layer.clone()),
                ("mountType", if is_through { "THMT" } else { "SMT" }.to_owned()),
            ],
        );
        xml.empty("Xform", &[("rotation", number(part.place.angle.rem_euclid(360.0)))]);
        xml.empty("Location", &place(part.place.at, origin));
        xml.close();
    }
}

/// The pins each net joins.
pub(super) fn nets(board: &Board, packages: &Packages, xml: &mut Xml) {
    let mut pins: BTreeMap<&str, Vec<(usize, &Pad)>> = BTreeMap::new();
    for (i, part) in board.footprints.iter().enumerate() {
        for pad in part.pads.iter().filter(|p| !p.number.is_empty()) {
            if let Some(net) = board.nets.get(pad.net.0 as usize).filter(|n| !n.name.is_empty()) {
                pins.entry(&net.name).or_default().push((i, pad));
            }
        }
    }
    for (net, joined) in pins {
        xml.open("LogicalNet", &[("name", name(net))]);
        for (part, pad) in joined {
            let reference = packages.references[part].clone();
            xml.empty(
                "PinRef",
                &[("componentRef", reference), ("pin", pad.number.to_string())],
            );
        }
        xml.close();
    }
}

/// The bill of materials: parts of the same kind and value on one line. Every part is on it, as the nets name them
/// by what the bill calls them; those that are not bought say so.
pub(super) fn bill(board: &Board, step: &str, packages: &Packages, xml: &mut Xml) {
    let (top, bottom) = outer_layers(board);
    let mut lines: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, part) in board.footprints.iter().enumerate() {
        lines.entry(part_name(part)).or_default().push(i);
    }
    if lines.is_empty() {
        return;
    }
    xml.open("Bom", &[("name", format!("{step}_BOM"))]);
    xml.open(
        "BomHeader",
        &[("assembly", step.to_owned()), ("revision", "1".to_owned())],
    );
    xml.empty("StepRef", &[("name", step.to_owned())]);
    xml.close();
    for (line, parts) in lines {
        let first = &board.footprints[parts[0]];
        xml.open(
            "BomItem",
            &[
                ("OEMDesignNumberRef", line),
                ("quantity", parts.len().to_string()),
                ("pinCount", first.pads.len().to_string()),
                ("category", "ELECTRICAL".to_owned()),
            ],
        );
        for &i in &parts {
            let part = &board.footprints[i];
            let layer = if part.side == Side::Bottom { &bottom } else { &top };
            xml.empty(
                "RefDes",
                &[
                    ("name", packages.references[i].clone()),
                    ("packageRef", packages.names[i].clone()),
                    ("populate", is_bought(part).to_string()),
                    ("layerRef", layer.clone()),
                ],
            );
        }
        xml.open("Characteristics", &[("category", "ELECTRICAL".to_owned())]);
        xml.empty(
            "Textual",
            &[
                ("definitionSource", "KICAD".to_owned()),
                ("textualCharacteristicName", "Value".to_owned()),
                ("textualCharacteristicValue", first.value().to_owned()),
            ],
        );
        xml.close();
        xml.close();
    }
    xml.close();
}

fn is_bought(part: &Footprint) -> bool {
    !(part.flags.do_not_fit || part.flags.not_in_bom || part.flags.board_only)
}

fn package_of(part: &Footprint, package: &str, xml: &mut Xml, dictionary: &mut Dictionary) {
    let attributes = [
        ("name", package.to_owned()),
        ("type", "OTHER".to_owned()),
        ("pinOneOrientation", "OTHER".to_owned()),
    ];
    xml.open("Package", &attributes);
    outline(part, xml, dictionary);
    for pad in part.pads.iter().filter(|p| !p.number.is_empty()) {
        // The package is drawn as the part stands before it is turned.
        let upright = Pad {
            angle: pad.angle - part.place.angle,
            ..pad.clone()
        };
        let Some(shape) = pad_shape(&upright, (0, 0)) else {
            continue;
        };
        let kind = if pad.drill.is_some() { "THRU" } else { "SURFACE" };
        xml.open("Pin", &[("number", name(&pad.number)), ("type", kind.to_owned())]);
        let at = pad.at + pad.offset.rotated(upright.angle);
        xml.empty("Location", &place(at, Point::ZERO));
        xml.empty("StandardPrimitiveRef", &[("id", dictionary.shape(&shape))]);
        xml.close();
    }
    xml.close();
}

/// The box around the pads, as the package's outline.
fn outline(part: &Footprint, xml: &mut Xml, dictionary: &mut Dictionary) {
    let points = part.pads.iter().flat_map(|p| {
        let (w, h) = (p.size.0.max(p.size.1) / 2, p.size.0.max(p.size.1) / 2);
        [p.at - Point::new(w, h), p.at + Point::new(w, h)]
    });
    let bounds = ecad_model::Rect::around(points.collect::<Vec<_>>());
    let (min, max) = if bounds.is_empty() {
        (Point::ZERO, Point::ZERO)
    } else {
        (bounds.min, bounds.max)
    };
    let ring = [min, Point::new(max.x, min.y), max, Point::new(min.x, max.y)];
    xml.open("Outline", &[]);
    super::dictionary::polygon(xml, "Polygon", &ring, Point::ZERO);
    xml.empty("LineDescRef", &[("id", dictionary.line(0))]);
    xml.close();
}

/// The names of the outer copper layers.
fn outer_layers(board: &Board) -> (String, String) {
    let copper: Vec<_> = board.copper().collect();
    let layer =
        |i: Option<&ecad_model::LayerId>| i.map_or("F.Cu".to_owned(), |l| name(&board.layers[l.0 as usize].name));
    (layer(copper.first()), layer(copper.last()))
}

fn references(board: &Board) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    let unique = |part: &std::sync::Arc<Footprint>| {
        let reference = name(part.reference());
        let count = seen.entry(reference.clone()).or_default();
        *count += 1;
        if *count == 1 {
            reference
        } else {
            format!("{reference}_{count}")
        }
    };
    board.footprints.iter().map(unique).collect()
}

/// What the part is: the kind of footprint and its value.
fn part_name(part: &Footprint) -> String {
    let kind = part.library.rsplit(':').next().unwrap_or_default();
    format!("{kind}_{}", part.value())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::{FootprintFlags, Placement, Property, Side};

    use super::*;

    fn part(reference: &str) -> Arc<Footprint> {
        let property = |name: &str, value: &str| Property {
            name: name.into(),
            value: value.into(),
            text: None,
        };
        Arc::new(Footprint {
            library: "Resistor_SMD:R_0603".into(),
            uuid: "".into(),
            place: Placement::default(),
            side: Side::Top,
            locked: false,
            properties: vec![property("Reference", reference), property("Value", "10k")],
            description: None,
            path: None,
            flags: FootprintFlags::default(),
            pads: vec![],
            shapes: vec![],
            texts: vec![],
            zones: vec![],
            models: vec![],
            net_ties: vec![],
            clearance: None,
            pad_join: None,
            template: None,
            src: None,
        })
    }

    #[test]
    fn a_part_is_named_by_its_footprint_and_value() {
        assert_eq!(part_name(&part("R1")), "R_0603_10k");
    }

    #[test]
    fn a_reference_used_twice_gets_a_number() {
        let board = Board {
            footprints: vec![part("R1"), part("R1"), part("R2"), part("R1")].into(),
            ..Board::default()
        };
        assert_eq!(references(&board), ["R1", "R1_2", "R2", "R1_3"]);
    }
}
