//! What is on each layer, from the same marks the Gerber files are drawn with, and the holes of each pass of the drill.

use ecad_model::{Arc3, Board, LayerId, Nm, Point};

use super::dictionary::{Dictionary, polygon};
use super::stackup::drill_layer;
use super::xml::{Xml, mm, name, number, place};
use crate::drill::{Hole, MadeFor, Pass, PassKind};
use crate::image::{Aperture, Ink, Mark, marks};
use crate::options::Options;
use crate::progress::Progress;

/// The features of a layer. Nothing when it is empty.
pub(super) fn layer(board: &Board, id: LayerId, options: &Options, dictionary: &mut Dictionary) -> Option<String> {
    let (marks, _) = marks(board, id, options);
    let layer = board.layers.get(id.0 as usize)?;
    if marks.is_empty() {
        return None;
    }
    let mut xml = Xml::default();
    xml.open("LayerFeature", &[("layerRef", name(&layer.name))]);
    // Marks that follow each other with the same net and polarity share a set.
    for group in marks.chunk_by(|a, b| a.owner.net == b.owner.net && a.clear == b.clear) {
        let first = &group[0];
        let mut attributes = vec![];
        // Gerber calls copper of no net N/C, and the file leaves it without one.
        if let Some(net) = first.owner.net.filter(|n| !n.is_empty() && *n != "N/C") {
            attributes.push(("net", name(net)));
        }
        if first.clear {
            attributes.push(("polarity", "NEGATIVE".to_owned()));
        }
        xml.open("Set", &attributes);
        for mark in group {
            feature(&mut xml, mark, options.origin, dictionary);
        }
        xml.close();
    }
    xml.close();
    Some(xml.out)
}

/// The holes of one pass of the drill. Nothing when it has none.
pub(super) fn holes(pass: &Pass, options: &Options, progress: &Progress) -> Option<String> {
    if pass.tools.is_empty() || progress.is_stopped() {
        return None;
    }
    let mut xml = Xml::default();
    xml.open("LayerFeature", &[("layerRef", drill_layer(pass))]);
    xml.open("Set", &[]);
    let mut count = 0;
    for tool in &pass.tools {
        let plating = match (pass.kind, tool.made_for) {
            (PassKind::Unplated | PassKind::Back, _) => "NONPLATED",
            (_, MadeFor::Via) => "VIA",
            _ => "PLATED",
        };
        for hole in &tool.holes {
            count += 1;
            let middle = Point::new((hole.start.x + hole.end.x) / 2, (hole.start.y + hole.end.y) / 2);
            let tolerances = [("plusTol", "0".to_owned()), ("minusTol", "0".to_owned())];
            if hole.is_slot() {
                slot(&mut xml, count, plating, (hole, tool.width), middle, options.origin);
                continue;
            }
            let mut attributes = vec![
                ("name", format!("H{count}")),
                ("diameter", mm(tool.width)),
                ("platingStatus", plating.to_owned()),
            ];
            attributes.extend(tolerances);
            attributes.extend(place(middle, options.origin));
            xml.empty("Hole", &attributes);
        }
    }
    xml.close();
    xml.close();
    Some(xml.out)
}

/// A slot, as an oval as long as the slot with its round ends.
fn slot(xml: &mut Xml, count: usize, plating: &str, (hole, width): (&Hole, Nm), middle: Point, origin: Point) {
    let attributes = [
        ("name", format!("SLOT{count}")),
        (
            "platingStatus",
            if plating == "NONPLATED" { plating } else { "PLATED" }.to_owned(),
        ),
        ("plusTol", "0".to_owned()),
        ("minusTol", "0".to_owned()),
    ];
    xml.open("SlotCavity", &attributes);
    xml.empty("Location", &place(middle, origin));
    // The file's y goes up.
    let (dx, dy) = ((hole.end.x - hole.start.x) as f64, (hole.start.y - hole.end.y) as f64);
    let angle = dy.atan2(dx).to_degrees().rem_euclid(360.0);
    if angle != 0.0 {
        xml.empty("Xform", &[("rotation", number(angle))]);
    }
    let length = hole.start.distance(hole.end).round() as Nm + width;
    xml.empty("Oval", &[("width", mm(length)), ("height", mm(width))]);
    xml.close();
}

