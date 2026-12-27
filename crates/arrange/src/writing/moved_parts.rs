//! Putting a symbol that is on the sheet somewhere else, turned another way, and texts.

use ecad_edit::Axis;
use ecad_edit::schematic::{Command, FieldSetting, Pivot, Setting, SheetItem, Wires};
use ecad_model::*;
use ecad_nets::Item;

use super::Written;
use crate::Error;
use crate::circuit::Piece;
use crate::patch::Placed;
use crate::symbols::stand_in;

/// Moves a symbol, which nothing is joined to, and puts its fields in their places.
pub(super) fn put(
    written: &mut Written,
    sheet: u32,
    symbol: usize,
    piece: &Piece,
    placed: &Placed,
) -> Result<(), Error> {
    let items = vec![SheetItem {
        sheet,
        item: Item::Symbol(symbol as u32),
    }];
    let turn = placed.outline.turn;
    let to = placed.at.point() + placed.outline.offset;
    let wanted = stand_in(to, turn.angle(), turn.mirror(), 1);
    let now = written.schematic.sheets[sheet as usize].symbols[symbol].clone();
    if hand(&now) != hand(&wanted) {
        written.run(Command::Mirror {
            items: items.clone(),
            along: Axis::X,
            about: Pivot::Each,
            wires: Wires::Leave,
        })?;
    }
    for _ in 0..3 {
        let now = &written.schematic.sheets[sheet as usize].symbols[symbol];
        if directions(now) == directions(&wanted) {
            break;
        }
        written.run(Command::Turn {
            items: items.clone(),
            clockwise: false,
            about: Pivot::Each,
            wires: Wires::Leave,
        })?;
    }
    let by = to - written.schematic.sheets[sheet as usize].symbols[symbol].place.at;
    if by != Point::ZERO {
        written.run(Command::Move {
            items: items.clone(),
            by,
            wires: Wires::Leave,
        })?;
    }
    for (shown, spot) in std::iter::zip(&piece.texts, &placed.outline.fields) {
        let Some(spot) = spot else { continue };
        let look = FieldSetting::Look {
            angle: 0.0,
            style: spot.style(&shown.style),
        };
        for to in [FieldSetting::Place(spot.at + placed.at.point()), look] {
            let to = Setting::Field {
                name: shown.name.clone(),
                to,
            };
            written.run(Command::Set {
                items: items.clone(),
                to,
            })?;
        }
    }
    Ok(())
}

/// Moves a text to a place.
pub(super) fn put_text(written: &mut Written, sheet: u32, text: usize, to: Point) -> Result<(), Error> {
    let by = to - written.schematic.sheets[sheet as usize].texts[text].at;
    let items = vec![SheetItem {
        sheet,
        item: Item::Text(text as u32),
    }];
    written.run(Command::Move {
        items,
        by,
        wires: Wires::Leave,
    })
}

/// Where the two axes of a symbol run on the sheet.
fn directions(symbol: &Symbol) -> [Point; 2] {
    [Point::new(MM, 0), Point::new(0, MM)].map(|p| symbol.turn(p))
}

/// Whether it is seen as in a mirror.
fn hand(symbol: &Symbol) -> bool {
    let [x, y] = directions(symbol);
    x.x.signum() * y.y.signum() - x.y.signum() * y.x.signum() > 0
}
