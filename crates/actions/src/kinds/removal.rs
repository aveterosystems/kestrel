//! Taking parts out of the schematic.

use std::{collections::BTreeSet, sync::Arc};

use ecad_arrange::{Pin, Request, arrange, empty_blocks};
use ecad_edit::schematic::{Command, SheetItem};
use serde_json::json;

use crate::{Action, Done, Kind, Run, given::Given, names, words::listed};

pub(crate) const KIND: Kind = Kind {
    name: "remove_from_sheet",
    about: "Takes parts out of the schematic, with the wires and labels that served only them.",
    takes: || json!({ "parts": { "type": "array", "items": { "type": "string" } } }),
    needs: &["parts"],
    verbs: ("Removing", "Removed", "Couldn't remove"),
    object: "parts",
    needs_board: false,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let parts = given.names("parts")?;
    if parts.is_empty() {
        return Err("Name the parts to take out, such as R5.".into());
    }
    for part in &parts {
        names::symbols(given.schematic, part)?;
    }
    Ok(Action::RemoveFromSheet(parts.into_iter().map(Into::into).collect()))
}

pub(crate) fn run(parts: &[Arc<str>], run: &Run) -> Result<Done, String> {
    let mut schematic = run.schematic.clone();
    let mut commands = Vec::new();
    // Loose first, so that nothing of theirs is left hanging.
    for sheet in 0..schematic.sheets.len() as u32 {
        let cut = pins_on(&schematic, parts, sheet);
        if cut.is_empty() {
            continue;
        }
        let request = Request {
            sheet,
            cut,
            ..Request::default()
        };
        let watch = ecad_arrange::Watch {
            stop: run.watch.stop,
            progress: None,
        };
        let loose = arrange(&schematic, &request, watch).map_err(|why| why.to_string())?;
        commands.extend(loose.commands);
        schematic = loose.schematic;
    }
    let mut items: Vec<SheetItem> = Vec::new();
    for part in parts {
        items.extend(names::symbols(&schematic, part)?);
    }
    let sheets: BTreeSet<u32> = items.iter().map(|item| item.sheet).collect();
    let without = Command::Delete { items };
    let left = without.on(&schematic).map_err(|why| why.to_string())?.schematic;
    commands.push(without);
    // A block that has lost its last part has nothing to be a frame of.
    let empty = |sheet: &u32| {
        let had = empty_blocks(&schematic, *sheet).len();
        empty_blocks(&left, *sheet).into_iter().filter(move |_| had == 0)
    };
    let frames: Vec<SheetItem> = sheets.iter().flat_map(empty).collect();
    if !frames.is_empty() {
        commands.push(Command::Delete { items: frames });
    }
    let said = format!("Removed {} from the schematic.", listed(parts, 12));
    Ok(Done::on_sheets(commands, said))
}

/// The pins that these parts have on one sheet.
fn pins_on(schematic: &ecad_model::Schematic, parts: &[Arc<str>], sheet: u32) -> Vec<Pin> {
    let mut all = Vec::new();
    for at in (0..schematic.instances.len()).filter(|at| schematic.instances[*at].sheet as u32 == sheet) {
        let Some(page) = ecad_nets::Page::new(schematic, at) else {
            continue;
        };
        for symbol in page.sheet().symbols.iter() {
            let reference = page.reference(symbol);
            if parts.iter().any(|part| **part == *reference) {
                let pins = ecad_nets::pins(page.sheet(), symbol, page.unit(symbol));
                all.extend(pins.map(|pin| Pin {
                    part: reference.into(),
                    number: pin.number.clone(),
                }));
            }
        }
    }
    all.sort();
    all.dedup();
    all
}
