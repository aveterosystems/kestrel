//! What a command works on: something on one of the sheets.

use std::collections::{BTreeMap, HashSet};

use ecad_model::Schematic;
use ecad_nets::Item;

use super::command::Error;
use super::work::Work;

/// Something on a sheet, for one version of the schematic only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SheetItem {
    /// A place in [`Schematic::sheets`]. All uses of a sheet are the same sheet.
    pub sheet: u32,
    pub item: Item,
}

/// The chosen items of one sheet, by the numbers that say where they are from.
#[derive(Clone, Debug, Default)]
pub(super) struct Picked {
    pub whole: HashSet<u32>,
    /// Fields whose symbol, and pins whose sheet, is not chosen itself, with their places in its list.
    pub fields: Vec<(u32, usize)>,
    pub pins: Vec<(u32, usize)>,
}

impl Picked {
    pub fn has(&self, src: Option<u32>) -> bool {
        src.is_some_and(|src| self.whole.contains(&src))
    }

    pub fn of(work: &Work, items: &[SheetItem]) -> Result<Self, Error> {
        let mut picked = Self::default();
        for &item in items {
            let gone = Error::NoItem(item);
            match item.item {
                Item::Field(s, n) => {
                    let symbol = work.symbols.get(s as usize).ok_or(gone.clone())?;
                    symbol.properties.get(n as usize).ok_or(gone.clone())?;
                    picked.fields.push((symbol.src.ok_or(gone)?, n as usize));
                }
                Item::SheetPin(c, n) => {
                    let child = work.children.get(c as usize).ok_or(gone.clone())?;
                    child.pins.get(n as usize).ok_or(gone.clone())?;
                    picked.pins.push((child.src.ok_or(gone)?, n as usize));
                }
                whole => {
                    picked.whole.insert(work.src(whole).ok_or(gone)?);
                }
            }
        }
        // What is part of something chosen goes with it anyway.
        picked.fields.retain(|(symbol, _)| !picked.whole.contains(symbol));
        picked.pins.retain(|(child, _)| !picked.whole.contains(child));
        for list in [&mut picked.fields, &mut picked.pins] {
            list.sort();
            list.dedup();
        }
        Ok(picked)
    }
}

/// The items of each sheet, in the order of the sheets.
pub(super) fn by_sheet(schematic: &Schematic, items: &[SheetItem]) -> Result<BTreeMap<u32, Vec<SheetItem>>, Error> {
    let mut sheets: BTreeMap<u32, Vec<SheetItem>> = BTreeMap::new();
    for &item in items {
        if item.sheet as usize >= schematic.sheets.len() {
            return Err(Error::NoItem(item));
        }
        sheets.entry(item.sheet).or_default().push(item);
    }
    Ok(sheets)
}
