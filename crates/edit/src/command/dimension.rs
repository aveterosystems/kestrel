//! Dimensions, which are lines and a text on the board and are changed as one.

use std::collections::BTreeSet;
use std::sync::Arc;

use ecad_model::*;

use super::add::{New, check_layer, check_width};
use super::draft::Draft;
use super::units::Units;
use super::{Error, check_angle, check_place};
use crate::item::Item;

/// Puts a dimension on the board, in place of the one `of` belongs to if there is one. Gives what is left alone
/// because it is locked.
pub(super) fn put(draft: &mut Draft, of: Option<Item>, to: &Dimension) -> Result<Vec<Item>, Error> {
    check(&draft.board, to)?;
    let units = Units::each(&draft.board, of.as_slice())?;
    if !units.locked.is_empty() {
        return Ok(units.locked.concat());
    }
    let src = match of {
        Some(item) => number(&draft.board, item).ok_or(Error::Unfit("That isn't a dimension."))?,
        None => draft.number(None),
    };
    let drawn = ecad_dimension::drawn(to, Some(src));
    let (mut shapes, mut texts) = (drawn.shapes.into_iter(), drawn.text.into_iter());
    let mut gone = Vec::new();
    // What stays selected is what keeps its place in the lists.
    for item in units.free.concat() {
        let is_kept = match item {
            Item::Shape(n) => shapes.next().map(|new| *draft.shape(n) = new).is_some(),
            Item::Text(n) => texts.next().map(|new| *draft.text(n) = new).is_some(),
            _ => true,
        };
        gone.extend((!is_kept).then_some(item));
    }
    for new in shapes.map(New::Shape).chain(texts.map(New::Text)) {
        draft.add(new);
    }
    draft.replace(gone);
    Arc::make_mut(&mut draft.board.dimensions).insert(src, to.clone());
    Ok(Vec::new())
}

/// The number of the dimension that an item is part of.
pub fn number(board: &Board, item: Item) -> Option<u32> {
    match item {
        Item::Shape(_) | Item::Text(_) if item.is_on(board) => {
            item.src(board).filter(|src| board.dimensions.contains_key(src))
        }
        _ => None,
    }
}

/// Takes over what a command did to the lines and the text of dimensions, and forgets those that are gone.
pub(super) fn follow(board: &mut Board, touched: impl Iterator<Item = Item>) {
    if board.dimensions.is_empty() {
        return;
    }
    let touched: Vec<_> = touched.filter_map(|item| Some((item, number(board, item)?))).collect();
    for (item, src) in touched {
        let Some(old) = board.dimensions.get(&src) else {
            continue;
        };
        let mut new = old.clone();
        match item {
            Item::Shape(n) => {
                let shape = &board.shapes[n as usize];
                (new.layer, new.style.line_width) = (shape.layer, shape.width);
            }
            Item::Text(n) => new.text = Some(board.texts[n as usize].clone()),
            _ => {}
        }
        if new != *old {
            Arc::make_mut(&mut board.dimensions).insert(src, new);
        }
    }
}

pub(super) fn forget_gone(board: &mut Board) {
    if board.dimensions.is_empty() {
        return;
    }
    let drawn: BTreeSet<u32> = board.shapes.iter().filter_map(|shape| shape.src).collect();
    if board.dimensions.keys().any(|src| !drawn.contains(src)) {
        Arc::make_mut(&mut board.dimensions).retain(|src, _| drawn.contains(src));
    }
}

fn check(board: &Board, to: &Dimension) -> Result<(), Error> {
    check_layer(board, to.layer)?;
    check_width(to.style.line_width)?;
    check_place(to.start)?;
    check_place(to.end)?;
    if to.start == to.end {
        return Err(Error::Unfit("A dimension needs two different points."));
    }
    if to.style.arrow <= 0 {
        return Err(Error::Unfit("The arrow length must be greater than 0."));
    }
    let Some(text) = &to.text else { return Ok(()) };
    check_angle(text.angle)?;
    check_place(text.at)?;
    match text.style.size {
        (w, h) if w <= 0 || h <= 0 => Err(Error::Unfit("The text size must be greater than 0.")),
        _ => Ok(()),
    }
}
