//! Takes the actions of a conversation with the assistant again, to see what a change to the engines does to it.
//!
//! `TRY_CALLS=<file> TRY_KICAD=<folder> cargo test --release -p ecad-actions --test replay -- --ignored --nocapture`
//!
//! The file has a line of JSON for each use of a tool: `{"name": "draw_circuit", "given": {…}, "failed": false}`.
//! docs/ASSISTANT.md says how to get it from the log. The folder is KiCad's own, with its `symbols` and `footprints`.
//! It begins with an empty sheet, and tools that only read are left out.

mod common;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use common::{board, take, with_sheet};
use ecad_actions::{Draft, Start, find};
use ecad_kicad::{KicadFolders, LibraryKind, ListedLibrary};
use ecad_model::*;
use ecad_nets::{Item, Nets, Page, pins};
use ecad_parts::{Libraries, Search, read_index};
use serde_json::{Value, json};

/// The most new parts that a step may have.
const MOST_PARTS: usize = 30;

#[test]
#[ignore = "needs the calls of a conversation and KiCad's libraries"]
fn a_conversation_is_taken_again() {
    let given = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
    let calls = std::fs::read_to_string(given("TRY_CALLS")).unwrap();
    let mut draft = Draft::new(start(Path::new(&given("TRY_KICAD")))).unwrap();
    for (n, line) in calls.lines().enumerate() {
        let call: Value = serde_json::from_str(line).unwrap();
        let name = call["name"].as_str().unwrap();
        let was = if call["failed"] == true { "refused" } else { "done" };
        let now = match name {
            "undo_action" => draft
                .undo()
                .map(|_| "Taken back.".to_owned())
                .ok_or("Nothing to undo.".to_owned()),
            _ if find(name).is_none() => continue,
            _ => in_blocks(&call["given"])
                .into_iter()
                .try_fold(String::new(), |said, given| {
                    let done = take(&mut draft, name, given)?;
                    Ok(said
                        + &[vec![done.said], done.left, vec![String::new()]]
                            .concat()
                            .join("\n      - "))
                }),
        };
        let (is, said) = match now {
            Ok(said) => ("done", said),
            Err(why) => ("refused", why),
        };
        println!("{n:3} {name}: {was}, now {is}\n      {said}");
    }
    println!("\nNets on several sheets:");
    across_sheets(draft.schematic())
        .iter()
        .for_each(|net| println!("  {net}"));
}

/// A step from before there was a limit to its parts, as several within it. Each joins its pins to one that is there.
fn in_blocks(given: &Value) -> Vec<Value> {
    let parts = given["parts"].as_array().map_or(&[][..], Vec::as_slice);
    if parts.len() <= MOST_PARTS {
        return vec![given.clone()];
    }
    let blocks: Vec<&[Value]> = parts.chunks(MOST_PARTS).collect();
    let block_of = |pin: &Value| {
        let part = pin.as_str().unwrap().rsplit_once('.').unwrap().0;
        let has_it = |block: &&[Value]| block.iter().any(|one| one["reference"] == part);
        blocks.iter().position(has_it).unwrap_or(0)
    };
    let nets_of = |at: usize| -> Vec<Value> {
        let nets = given["nets"].as_array().into_iter().flatten().filter_map(|net| {
            let pins = net["pins"].as_array()?;
            let mut own: Vec<&Value> = pins.iter().filter(|pin| block_of(pin) == at).collect();
            own.first()?;
            own.extend(pins.iter().find(|pin| block_of(pin) < at));
            let mut net = net.clone();
            net["pins"] = json!(own);
            Some(net)
        });
        nets.collect()
    };
    let block = |(at, parts): (usize, &&[Value])| {
        let mut step = given.clone();
        (step["parts"], step["nets"]) = (parts.to_vec().into(), nets_of(at).into());
        let all = step.as_object_mut().unwrap();
        if at > 0 {
            all.remove("new_sheet");
        }
        if at + 1 < blocks.len() {
            for key in ["notes", "cut", "unused", "redraw"] {
                all.remove(key);
            }
        }
        step
    };
    blocks.iter().enumerate().map(block).collect()
}

/// An empty sheet, and the libraries in a folder.
fn start(kicad: &Path) -> Start {
    let all = |folder: &str, kind: LibraryKind| -> Vec<(LibraryKind, ListedLibrary)> {
        let files = std::fs::read_dir(kicad.join(folder)).unwrap();
        let library = |path: PathBuf| ListedLibrary {
            name: path.file_stem().unwrap().to_str().unwrap().into(),
            path,
            is_kicads: true,
        };
        files.map(|file| (kind, library(file.unwrap().path()))).collect()
    };
    let own = [
        all("symbols", LibraryKind::Symbols),
        all("footprints", LibraryKind::Footprints),
    ]
    .concat();
    let nowhere = Path::new("/nowhere");
    let folders = KicadFolders {
        settings: nowhere.into(),
        shared: kicad.into(),
    };
    let index = read_index(nowhere, &folders, &own, &nowhere.join("index"));
    let mut start = with_sheet(board());
    start.libraries = Arc::new(Libraries::new(
        move || Arc::new(Search::new(Arc::new(index))),
        |_, _| LibraryFootprints::default(),
    ));
    start
}

/// Each net that joins parts on more than one sheet, with how many pins it has on each.
fn across_sheets(schematic: &Schematic) -> Vec<String> {
    let nets = Nets::build(schematic);
    let is_part = |(instance, item): &(u32, Item)| {
        let Item::Pin(n, k) = *item else { return false };
        let page = Page::new(schematic, *instance as usize).unwrap();
        let symbol = &page.sheet().symbols[n as usize];
        let has_pin = pins(page.sheet(), symbol, page.unit(symbol)).nth(k as usize).is_some();
        has_pin && !page.reference(symbol).starts_with('#')
    };
    let said = |net| {
        let mut counts = vec![0; schematic.instances.len()];
        let items = nets.items(net).iter().filter(|item| is_part(item));
        items.for_each(|(instance, _)| counts[*instance as usize] += 1);
        let on = std::iter::zip(schematic.instances.iter(), counts).filter(|(_, count)| *count > 0);
        let on: Vec<String> = on.map(|(sheet, count)| format!("{} {count}", sheet.name)).collect();
        (on.len() > 1).then(|| format!("{}: {}", nets.name(net), on.join(", ")))
    };
    nets.all().filter_map(said).collect()
}
