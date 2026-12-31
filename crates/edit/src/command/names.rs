//! Puts the names of parts, which are the texts of their references, at places of their own, all in one step.

use ecad_model::*;

use super::draft::Draft;
use super::lettering::check_size;
use super::units::Units;
use super::{Error, check_angle, check_place};
use crate::item::Item;
use crate::motion::Motion;

/// Where the name of a part goes, while the part stays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NamePlace {
    /// Its place in the board's list of parts.
    pub part: u32,
    /// Where its text is on the board, which is not always its middle.
    pub at: Point,
    /// As it is read on the board, in degrees, anticlockwise.
    pub angle: f64,
    /// The height of its letters and the thickness of their strokes, or none to keep both.
    pub letters: Option<(Nm, Nm)>,
}

/// The text of the reference of a part, if it has a place on the board.
pub fn name_of_part(board: &Board, part: u32) -> Option<Item> {
    let properties = &board.footprints.get(part as usize)?.properties;
    let place = properties.iter().position(|p| &*p.name == "Reference")?;
    properties[place]
        .text
        .as_ref()
        .map(|_| Item::Property(part, place as u32))
}

/// Puts each name at its place. Gives those that stayed because they are locked themselves.
pub(super) fn put(draft: &mut Draft, places: &[NamePlace]) -> Result<Vec<Item>, Error> {
    let mut found = Vec::new();
    for to in places {
        check_place(to.at)?;
        check_angle(to.angle)?;
        if let Some((height, _)) = to.letters {
            check_size(height)?;
        }
        let item = name_of_part(&draft.board, to.part).ok_or(Error::NoItem(Item::Footprint(to.part)))?;
        found.push((item, to));
    }
    let items: Vec<Item> = found.iter().map(|(item, _)| *item).collect();
    let locked = Units::each(&draft.board, &items)?.locked.concat();
    for (item, to) in found.into_iter().filter(|(item, _)| !locked.contains(item)) {
        put_one(draft, item, to);
    }
    Ok(locked)
}

/// Hides names or shows them again. They stay where they are.
pub(super) fn set_visible(draft: &mut Draft, parts: &[u32], visible: bool) -> Result<(), Error> {
    for &part in parts {
        let Some(Item::Property(_, property)) = name_of_part(&draft.board, part) else {
            return Err(Error::NoItem(Item::Footprint(part)));
        };
        if let Some(text) = &mut draft.part(part).properties[property as usize].text {
            text.visible = visible;
        }
    }
    Ok(())
}

fn put_one(draft: &mut Draft, item: Item, to: &NamePlace) {
    let text = |draft: &Draft| {
        let place = draft.board.footprints[to.part as usize].place;
        item.property(&draft.board).map(|t| (place.apply(t.at), t.angle))
    };
    let Some((about, angle)) = text(draft) else { return };
    if angle != to.angle {
        let angle = to.angle - angle;
        draft.carry(&[item], Motion::Turn { about, angle });
    }
    if about != to.at {
        draft.carry(&[item], Motion::Shift(to.at - about));
    }
    let (Item::Property(_, property), Some((height, thickness))) = (item, to.letters) else {
        return;
    };
    let property = &mut draft.part(to.part).properties[property as usize];
    if let Some(text) = &mut property.text {
        // Narrow letters stay narrow.
        let (width, old) = text.style.size;
        let width = (width as f64 * height as f64 / old.max(1) as f64).round() as Nm;
        text.style.size = (width, height);
        text.style.thickness = Some(thickness);
        // Outlines the file worked out for the letters no longer hold, and KiCad works them out again.
        text.outlines = None;
    }
}
