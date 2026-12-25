//! New corners for areas and drawings: what changes shape, and what goes and comes with it.

use ecad_model::*;

use super::add::{self, check_outline, check_shape};
use super::draft::Draft;
use super::{Error, New};
use crate::item::Item;

/// Gives areas and drawings other outlines, then removes and adds what goes with that, such as a line that is split in
/// two. Locked items are left alone and returned.
pub(super) fn reshape(
    draft: &mut Draft,
    change: &[(Item, ShapeKind)],
    remove: &[Item],
    add: &[New],
) -> Result<Vec<Item>, Error> {
    let board = draft.board.clone();
    let locked: Vec<Item> = change
        .iter()
        .map(|(item, _)| *item)
        .chain(remove.iter().copied())
        .filter(|item| item.is_on(&board) && item.is_locked(&board))
        .collect();
    if !locked.is_empty() {
        return Ok(locked);
    }
    for (item, kind) in change {
        if !item.is_on(&board) {
            return Err(Error::NoItem(*item));
        }
        reshape_one(draft, *item, kind)?;
    }
    if let Some(gone) = remove.iter().find(|item| !item.is_on(&board)) {
        return Err(Error::NoItem(*gone));
    }
    draft.remove(remove.to_vec());
    add::add(draft, add)?;
    Ok(vec![])
}

fn reshape_one(draft: &mut Draft, item: Item, kind: &ShapeKind) -> Result<(), Error> {
    match (item, kind) {
        (Item::Zone(n), ShapeKind::Polygon(rings)) => {
            check_outline(rings)?;
            draft.zone(n).outline = rings.clone();
        }
        (Item::Shape(n), _) => {
            let shape = Shape {
                kind: kind.clone(),
                ..draft.board.shapes[n as usize].clone()
            };
            check_shape(&shape)?;
            draft.shape(n).kind = kind.clone();
        }
        _ => return Err(Error::Unfit("Only areas and drawings have corners to change.")),
    }
    Ok(())
}
