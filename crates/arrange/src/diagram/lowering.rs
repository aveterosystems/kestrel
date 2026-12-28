//! Taking the parts off the first sheet, so that it's free for the diagram: everything that stands there goes to a sheet
//! of its own below it, at the same places, and stays joined as it is.

use std::sync::Arc;

use ecad_edit::schematic::{Clipboard, Command, NewSheet, References, SheetItem, SheetSource, new_sheet_file};
use ecad_edit::{PageSetting, TitleLine};
use ecad_model::*;
use ecad_nets::{Item, Page, Paper};

use super::{drawing, proof};
use crate::Error;
use crate::drawing::unfit;
use crate::panels::found;
use crate::writing::Written;

/// Moves what is on the first sheet to a new one with this name. The sheets that stand there stay.
pub(super) fn lower(written: &mut Written, name: &str) -> Result<(), Error> {
    let before = written.schematic.clone();
    check(&before, name)?;
    let top = before.instances[0].sheet as u32;
    let items = to_move(&before);
    let clipboard = Clipboard::copy(&before, 0, &items)?;
    written.run(Command::AddSheet(Box::new(NewSheet {
        on: top,
        at: Point::new(254 * MM / 10, 254 * MM / 10),
        size: drawing::cover_size(),
        name: name.into(),
        source: SheetSource::New(new_sheet_file(&before, name, |_| false)),
    })))?;
    let sheet = written.schematic.sheets.len() as u32 - 1;
    let title = &before.sheets[top as usize].title;
    let lines = [
        PageSetting::Paper(Paper::read(&title.paper)),
        PageSetting::Line(TitleLine::Title, title.title.clone()),
        PageSetting::Line(TitleLine::Revision, title.revision.clone()),
        PageSetting::Line(TitleLine::Date, title.date.clone()),
        PageSetting::Line(TitleLine::Company, title.company.clone()),
    ];
    for to in lines {
        written.run(Command::Page {
            sheets: vec![sheet],
            to,
        })?;
    }
    written.run(Command::Paste {
        clipboard: Arc::new(clipboard),
        sheet,
        by: Point::ZERO,
        references: References::Keep,
    })?;
    written.run(Command::Delete { items })?;
    if proof::joined(&before) != proof::joined(&written.schematic) {
        return unfit("The parts of the first sheet can't go to another one without a change to what they join.");
    }
    Ok(())
}

/// Says why the parts can't go elsewhere by themselves.
fn check(schematic: &Schematic, name: &str) -> Result<(), Error> {
    let top = &schematic.sheets[schematic.instances[0].sheet];
    if top.children.iter().any(|child| !child.pins.is_empty()) {
        return unfit("Parts on the first sheet are wired to the pins of other sheets. Move them by hand first.");
    }
    if top.children.iter().any(|child| child.name.eq_ignore_ascii_case(name)) {
        return unfit(format!(
            "There's a sheet {name} already. Take another name for the parts of the first one."
        ));
    }
    let mut instances = top.symbols.iter().flat_map(|symbol| &symbol.instances);
    if instances.any(|one| !one.variants.is_empty()) {
        return unfit("Parts on the first sheet differ in design variants. Move them to a sheet of their own by hand.");
    }
    if references(schematic).iter().any(|reference| reference.ends_with('?')) {
        return unfit("Parts on the first sheet have no numbers yet. Number them first.");
    }
    Ok(())
}

fn references(schematic: &Schematic) -> Vec<String> {
    let page = Page::new(schematic, 0);
    let all = page
        .iter()
        .flat_map(|page| page.sheet().symbols.iter().map(|symbol| page.reference(symbol)));
    all.filter(|name| !name.starts_with('#')).map(str::to_owned).collect()
}

/// Everything on the first sheet but the boxes of other sheets and the frame around those.
fn to_move(schematic: &Schematic) -> Vec<SheetItem> {
    let sheet = schematic.instances[0].sheet;
    let top = &schematic.sheets[sheet];
    let all = |count: usize, item: fn(u32) -> Item| (0..count as u32).map(item);
    let items = all(top.symbols.len(), Item::Symbol)
        .chain(all(top.wires.len(), Item::Wire))
        .chain(all(top.junctions.len(), Item::Junction))
        .chain(all(top.no_connects.len(), Item::NoConnect))
        .chain(all(top.bus_entries.len(), Item::BusEntry))
        .chain(all(top.labels.len(), Item::Label))
        .chain(all(top.shapes.len(), Item::Shape))
        .chain(all(top.texts.len(), Item::Text))
        .chain(all(top.pictures.len(), Item::Picture))
        .chain(all(top.tables.len(), Item::Table));
    let panels = Page::new(schematic, 0)
        .map(|page| found(&page).panels)
        .unwrap_or_default();
    let of_sheets = panels
        .iter()
        .filter(|panel| panel.items.iter().any(|item| matches!(item, Item::Sheet(_))));
    let stays: Vec<Item> = of_sheets
        .flat_map(|panel| [Item::Shape(panel.frame as u32), Item::Text(panel.title as u32)])
        .collect();
    let sheet = sheet as u32;
    items
        .filter(|item| !stays.contains(item))
        .map(|item| SheetItem { sheet, item })
        .collect()
}
