//! Taking a stretch out of a wire.

use std::collections::BTreeSet;

use ecad_model::*;

use super::index::Wiring;
use super::tidy::clean;
use crate::schematic::contacts::is_on;
use crate::schematic::work::Work;

/// The stretch of a wire around a place that is so long, its ends on the grid where it can. At the end of the wire it is the last
/// stretch, and of a shorter wire all of it. A slanted wire has few places on the grid, so there it goes by steps
/// along the wire.
pub fn stretch_around(ends: (Point, Point), at: Point, length: Nm, grid: Nm) -> (Point, Point) {
    let (start, end) = ends;
    let (way, whole) = (end - start, start.distance(end));
    if whole <= length as f64 {
        return ends;
    }
    let (first, step) = steps(start, way, whole, grid);
    let length = (length as f64 / step).round().max(1.) * step;
    let off = at - start;
    let along = (off.x as f64 * way.x as f64 + off.y as f64 * way.y as f64) / whole;
    let from = first + ((along - length / 2. - first) / step).round() * step;
    let from = from.min(whole - length).max(0.);
    let place = |far: f64| {
        let part = (far / whole).min(1.);
        start + Point::new((way.x as f64 * part).round() as Nm, (way.y as f64 * part).round() as Nm)
    };
    (place(from), place(from + length))
}

/// How far along a wire its first place on the grid is, and how far it is from there to the next.
fn steps(start: Point, way: Point, whole: f64, grid: Nm) -> (f64, f64) {
    let off_grid = |from: Nm, way: Nm| {
        if way < 0 {
            from.rem_euclid(grid)
        } else {
            (-from).rem_euclid(grid)
        }
    };
    match (way.x, way.y) {
        (x, 0) => return (off_grid(start.x, x) as f64, grid as f64),
        (0, y) => return (off_grid(start.y, y) as f64, grid as f64),
        _ => {}
    }
    let (mut count, mut rest) = ((way.x / grid).abs(), (way.y / grid).abs());
    while rest != 0 {
        (count, rest) = (rest, count % rest);
    }
    let is_on_grid = [start.x, start.y, way.x, way.y].iter().all(|v| v % grid == 0);
    if is_on_grid && count as f64 * 2. * grid as f64 >= whole {
        (0., whole / count as f64)
    } else {
        (0., whole / (whole / grid as f64).round().max(1.))
    }
}

/// Takes the stretch between two places out of a wire. Dots that nothing needs then go too. False when the places are
/// not on the wire.
pub(in crate::schematic) fn take_stretch_out(work: &mut Work, n: usize, from: Point, to: Point) -> bool {
    let mut wiring = Wiring::on(work);
    let wire = wiring.wire(n);
    let is_there = [from, to].into_iter().all(|at| is_on(wire.start, wire.end, at));
    if from == to || !is_there {
        return false;
    }
    let mut places: BTreeSet<Point> = wiring.contacts.along(from, to).into_iter().collect();
    places.extend([from, to]);
    wiring.take_stretch(n, from, to);
    wiring.finish();
    clean(work, places);
    true
}
