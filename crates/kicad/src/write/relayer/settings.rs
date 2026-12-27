//! What a file says of its layers in one place: the table of them, the stack, and which of them to plot.

use std::collections::HashMap;

use ecad_model::*;

use super::Renamed;
use crate::write::{
    names::alike,
    stackup::{insert_stack, set_thickness, sheet_text, sheets_of, word_of},
};
use crate::{Error, Node, Tree, quote};

const NO_TABLE: Error = Error::Edit("the file's layer table is incomplete");

/// `source` is the file as it is, and `tree` is the same one, which takes the changes. `layers` are those of the board
/// as it is.
pub(super) fn change(
    source: &Tree,
    tree: &mut Tree,
    names: &Renamed,
    copper: &[(Layer, Option<LayerId>)],
    sheets: &[(StackLayer, Option<usize>)],
    layers: &[Layer],
) -> Result<(), Error> {
    let root = source.root();
    let table = root.get("layers").ok_or(NO_TABLE)?;
    let bottom = line_of(table, "B.Cu").and_then(first_number).ok_or(NO_TABLE)?;
    // KiCad 9 gave every layer another number.
    let numbers = |name: &str| number_of(name, bottom == 2);
    change_table(table, tree, names, copper, &numbers)?;
    let setup = root.get("setup");
    match setup.and_then(|s| s.get("stackup")) {
        Some(stack) => change_stack(stack, tree, sheets)?,
        None => insert_stack(root, tree, sheets.iter().map(|(sheet, _)| sheet), layers)?,
    }
    if !sheets.is_empty() {
        set_thickness(root, tree, sheets.iter().map(|(sheet, _)| sheet.thickness).sum())?;
    }
    for (list, is_new_on) in [("layerselection", true), ("plot_on_all_layers_selection", false)] {
        let plot = setup.and_then(|s| s.get("pcbplotparams"));
        let word = plot.and_then(|plot| plot.get(list)).and_then(|list| list.arg(0));
        let new = word.and_then(|word| selection(&word.text(), names, copper, &numbers, is_new_on));
        if let (Some(word), Some(new)) = (word, new) {
            tree.replace(word.id(), &new)?;
        }
    }
    Ok(())
}

/// The line of a layer in the table of them.
fn line_of<'a>(table: Node<'a>, name: &str) -> Option<Node<'a>> {
    table
        .args()
        .find(|line| line.arg(0).is_some_and(|word| word.text() == name))
}

/// The number that a line of the table starts with.
fn first_number(line: Node) -> Option<i64> {
    line.children().next()?.integer()
}

/// The number that KiCad has for a copper layer: before KiCad 9 they went from 0 to 31, from the top down.
fn number_of(name: &str, is_new: bool) -> Option<i64> {
    match (name, is_new) {
        ("F.Cu", _) => Some(0),
        ("B.Cu", true) => Some(2),
        ("B.Cu", false) => Some(31),
        (inner, _) => {
            let n: i64 = inner.strip_prefix("In")?.strip_suffix(".Cu")?.parse().ok()?;
            Some(if is_new { 2 * n + 2 } else { n })
        }
    }
}

fn change_table(
    table: Node,
    tree: &mut Tree,
    names: &Renamed,
    copper: &[(Layer, Option<LayerId>)],
    numbers: &dyn Fn(&str) -> Option<i64>,
) -> Result<(), Error> {
    let mut lines = HashMap::new();
    for (&old, &new) in &names.by_old {
        let line = line_of(table, old).ok_or(NO_TABLE)?;
        match new {
            Some(new) => _ = lines.insert(new, line),
            None => tree.remove(line.id())?,
        }
    }
    let mut after = table.children().next();
    for (layer, _) in copper {
        let number = numbers(&layer.name).ok_or(NO_TABLE)?;
        let LayerKind::Copper(use_now) = layer.kind else {
            return Err(NO_TABLE);
        };
        let use_word = word_of(use_now);
        let Some(&line) = lines.get(&*layer.name) else {
            let line = format!("({number} {} {use_word})", quote(&layer.name));
            tree.insert(table.id(), after.map(Node::id), &line)?;
            continue;
        };
        let words = (line.children().next(), line.arg(0));
        let (Some(old_number), Some(name)) = words else {
            return Err(NO_TABLE);
        };
        if name.text() != *layer.name {
            tree.replace(old_number.id(), &number.to_string())?;
            tree.replace(name.id(), &alike(name, &layer.name))?;
        }
        if let Some(word) = line.arg(1).filter(|word| word.text() != use_word) {
            tree.replace(word.id(), use_word)?;
        }
        after = Some(line);
    }
    Ok(())
}

/// Sheets that stay keep their text, also what the model has no place for.
fn change_stack(stack: Node, tree: &mut Tree, sheets: &[(StackLayer, Option<usize>)]) -> Result<(), Error> {
    let old: Vec<Node> = sheets_of(stack).iter().map(|sheet| sheet.layer).collect();
    let mut stays = vec![];
    let mut after = stack.children().next();
    for (sheet, was) in sheets {
        let Some(was) = was else {
            tree.insert(stack.id(), after.map(Node::id), &sheet_text(sheet, &[]))?;
            continue;
        };
        let line = *old
            .get(*was)
            .ok_or(Error::Edit("the layer stack doesn't match the file"))?;
        // Insulation of several sheets is one list.
        if stays.last() == Some(&line.id()) {
            continue;
        }
        if let Some(name) = line.arg(0).filter(|name| name.text() != *sheet.name) {
            tree.replace(name.id(), &alike(name, &sheet.name))?;
        }
        stays.push(line.id());
        after = Some(line);
    }
    for line in stack.all("layer").filter(|line| !stays.contains(&line.id())) {
        tree.remove(line.id())?;
    }
    Ok(())
}

/// Which layers KiCad's own plot takes, one bit for each. `None` when it cannot be read or stays as it is.
fn selection(
    word: &str,
    names: &Renamed,
    copper: &[(Layer, Option<LayerId>)],
    numbers: &dyn Fn(&str) -> Option<i64>,
    is_new_on: bool,
) -> Option<String> {
    let digits = word.strip_prefix("0x")?;
    let old = u128::from_str_radix(&digits.replace('_', ""), 16).ok()?;
    let bit = |name: &str| numbers(name).map_or(0, |n| 1u128 << n);
    let copper_bits = names.by_old.keys().fold(0, |all, name| all | bit(name));
    let mut new = old & !copper_bits;
    for (name, now) in &names.by_old {
        if let Some(now) = now.filter(|_| old & bit(name) != 0) {
            new |= bit(now);
        }
    }
    let added = copper.iter().filter(|(_, was)| is_new_on && was.is_none());
    new = added.fold(new, |all, (layer, _)| all | bit(&layer.name));
    if new == old {
        return None;
    }
    // The digits go back into the places of the old ones, between the same marks.
    let mut rest = new;
    let mut out: Vec<char> = digits.chars().collect();
    for digit in out.iter_mut().rev().filter(|c| **c != '_') {
        *digit = char::from_digit((rest & 15) as u32, 16)?;
        rest >>= 4;
    }
    (rest == 0).then(|| format!("0x{}", out.into_iter().collect::<String>()))
}
