//! Lining items up and spacing them evenly, by the boxes round them, and turning each about its pivot.

use ecad_model::*;

use super::draft::Draft;
use super::units::Units;
use super::{Edge, Error, Pivot, check_place};
use crate::bounds::{around, body};
use crate::item::{Axis, Item};
use crate::motion::Motion;

fn boxes(board: &Board, units: &[Vec<Item>]) -> Vec<Rect> {
    let of = |unit: &Vec<Item>| around(unit.iter().map(|&i| body(board, i)));
    units.iter().map(of).collect()
}

/// Twice the place on a box that is lined up, since a middle may lie between two nanometres.
fn doubled(r: &Rect, to: Edge) -> i64 {
    match to {
        Edge::Left => 2 * r.min.x,
        Edge::Centre => r.min.x + r.max.x,
        Edge::Right => 2 * r.max.x,
        Edge::Top => 2 * r.min.y,
        Edge::Middle => r.min.y + r.max.y,
        Edge::Bottom => 2 * r.max.y,
    }
}

pub(super) fn align(draft: &mut Draft, units: &Units, to: Edge) -> Result<(), Error> {
    if units.free.len() + units.locked.len() < 2 {
        return Err(Error::Unfit("Select at least two items to align."));
    }
    let models = if units.locked.is_empty() {
        &units.free
    } else {
        &units.locked
    };
    let target = doubled(&around(boxes(&draft.board, models)), to);
    let axis = match to {
        Edge::Left | Edge::Centre | Edge::Right => Axis::X,
        Edge::Top | Edge::Middle | Edge::Bottom => Axis::Y,
    };
    for (unit, r) in units.free.iter().zip(boxes(&draft.board, &units.free)) {
        let by = (target - doubled(&r, to)).div_euclid(2);
        draft.carry(unit, Motion::Shift(axis.shift(by)));
    }
    Ok(())
}

pub(super) fn space(draft: &mut Draft, units: Vec<Vec<Item>>, along: Axis) -> Result<(), Error> {
    if units.len() < 3 {
        return Err(Error::Unfit("Select at least three unlocked items to space evenly."));
    }
    let boxes = boxes(&draft.board, &units);
    let mut row: Vec<_> = units.into_iter().zip(boxes).collect();
    row.sort_by_key(|(_, r)| along.of(r.min));
    let length = |r: &Rect| along.of(r.max) - along.of(r.min);
    let (first, last) = (along.of(row[0].1.min), along.of(row[row.len() - 1].1.max));
    let empty = last - first - row.iter().map(|(_, r)| length(r)).sum::<Nm>();
    let gaps = row.len() as i64 - 1;
    let mut filled = first;
    for (n, (unit, r)) in (0..).zip(&row) {
        // From the start each time, so that rounding does not add up.
        let by = filled + (empty * n).div_euclid(gaps) - along.of(r.min);
        draft.carry(unit, Motion::Shift(along.shift(by)));
        filled += length(r);
    }
    Ok(())
}

/// Moves each unit about its pivot.
pub(super) fn turn(
    draft: &mut Draft,
    units: &[Vec<Item>],
    about: Pivot,
    motion: impl Fn(Point) -> Motion,
) -> Result<(), Error> {
    if let Pivot::Point(p) = about {
        check_place(p)?;
    }
    for unit in units {
        let pivot = match about {
            Pivot::Point(p) => p,
            Pivot::Each => anchor(&draft.board, unit),
        };
        draft.carry(unit, motion(pivot));
    }
    Ok(())
}

/// The place a unit turns about when it turns about itself.
fn anchor(board: &Board, unit: &[Item]) -> Point {
    match *unit {
        [Item::Footprint(n)] => board.footprints[n as usize].place.at,
        [Item::Via(n)] => board.vias[n as usize].at,
        [Item::Text(n)] => board.texts[n as usize].at,
        [item @ Item::Property(f, _)] => {
            let place = board.footprints[f as usize].place;
            item.property(board).map_or(place.at, |t| place.apply(t.at))
        }
        _ => {
            let r = around(unit.iter().map(|&i| body(board, i)));
            Point::new((r.min.x + r.max.x) / 2, (r.min.y + r.max.y) / 2)
        }
    }
}
