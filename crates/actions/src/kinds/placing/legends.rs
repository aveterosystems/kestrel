//! Room beside a connector for what is on its pins, each text at its own pin. Without it, small parts stand there, and the
//! silkscreen can only list the pins somewhere else.

use ecad_model::{Board, Footprint, HAlign, Nm, Schematic, TextStyle, VAlign};
use ecad_needs::{Marking, MarkingAbout, MarkingKind, markings};
use ecad_place::{Need, Wish};

use super::facing::{box_of_pads, facing};
use crate::{kinds::place_names::HEIGHT, loads::loads_of};

/// From the connector to its texts, and from them to the next part.
const GAP: Nm = 250_000;
/// Two texts one after the other are at least this far apart, or they read as one word.
const APART: Nm = 400_000;

/// The strip along the inner side of each connector whose pins stand along the edge of the board.
pub(super) fn room(board: &Board, schematic: &Schematic) -> Vec<Wish> {
    let pins = markings(board, schematic, &loads_of(board)).all;
    let pins: Vec<Marking> = pins.into_iter().filter(|m| m.kind == MarkingKind::Pin).collect();
    let connectors = pins.chunk_by(|a, b| a.part() == b.part());
    let wish = |pins: &[Marking]| {
        let part = pins.first()?.part()?;
        let footprint = &board.footprints[part];
        let faces = facing(board, footprint).angle + 180.0;
        Some(Wish {
            need: Need::Free {
                part: part as u32,
                faces,
                depth: GAP + depth(footprint, faces, pins)?,
            },
            weight: 1.0,
        })
    };
    connectors.filter_map(wish).collect()
}

/// How far the texts reach from the connector. They run along the row where they fit between the pins, and else away
/// from it. `None` where the row itself runs away from the edge.
fn depth(part: &Footprint, faces: f64, pins: &[Marking]) -> Option<Nm> {
    let is_level = (faces.rem_euclid(180.0) - 90.0).abs() < 45.0;
    let pads = box_of_pads(part);
    let size = pads.max - pads.min;
    if is_level != (size.x >= size.y) {
        return None;
    }
    let place = |pin: &Marking| {
        let MarkingAbout::Pin(_, number) = &pin.about else {
            return None;
        };
        let pad = part.pads.iter().find(|pad| pad.number == *number)?;
        Some(if is_level { pad.at.x } else { pad.at.y })
    };
    let mut places: Vec<Nm> = pins.iter().filter_map(place).collect();
    places.sort_unstable();
    let pitch = places
        .windows(2)
        .map(|two| two[1] - two[0])
        .filter(|step| *step > 0)
        .min();
    let style = TextStyle {
        size: (HEIGHT, HEIGHT),
        thickness: None,
        bold: false,
        italic: false,
        mirrored: false,
        h: HAlign::Centre,
        v: VAlign::Middle,
        face: None,
    };
    let width = |pin: &Marking| ecad_text::width(&pin.words, &style).ceil() as Nm;
    let longest = pins.iter().map(width).max()?;
    let fits = pitch.is_none_or(|pitch| longest + APART <= pitch);
    Some(if fits { HEIGHT } else { longest })
}
