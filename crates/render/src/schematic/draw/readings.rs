//! What a simulation found at each net, written once on each sheet beside one of its wires, or
//! after a label where the net has no wire there.

use ecad_model::*;
use ecad_nets::{Item, Page};

use super::labels::after;
use super::words::plain;
use crate::{
    geometry::Solid,
    schematic::painter::{Painter, Shade},
};

/// How high the letters are, and how far they stand off the wire.
const SIZE: Nm = 1_000_000;
const OFF: Nm = 400_000;

/// Writes each reading where there is room for it.
pub fn readings(p: &mut Painter, page: &Page) {
    let readings = std::mem::take(&mut p.signs.readings);
    let sheet = page.sheet();
    for (words, places) in &readings {
        for &item in places {
            if write(p, sheet, item, words) {
                break;
            }
        }
    }
    p.owner = None;
    p.signs.readings = readings;
}

/// Writes the reading beside the wire or label, if there is room there.
fn write(p: &mut Painter, sheet: &Sheet, item: Item, words: &str) -> bool {
    let (at, angle, style) = match item {
        Item::Wire(i) => {
            let Some(wire) = sheet.wires.get(i as usize) else {
                return false;
            };
            beside(wire)
        }
        Item::Label(i) => {
            let Some(label) = sheet.labels.get(i as usize) else {
                return false;
            };
            let Some(own) = p.hits.iter().find(|hit| hit.0 == item).map(|hit| hit.1.bounds()) else {
                return false;
            };
            let (at, style) = after(label, own);
            (at, label.angle, style)
        }
        _ => return false,
    };
    let Some(area) = p.area_of(words, at, angle, &style).map(|a| a.bounds()) else {
        return false;
    };
    if p.hits
        .iter()
        .any(|(other, solid)| *other != item && solid.touches(&area))
    {
        return false;
    }
    p.owner = Some(item);
    p.words(Shade::Ink as u32, words, at, angle, &style);
    p.hit(item, Solid::upright(&area));
    true
}

/// Above the middle of a level wire, or to the right of an upright one.
fn beside(wire: &Wire) -> (Point, f64, TextStyle) {
    let middle = Point::new((wire.start.x + wire.end.x) / 2, (wire.start.y + wire.end.y) / 2);
    if wire.start.y == wire.end.y {
        (
            middle - Point::new(0, OFF),
            0.0,
            plain(SIZE, HAlign::Centre, VAlign::Bottom),
        )
    } else {
        (
            middle + Point::new(OFF, 0),
            0.0,
            plain(SIZE, HAlign::Left, VAlign::Middle),
        )
    }
}
