//! Wavy lines under the things that something is wrong with, as under a wrong word, so that it shows which pin or label
//! it is.

use std::f64::consts::PI;

use ecad_model::*;
use ecad_nets::Item;

use crate::{
    flat::{marks::line, palette::Palette, prims::Ink, seen::Seen},
    mesh::local,
    schematic::{SheetFault, SheetScene, SheetView},
};

/// How far a line is from a pin or wire, from a label, and from anything else.
const FROM_PIN: Nm = 700_000;
const FROM_LABEL: Nm = 300_000;
const FROM_REST: Nm = 900_000;
/// Half the line beside a long wire, or under something that has no size.
const SHORT: Nm = 1_200_000;
/// Pixels from the middle of a wave to its top, and from where it goes through the middle to where it does again.
const HIGH: f64 = 1.5;
const LONG: f64 = 3.2;
const WIDE: f32 = 1.5;
/// How many straight pieces that is.
const PIECES: usize = 4;

/// The lines of all faults in view.
pub(super) fn waves(scene: &SheetScene, view: &SheetView, seen: &Seen, out: &mut Vec<Ink>) {
    let pixel = f64::from(view.pixel_ratio) / view.camera.scale;
    for fault in view.faults.iter() {
        let Some((from, to)) = under(scene, fault) else {
            continue;
        };
        let area = Rect::around([from, to]);
        if !seen.sees(local(area.min, scene.origin), local(area.max, scene.origin), 0.0) {
            continue;
        }
        let colour = match fault.is_error {
            true => Palette::Flag,
            false => Palette::WarningFlag,
        };
        for two in wave(from, to, pixel).windows(2) {
            line(two[0], two[1], scene.origin, colour, WIDE * view.pixel_ratio, 0.0, out);
        }
    }
}

/// Where the line of a fault runs: under what is level, and to the right of what is upright.
fn under(scene: &SheetScene, fault: &SheetFault) -> Option<(Point, Point)> {
    let first = scene.hits_of(fault.item).first()?.1.bounds();
    let size = first.max - first.min;
    let is_upright = size.y > size.x;
    Some(match fault.item {
        Item::Wire(_) | Item::BusEntry(_) | Item::Junction(_) | Item::NoConnect(_) => {
            let near = |at: Nm, min: Nm, max: Nm| match max - min > 2 * SHORT {
                true => at.clamp(min + SHORT, max - SHORT),
                false => min.midpoint(max),
            };
            let at = Point::new(
                near(fault.at.x, first.min.x, first.max.x),
                near(fault.at.y, first.min.y, first.max.y),
            );
            beside(at, at, is_upright, FROM_PIN)
        }
        Item::Pin(..) => beside(first.min, first.max, is_upright, FROM_PIN),
        Item::Label(_) | Item::SheetPin(..) | Item::Field(..) => beside(first.min, first.max, is_upright, FROM_LABEL),
        _ => beside(first.min, first.max, false, FROM_REST),
    })
}

/// A line along the lower or the right side of a box, which is `off` away from it and never too short to see.
fn beside(min: Point, max: Point, is_upright: bool, off: Nm) -> (Point, Point) {
    let stretched = |from: Nm, to: Nm| match to - from < 2 * SHORT {
        true => (from.midpoint(to) - SHORT, from.midpoint(to) + SHORT),
        false => (from, to),
    };
    if is_upright {
        let (from, to) = stretched(min.y, max.y);
        return (Point::new(max.x + off, from), Point::new(max.x + off, to));
    }
    let (from, to) = stretched(min.x, max.x);
    (Point::new(from, max.y + off), Point::new(to, max.y + off))
}

/// A wave from one place to another. `pixel` is the size of one on the sheet.
fn wave(from: Point, to: Point, pixel: f64) -> Vec<Point> {
    let long = from.distance(to);
    let halves = (long / (LONG * pixel)).round().max(2.0);
    let (x, y) = ((to.x - from.x) as f64 / long, (to.y - from.y) as f64 / long);
    let count = halves as usize * PIECES;
    let at = |i: usize| {
        let along = long * i as f64 / count as f64;
        let across = HIGH * pixel * (i as f64 / PIECES as f64 * PI).sin();
        let by = |on: f64, off: f64| (on * along + off * across).round() as Nm;
        from + Point::new(by(x, -y), by(y, x))
    };
    (0..=count).map(at).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waves_keep_their_size_on_screen_and_end_where_they_should() {
        let (from, to) = (Point::mm(10.0, 5.0), Point::mm(20.0, 5.0));
        for pixel in [50_000.0, 200_000.0] {
            let wave = wave(from, to, pixel);
            assert_eq!((wave[0], wave[wave.len() - 1]), (from, to));
            let high = wave.iter().map(|at| (at.y - from.y).abs()).max().unwrap();
            assert_eq!(high, (HIGH * pixel) as Nm);
            assert_eq!((wave.len() - 1) / PIECES, (10e6 / (LONG * pixel)).round() as usize);
        }
    }

    #[test]
    fn a_line_is_under_what_is_level_and_beside_what_is_upright() {
        let (min, max) = (Point::mm(1.0, 2.0), Point::mm(9.0, 3.0));
        assert_eq!(beside(min, max, false, MM), (Point::mm(1.0, 4.0), Point::mm(9.0, 4.0)));
        // As long as the shortest there is, around the middle.
        assert_eq!(beside(min, max, true, MM), (Point::mm(10.0, 1.3), Point::mm(10.0, 3.7)));
    }
}
