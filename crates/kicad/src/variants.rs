//! Design variants in KiCad 10's files: how a part differs in one variant, as a symbol's use or a footprint writes it.
//!
//! The words are those of KiCad's `eeschema/sch_io/kicad_sexpr/sch_io_kicad_sexpr.cpp` and
//! `pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::{PartVariant, Variant, Variants};
use serde_json::Value;

use crate::values::first_text;
use crate::{Node, quote};

/// Which file a variant is written in, as the two name their settings differently.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum In {
    Schematic,
    Board,
}

/// Reads a `(variant (name …) (dnp yes) (field (name …) (value …)))` list.
pub(crate) fn part_variant(node: Node) -> PartVariant {
    let mut variant = PartVariant::default();
    for word in node.children() {
        let on = Some(word.is_on());
        let off = Some(!word.is_on());
        match word.head() {
            b"name" => variant.name = first_text(word),
            b"dnp" => variant.do_not_fit = on,
            b"exclude_from_bom" => variant.not_in_bom = on,
            b"in_bom" => variant.not_in_bom = off,
            b"exclude_from_pos_files" => variant.not_in_positions = on,
            b"in_pos_files" => variant.not_in_positions = off,
            b"on_board" => variant.not_on_board = off,
            b"exclude_from_sim" => variant.not_in_simulation = on,
            b"field" => {
                let text = |name| word.get(name).map(first_text).unwrap_or_default();
                variant.fields.push((text("name"), text("value")));
            }
            _ => {}
        }
    }
    variant
}

/// The text of one part's settings in one variant.
pub(crate) fn part_variant_text(variant: &PartVariant, file: In) -> String {
    let yes = |on: bool| if on { "yes" } else { "no" };
    let mut text = format!("(variant (name {})", quote(&variant.name));
    let mut flag = |word: &str, value: Option<bool>| {
        if let Some(on) = value {
            text.push_str(&format!(" ({word} {})", yes(on)));
        }
    };
    let not = |value: Option<bool>| value.map(|on| !on);
    flag("dnp", variant.do_not_fit);
    match file {
        In::Schematic => {
            flag("exclude_from_sim", variant.not_in_simulation);
            flag("in_bom", not(variant.not_in_bom));
            flag("on_board", not(variant.not_on_board));
            flag("in_pos_files", not(variant.not_in_positions));
        }
        In::Board => {
            flag("exclude_from_bom", variant.not_in_bom);
            flag("exclude_from_pos_files", variant.not_in_positions);
        }
    }
    for (name, value) in &variant.fields {
        text.push_str(&format!(" (field (name {}) (value {}))", quote(name), quote(value)));
    }
    text + ")"
}

/// The variants a project file lists under `schematic.variants`.
pub(crate) fn project_variants(json: &Value) -> Vec<Variant> {
    let list = json["schematic"]["variants"].as_array().map_or(&[][..], Vec::as_slice);
    let text = |one: &Value, key: &str| Arc::from(one[key].as_str().unwrap_or_default());
    list.iter()
        .map(|one| Variant {
            name: text(one, "name"),
            description: text(one, "description"),
        })
        .filter(|v| !v.name.is_empty())
        .collect()
}

/// The variants a board lists in its header.
pub(crate) fn board_variants(node: Node) -> Vec<Variant> {
    let text = |one: Node, key| one.get(key).map(first_text).unwrap_or_default();
    node.all("variant")
        .map(|one| Variant {
            name: text(one, "name"),
            description: text(one, "description"),
        })
        .collect()
}

/// The text of a board's list of variants, which KiCad leaves out when there are none.
pub(crate) fn board_variants_text(list: &[Variant]) -> String {
    let one = |v: &Variant| {
        let description = if v.description.is_empty() {
            String::new()
        } else {
            format!(" (description {})", quote(&v.description))
        };
        format!("(variant (name {}){description})", quote(&v.name))
    };
    format!("(variants {})", list.iter().map(one).collect::<Vec<_>>().join(" "))
}

/// The variants of a board, with those its project lists first, and how its footprints differ in them.
pub(crate) fn of_board(tree: &crate::Tree, listed: Vec<Variant>) -> Variants {
    let root = tree.root();
    let mut list = listed;
    for one in root.get("variants").map(board_variants).unwrap_or_default() {
        match list.iter_mut().find(|v| v.name == one.name) {
            Some(known) if known.description.is_empty() => known.description = one.description,
            Some(_) => {}
            None => list.push(one),
        }
    }
    let mut parts = HashMap::new();
    for footprint in root.all("footprint") {
        let settings: Vec<PartVariant> = footprint.all("variant").map(part_variant).collect();
        let uuid = footprint
            .children()
            .filter(|w| matches!(w.head(), b"uuid" | b"tstamp"))
            .last();
        if let (false, Some(uuid)) = (settings.is_empty(), uuid) {
            parts.insert(first_text(uuid), settings);
        }
    }
    Variants {
        list: Arc::new(list),
        parts: Arc::new(parts),
    }
}

/// Writes the list of variants into a project file, under `schematic.variants` as KiCad has it. The rest of the file
/// stays as it is. A file that is not there is left so, and one that is not JSON is never written over.
pub fn write_project_variants(path: &std::path::Path, list: &[Variant]) -> Result<(), crate::Error> {
    let text = match std::fs::read(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(crate::Error::file(path, e)),
    };
    let mut json: Value = serde_json::from_slice(&text).map_err(|e| crate::Error::file(path, e.into()))?;
    let Some(project) = json.as_object_mut() else {
        return Err(crate::Error::Edit("the project file is not what KiCad writes"));
    };
    let schematic = project
        .entry("schematic")
        .or_insert_with(|| Value::Object(Default::default()));
    let Some(schematic) = schematic.as_object_mut() else {
        return Err(crate::Error::Edit("the project file is not what KiCad writes"));
    };
    // KiCad leaves out a description that is empty.
    let one = |v: &Variant| match &*v.description {
        "" => serde_json::json!({ "name": &*v.name }),
        description => serde_json::json!({ "description": description, "name": &*v.name }),
    };
    schematic.insert("variants".into(), Value::Array(list.iter().map(one).collect()));
    // Two spaces and keys in order, as KiCad writes it.
    let mut out = serde_json::to_vec_pretty(&json).map_err(|e| crate::Error::file(path, e.into()))?;
    out.push(b'\n');
    std::fs::write(path, out).map_err(|e| crate::Error::file(path, e))
}
