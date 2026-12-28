//! Putting a frame around parts by hand, with the title and the notes that `draw_circuit` would give them.

use std::sync::Arc;

use ecad_edit::schematic::{Command, New, Outcome, SheetItem};
use ecad_model::*;
use ecad_nets::{Item, Page};

use super::found::rooms;
use super::{Panel, around, found, frame_shape, note, note_place, title_place};
use crate::Error;
use crate::drawing::unfit;
use crate::squares::Area;
use crate::writing::{Written, title};

/// The title and the notes of the block that these things stand in. `None` when they stand in none or in several.
pub fn block_of(schematic: &Schematic, items: &[SheetItem]) -> Option<(Arc<str>, Arc<str>)> {
    let page = page_of(schematic, items)?;
    let mut panels = found(&page).panels.into_iter().filter(|panel| holds_some(panel, items));
    let panel = panels.next().filter(|_| panels.next().is_none())?;
    let note = panel.note.map(|n| page.sheet().texts[n].text.clone());
    Some((panel.name, note.unwrap_or_default()))
}

/// Puts a frame around some things of a sheet, with the wires and signs that touch them. Where some of them have one
/// already it gets the new title and notes, and grows around the others. Nothing is returned when all is so already.
pub fn frame_block(schematic: &Schematic, items: &[SheetItem], name: &str, notes: &str) -> Result<Vec<Outcome>, Error> {
    let Some(page) = page_of(schematic, items) else {
        return unfit("Select the parts of the block first.");
    };
    let sheet = items[0].sheet;
    let all = found(&page).panels;
    let (own, others): (Vec<&Panel>, Vec<&Panel>) = all.iter().partition(|panel| holds_some(panel, items));
    if own.len() > 1 {
        return unfit("The selection is in two blocks. Select the parts of one.");
    }
    let own = own.first().copied();
    if others.iter().any(|panel| *panel.name == *name) {
        return unfit(format!("There's a block called “{name}” already."));
    }
    let loose: Vec<SheetItem> = items
        .iter()
        .filter(|one| own.is_none_or(|own| !is_in(own, one.item)))
        .copied()
        .collect();
    let content = match own {
        Some(own) if loose.is_empty() => own.content,
        Some(own) => own.content.union(covered(&page, &loose)),
        None => covered(&page, &loose),
    };
    let words = title(&name.into(), Point::ZERO);
    let is_as_asked = block_of(schematic, items).is_some_and(|(title, note)| *title == *name && *note == *notes);
    let notes = Some(note(notes, content.size().x)).filter(|note| !note.text.is_empty());
    let mut area = around(content, &words, notes.as_ref()).0;
    if let Some(own) = own {
        area = area.union(own.area);
        if is_as_asked && area == own.area {
            return Ok(Vec::new());
        }
    }
    if let Some(other) = others.iter().find(|panel| panel.area.meets(&area)) {
        return unfit(format!(
            "The frame would lie on that of “{}”. Move them apart first.",
            other.name
        ));
    }
    let is_own = |item: Item| own.is_some_and(|own| parts_of(own).any(|part| part == item));
    let is_cut = |(item, room): &(Item, Rect)| {
        let room = Area::under(*room);
        !is_own(*item) && room.meets(&area) && !area.holds(&room)
    };
    if rooms(&page).iter().any(is_cut) {
        return unfit("The frame would cut through something. Move that away first, or select it too.");
    }
    let mut written = Written::on(schematic);
    if let Some(own) = own {
        let items = parts_of(own).map(|item| SheetItem { sheet, item }).collect();
        written.run(Command::Delete { items })?;
    }
    let text = |text: SchText, at: Point| New::Text(SchText { at, ..text });
    let mut new = vec![New::Drawing(vec![frame_shape(area)]), text(words, title_place(area))];
    new.extend(notes.map(|note| text(note, note_place(area))));
    written.run(Command::Add { sheet, new })?;
    Ok(written.outcomes)
}

/// A frame with its title and its notes.
fn parts_of(panel: &Panel) -> impl Iterator<Item = Item> {
    let texts = [Some(panel.title), panel.note].into_iter().flatten();
    let texts = texts.map(|n| Item::Text(n as u32));
    texts.chain([Item::Shape(panel.frame as u32)])
}

fn is_in(panel: &Panel, item: Item) -> bool {
    panel.items.contains(&item) || parts_of(panel).any(|part| part == item)
}

fn holds_some(panel: &Panel, items: &[SheetItem]) -> bool {
    items.iter().any(|one| is_in(panel, one.item))
}

fn page_of<'a>(schematic: &'a Schematic, items: &[SheetItem]) -> Option<Page<'a>> {
    let sheet = items.first()?.sheet as usize;
    Page::new(schematic, schematic.instances.iter().position(|i| i.sheet == sheet)?)
}

/// What some things cover with all that touches them and only serves others: wires, labels and the signs of supplies.
fn covered(page: &Page, items: &[SheetItem]) -> Area {
    let sheet = page.sheet();
    let is_sign = |n: u32| {
        let def = sheet.symbols[n as usize].def.and_then(|def| sheet.library.get(def));
        def.is_some_and(|def| def.power)
    };
    let goes_along = |item: &Item| match item {
        Item::Symbol(n) => is_sign(*n),
        Item::Text(_) | Item::Shape(_) | Item::Sheet(_) | Item::Picture(_) | Item::Table(_) => false,
        _ => true,
    };
    let is_chosen = |item: &Item| items.iter().any(|one| one.item == *item);
    let (chosen, mut left): (Vec<_>, Vec<_>) = rooms(page).into_iter().partition(|(item, _)| is_chosen(item));
    left.retain(|(item, _)| goes_along(item));
    let mut inside: Vec<Rect> = chosen.into_iter().map(|(_, room)| room).collect();
    loop {
        let touches = |(_, room): &(Item, Rect)| inside.iter().any(|one| one.intersects(room));
        let (more, rest): (Vec<_>, Vec<_>) = left.into_iter().partition(touches);
        left = rest;
        if more.is_empty() {
            break;
        }
        inside.extend(more.into_iter().map(|(_, room)| room));
    }
    Area::under(inside.into_iter().fold(Rect::EMPTY, Rect::union))
}