fn feature(xml: &mut Xml, mark: &Mark, origin: Point, dictionary: &mut Dictionary) {
    match &mark.ink {
        Ink::Flash { aperture, at } if is_one_area(aperture) => {
            let id = dictionary.shape(aperture);
            let tag = if mark.owner.part.is_some() { "Pad" } else { "Features" };
            xml.open(tag, &[]);
            xml.empty("Location", &place(*at, origin));
            xml.empty("StandardPrimitiveRef", &[("id", id)]);
            if let (Some(part), Some(pin)) = (mark.owner.part, mark.owner.pin) {
                xml.empty(
                    "PinRef",
                    &[("componentRef", name(part)), ("pin", pin.number.to_owned())],
                );
            }
            xml.close();
        }
        Ink::Flash { aperture, at } => {
            for area in aperture.outline() {
                let moved: Vec<Vec<Point>> = area.iter().map(|r| r.iter().map(|p| *p + *at).collect()).collect();
                contour(xml, &moved, origin);
            }
        }
        Ink::Line { start, end, width } => line(xml, [*start, *end], *width, origin, dictionary),
        Ink::Arc { arc, width } => arc_feature(xml, arc, *width, origin, dictionary),
        Ink::Region(rings) => contour(xml, rings, origin),
    }
}

fn arc_feature(xml: &mut Xml, arc: &Arc3, width: Nm, origin: Point, dictionary: &mut Dictionary) {
    let Some(sweep) = arc.sweep() else {
        return line(xml, [arc.start, arc.end], width, origin, dictionary);
    };
    let centre = Point::new(sweep.cx.round() as i64, sweep.cy.round() as i64);
    let mut attributes = ends(&[arc.start, arc.end, centre], origin);
    // Clockwise on screen, where y goes down, is clockwise on the board as well.
    attributes.push(("clockwise", (sweep.by > 0.0).to_string()));
    xml.open("Features", &[]);
    xml.open("Arc", &attributes);
    xml.empty("LineDescRef", &[("id", dictionary.line(width))]);
    xml.close();
    xml.close();
}

fn line(xml: &mut Xml, [start, end]: [Point; 2], width: Nm, origin: Point, dictionary: &mut Dictionary) {
    xml.open("Features", &[]);
    xml.open("Line", &ends(&[start, end], origin));
    xml.empty("LineDescRef", &[("id", dictionary.line(width))]);
    xml.close();
    xml.close();
}

/// The start, end and maybe centre of a line or arc as attributes.
fn ends(points: &[Point], origin: Point) -> Vec<(&'static str, String)> {
    let names = [("startX", "startY"), ("endX", "endY"), ("centerX", "centerY")];
    let pairs = points.iter().zip(names).flat_map(|(point, (x_name, y_name))| {
        let [(_, x), (_, y)] = place(*point, origin);
        [(x_name, x), (y_name, y)]
    });
    pairs.collect()
}

fn contour(xml: &mut Xml, rings: &[Vec<Point>], origin: Point) {
    let Some(outer) = rings.first().filter(|r| r.len() > 2) else {
        return;
    };
    xml.open("Features", &[]);
    xml.open("Contour", &[]);
    polygon(xml, "Polygon", outer, origin);
    for hole in rings[1..].iter().filter(|r| r.len() > 2) {
        polygon(xml, "Cutout", hole, origin);
    }
    xml.close();
    xml.close();
}

/// Whether a pad's shape is a single area, which the dictionary can hold.
fn is_one_area(aperture: &Aperture) -> bool {
    match aperture {
        Aperture::Hull(_) => true,
        Aperture::Areas(areas) => areas.len() == 1,
    }
}

#[cfg(test)]
mod tests {
    use ecad_model::{BackDrill, Board, CopperUse, Layer, LayerKind, MM, Machining, Side, Via};

    use super::*;

    #[test]
    fn a_back_drill_is_a_wider_hole_without_plating() {
        let copper = |name: &str, side| Layer {
            name: name.into(),
            title: None,
            kind: LayerKind::Copper(CopperUse::Signal),
            side,
        };
        let layers = vec![
            copper("F.Cu", Side::Top),
            copper("In1.Cu", Side::Inner),
            copper("B.Cu", Side::Bottom),
        ];
        let back = BackDrill {
            width: MM,
            span: (LayerId(2), LayerId(1)),
        };
        let machining = Machining {
            back_drills: [None, Some(back)],
            ..Machining::default()
        };
        let via = Via {
            drill: MM / 2,
            span: (LayerId(0), LayerId(2)),
            machining: Some(machining.into()),
            ..Via::default()
        };
        let board = Board {
            layers: layers.into(),
            vias: vec![via].into(),
            ..Board::default()
        };
        let options = Options::new(
            "board",
            crate::Program {
                vendor: String::new(),
                name: String::new(),
                version: String::new(),
            },
        );
        let passes = crate::drill::passes(&board);
        let made: Vec<String> = passes
            .iter()
            .filter_map(|p| holes(p, &options, &Progress::default()))
            .collect();
        let [through, back] = &made[..] else {
            panic!("{made:?}");
        };
        assert!(through.contains(r#"diameter="0.5" platingStatus="VIA""#), "{through}");
        assert!(back.contains(r#"layerRef="Drill_Backdrill-L3-L2""#), "{back}");
        assert!(back.contains(r#"diameter="1" platingStatus="NONPLATED""#), "{back}");
    }
}
