//! What older top sheets list about the whole project: what each symbol is called, and the page of each sheet.
//!
//! KiCad 6 has both lists. Since KiCad 7 only the page of the top sheet itself is left there.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use ecad_model::*;

use super::fields::value_of;
use super::looks::put;
use super::words::Words;
use crate::values::first_text;
use crate::write::fragment::Fragment;
use crate::{Error, LoadedSchematic, Node, Tree, quote};

/// The words that go with a path, by their names, in the order they are written.
type Line = Vec<(&'static str, String)>;
type Lines = BTreeMap<String, Line>;

/// Brings the lists in `tree`, which is the file of the top sheet, up to date.
pub(super) fn change(loaded: &LoadedSchematic, edited: &Schematic, tree: &mut Tree) -> Result<(), Error> {
    let file = &loaded.files[0].tree;
    let words = Words::of(file);
    let pages = |s: &Schematic| pages(s, words.has_pages());
    change_list(
        file,
        tree,
        "sheet_instances",
        (pages(&loaded.schematic), pages(edited)),
        words,
    )?;
    if !words.has_instances() {
        // Files that say it with the symbol need no line here, but one that is there still counts.
        let lines = |s: &Schematic, all: bool| symbols(s, |sheet| all || !says_itself(loaded, sheet, words));
        let old = lines(&loaded.schematic, true);
        let mut new = lines(edited, false);
        let known = file
            .root()
            .get("symbol_instances")
            .into_iter()
            .flat_map(|l| l.all("path"));
        let known: Vec<Arc<str>> = known.map(first_text).collect();
        new.extend(
            lines(edited, true)
                .into_iter()
                .filter(|(path, _)| known.iter().any(|k| **k == **path)),
        );
        change_list(file, tree, "symbol_instances", (old, new), words)?;
    }
    Ok(())
}

fn says_itself(loaded: &LoadedSchematic, sheet: &Sheet, top: Words) -> bool {
    let file = sheet.origin.and_then(|n| loaded.files.get(n as usize));
    file.map_or(top, |file| Words::of(&file.tree)).has_instances()
}

/// The path without the top sheet, which is how these lists have it.
fn below_top(path: &str) -> &str {
    let rest = path.strip_prefix('/').unwrap_or(path);
    rest.find('/').map_or("/", |at| &rest[at..])
}

fn pages(schematic: &Schematic, only_top: bool) -> Lines {
    let uses = schematic.instances.iter().take(if only_top { 1 } else { usize::MAX });
    uses.map(|i| {
        let line = vec![("page", format!("(page {})", quote(&i.page)))];
        (below_top(&i.path).to_owned(), line)
    })
    .collect()
}

fn symbols(schematic: &Schematic, wanted: impl Fn(&Sheet) -> bool) -> Lines {
    let mut lines = Lines::new();
    for sheet in schematic.sheets.iter().filter(|s| wanted(s)) {
        for symbol in sheet.symbols.iter() {
            let text = |name: &str, field: &str| format!("({name} {})", quote(&value_of(&symbol.properties, field)));
            for one in &symbol.instances {
                let line = vec![
                    ("reference", format!("(reference {})", quote(&one.reference))),
                    ("unit", format!("(unit {})", one.unit)),
                    ("value", text("value", "Value")),
                    ("footprint", text("footprint", "Footprint")),
                ];
                let path = format!("{}/{}", below_top(&one.path).trim_end_matches('/'), symbol.uuid);
                lines.insert(path, line);
            }
        }
    }
    lines
}

fn change_list(
    file: &Tree,
    tree: &mut Tree,
    name: &str,
    (old, new): (Lines, Lines),
    words: Words,
) -> Result<(), Error> {
    if old == new {
        return Ok(());
    }
    let list = file.root().get(name);
    let known: HashMap<String, Node> = list
        .into_iter()
        .flat_map(|list| list.all("path"))
        .map(|node| (first_text(node).to_string(), node))
        .collect();
    // The first versions after KiCad 6 start these paths at the top sheet.
    let top = file.root().get("uuid").map(first_text).unwrap_or_default();
    let full = |path: &str| format!("/{top}{path}");
    let find = |path: &str| known.get(path).or_else(|| known.get(&full(path))).copied();
    for path in old.keys().filter(|path| !new.contains_key(*path)) {
        if let Some(node) = find(path) {
            tree.remove(node.id())?;
        }
    }
    let mut added = Vec::new();
    for (path, line) in new.iter().filter(|(path, line)| old.get(*path) != Some(line)) {
        if let Some(node) = find(path) {
            let mut fragment = Fragment::of(file, node)?;
            for (name, text) in line {
                // A list without a value leaves that to the symbol.
                if node.get(name).is_some() || matches!(*name, "reference" | "unit" | "page") {
                    put(&mut fragment, node, name, &["reference"], Some(text))?;
                }
            }
            tree.edit(node.span(), fragment.finish()?)?;
        } else {
            let says: Vec<&str> = line.iter().map(|(_, text)| &**text).collect();
            let is_full = words.has_instances() && path != "/";
            let path = if is_full { full(path) } else { path.clone() };
            added.push(format!("(path {} {})", quote(&path), says.join(" ")));
        }
    }
    match list {
        _ if added.is_empty() => Ok(()),
        Some(list) => added.iter().try_for_each(|text| tree.insert(list.id(), None, text)),
        None => tree.insert(file.root().id(), None, &format!("({name} {})", added.join(" "))),
    }
}
