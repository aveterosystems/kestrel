//! Texts that begin somewhere else than at their own places, as whoever moves them sees them elsewhere.

use ecad_model::*;
use ecad_nets::Item;

use super::{Command, Error};
use crate::schematic::draft::Draft;
use crate::schematic::item::SheetItem;

/// A text of a symbol that was put somewhere else for now.
struct Displaced {
    sheet: u32,
    /// What the symbol is known by, as commands may change its place in the list.
    symbol: Option<u32>,
    field: usize,
    own: Point,
    /// All of it as it was displaced.
    text: SchText,
}

pub(super) fn carry_out(draft: &mut Draft, fields: &[(SheetItem, Point)], command: &Command) -> Result<(), Error> {
    let displaced = fields
        .iter()
        .map(|&(item, by)| displace(draft, item, by))
        .collect::<Result<Vec<_>, _>>()?;
    command.carry_out(draft)?;
    // One that was left alone is not to change its place in the file.
    for left in displaced {
        let symbols = &mut draft.sheet(left.sheet)?.symbols;
        let symbol = symbols.iter_mut().find(|symbol| symbol.src == left.symbol);
        let field = symbol.and_then(|symbol| symbol.properties.get_mut(left.field));
        if let Some(field) = field.filter(|field| field.text == left.text) {
            field.text.at = left.own;
        }
    }
    Ok(())
}

fn displace(draft: &mut Draft, item: SheetItem, by: Point) -> Result<Displaced, Error> {
    let Item::Field(symbol, field) = item.item else {
        return Err(Error::NoItem(item));
    };
    let symbols = &mut draft.sheet(item.sheet)?.symbols;
    let symbol = symbols.get_mut(symbol as usize).ok_or(Error::NoItem(item))?;
    let text = symbol.properties.get_mut(field as usize).ok_or(Error::NoItem(item))?;
    let text = &mut text.text;
    let own = text.at;
    text.at = own + by;
    Ok(Displaced {
        sheet: item.sheet,
        symbol: symbol.src,
        field: field as usize,
        own,
        text: text.clone(),
    })
}
