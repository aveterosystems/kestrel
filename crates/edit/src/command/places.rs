//! Puts parts at places of their own, all in one step.

use std::collections::HashSet;

use ecad_model::*;

use super::units::Units;
use super::{Error, check_angle, check_place};
use crate::command::draft::Draft;
use crate::groups::Groups;
use crate::item::Item;
use crate::motion::Motion;

/// Where a part goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartPlace {
    /// Its place in the board's list of parts.
    pub part: u32,
    pub place: Placement,
    pub side: Side,
}

/// Puts each part at its place, with all of a group it is in. A group goes by the first of its parts in the list, as
/// it stays as it is in itself. Gives what stayed because it is locked.
pub(super) fn put(draft: &mut Draft, places: &[PartPlace]) -> Result<Vec<Item>, Error> {
    let items: Vec<Item> = places.iter().map(|p| Item::Footprint(p.part)).collect();
    let board = draft.board.clone();
    if let Some(&item) = items.iter().find(|item| !item.is_on(&board)) {
        return Err(Error::NoItem(item));
    }
    let units = Units::to_move(&board, &Groups::on(&board).whole_around(items, None))?;
    let mut gone = HashSet::new();
    for to in places {
        check_place(to.place.at)?;
        check_angle(to.place.angle)?;
        if to.side == Side::Inner {
            return Err(Error::Unfit("Parts go on the top or the bottom."));
        }
        let item = Item::Footprint(to.part);
        let Some(unit) = units.free.iter().find(|unit| unit.contains(&item)) else {
            continue;
        };
        if !gone.insert(unit[0]) {
            continue;
        }
        send(draft, unit, to);
    }
    Ok(units.locked.concat())
}

/// Moves things so that one part among them gets to its place.
pub(super) fn send(draft: &mut Draft, unit: &[Item], to: &PartPlace) {
    let part = |draft: &Draft| draft.board.footprints[to.part as usize].clone();
    let before = part(draft);
    if before.side != to.side {
        draft.carry(unit, Motion::Over(before.place.at));
    }
    let turn = to.place.angle - part(draft).place.angle;
    if turn.rem_euclid(360.0) != 0.0 {
        let about = before.place.at;
        draft.carry(unit, Motion::Turn { about, angle: turn });
    }
    draft.carry(unit, Motion::Shift(to.place.at - before.place.at));
}
