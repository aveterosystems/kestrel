//! The boxes of sheets on the first one: what they say, their colours, and putting them in their places.

use ecad_edit::schematic::{Command, Setting, SheetItem, Wires as Along};
use ecad_model::*;
use ecad_nets::Item;

use super::kinds::Colours;
use crate::Error;
use crate::squares::Cell;
use crate::writing::Written;

/// What the box of a use of a sheet says now, without the breaks of its lines. Nothing for a sheet further down.
pub fn said_of_sheet(schematic: &Schematic, instance: usize) -> String {
    let top = &schematic.sheets[schematic.instances[0].sheet];
    let Some(child) = box_of_sheet(schematic, instance) else {
        return String::new();
    };
    let texts = texts_in(top, child).map(|n| &*top.texts[n].text);
    texts.collect::<Vec<_>>().join(" ").replace('\n', " ")
}

/// The colour inside the box of a use of a sheet, if it isn't the usual one.
pub(super) fn colour_of_sheet(schematic: &Schematic, instance: usize) -> Option<[u8; 4]> {
    let top = &schematic.sheets[schematic.instances[0].sheet];
    top.children[box_of_sheet(schematic, instance)?].fill
}

/// The place of the box of a use of a sheet in the list of the first one.
fn box_of_sheet(schematic: &Schematic, instance: usize) -> Option<usize> {
    let top = &schematic.sheets[schematic.instances[0].sheet];
    let path = &schematic.instances[instance].path;
    let is_it = |child: &ChildSheet| format!("{}/{}", schematic.instances[0].path, child.uuid) == **path;
    top.children.iter().position(is_it)
}

/// The texts that stand in a box.
pub(super) fn texts_in(top: &Sheet, child: usize) -> impl Iterator<Item = usize> {
    let child = &top.children[child];
    let room = Rect::around([child.at, child.at + Point::new(child.size.0, child.size.1)]);
    let texts = top.texts.iter().enumerate();
    texts.filter(move |(_, text)| room.contains(text.at)).map(|(n, _)| n)
}

/// Puts the box of a sheet at a place, in a size.
pub(super) fn put(written: &mut Written, sheet: u32, child: usize, at: Cell, size: Cell) -> Result<(), Error> {
    let items = vec![SheetItem {
        sheet,
        item: Item::Sheet(child as u32),
    }];
    let now = &written.schematic.sheets[sheet as usize].children[child];
    let by = at.point() - now.at;
    let (wide, high) = (size.point().x, size.point().y);
    let is_sized = now.size == (wide, high);
    if by != Point::ZERO {
        written.run(Command::Move {
            items: items.clone(),
            by,
            wires: Along::Leave,
        })?;
    }
    if !is_sized {
        written.run(Command::Set {
            items,
            to: Setting::Size(wide, high),
        })?;
    }
    Ok(())
}

/// Gives the box of a sheet its colours.
pub(super) fn paint(written: &mut Written, sheet: u32, child: usize, colours: Colours) -> Result<(), Error> {
    if Colours::of(&written.schematic.sheets[sheet as usize].children[child]) == colours {
        return Ok(());
    }
    let item = Item::Sheet(child as u32);
    let set = |to| Command::Set {
        items: vec![SheetItem { sheet, item }],
        to,
    };
    colours.settings().into_iter().try_for_each(|to| written.run(set(to)))
}
