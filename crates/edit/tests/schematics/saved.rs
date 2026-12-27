//! Saving an edited project somewhere else, and what is different when it is read there.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ecad_kicad::{LoadedSchematic, save, write_schematic};
use ecad_model::*;
use ecad_nets::pins;

use super::common::*;

/// The folder that an edited schematic was saved to, and the top sheet in it.
pub fn saved(top: &Path, loaded: &LoadedSchematic, edited: &Schematic) -> Result<(Folder, PathBuf), String> {
    let from = top.parent().unwrap();
    let folder = Folder::new("edited");
    // Some projects have sheets in folders beside their own.
    let depth = folder.0.join("a/b/c");
    let place = |path: &Path| match path.strip_prefix(from) {
        Ok(inside) => depth.join(inside),
        Err(_) => depth.join(path.file_name().unwrap()),
    };
    let put = |path: PathBuf, bytes: &[u8]| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    };
    loaded
        .files
        .iter()
        .for_each(|f| put(place(&f.path), &f.tree.to_bytes()));
    if let Ok(project) = std::fs::read(top.with_extension("kicad_pro")) {
        put(place(&top.with_extension("kicad_pro")), &project);
    }
    for file in write_schematic(loaded, edited).map_err(|e| e.to_string())? {
        save(&file.tree, &place(&file.path)).map_err(|e| e.to_string())?;
    }
    Ok((folder, place(top)))
}

/// Everything on a sheet as text, without what says where it is from.
pub fn listed(sheet: &Sheet) -> BTreeMap<String, usize> {
    let mut all: Vec<String> = Vec::new();
    // Power symbols of old files get a drawing of their own for another name.
    let shown = |s: &Symbol, def: &SymbolDef| match def.power {
        true => "power".to_owned(),
        false => format!("{} {:?}", def.id, pins(sheet, s, s.unit).collect::<Vec<_>>()),
    };
    let name = |s: &Symbol| s.def.map(|d| shown(s, &sheet.library[d]));
    all.extend(
        sheet
            .symbols
            .iter()
            .map(|s| format!("{:?} {:?}", Symbol { def: None, ..s.clone() }, name(s))),
    );
    all.extend(sheet.wires.iter().map(|x| format!("{x:?}")));
    all.extend(sheet.junctions.iter().map(|x| format!("{x:?}")));
    all.extend(sheet.no_connects.iter().map(|x| format!("cross {x:?}")));
    all.extend(sheet.bus_entries.iter().map(|x| format!("entry {x:?}")));
    all.extend(sheet.labels.iter().map(|x| format!("{x:?}")));
    all.extend(sheet.children.iter().map(|x| format!("{x:?}")));
    all.extend(sheet.shapes.iter().map(|x| format!("{x:?}")));
    all.extend(sheet.texts.iter().map(|x| format!("{x:?}")));
    all.extend(sheet.pictures.iter().map(|x| format!("{x:?}")));
    all.extend(sheet.tables.iter().map(|x| format!("{x:?}")));
    let mut counted = BTreeMap::new();
    for text in all {
        *counted.entry(without_sources(&text)).or_default() += 1;
    }
    counted
}

pub fn without_sources(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut parts = text.split("src: ");
    out.push_str(parts.next().unwrap());
    parts.for_each(|part| out.push_str(part.split_once(['}', ',']).map_or("", |(_, rest)| rest)));
    out
}

pub fn differences(edited: &Schematic, read: &Schematic) -> Vec<String> {
    let mut off = Vec::new();
    if edited
        .instances
        .iter()
        .map(|i| (&i.path, &i.name, &i.page))
        .ne(read.instances.iter().map(|i| (&i.path, &i.name, &i.page)))
    {
        off.push("other uses of sheets".to_owned());
    }
    for one in edited.instances.iter() {
        let mine = &edited.sheets[one.sheet];
        let Some(other) = read.instances.iter().find(|i| i.path == one.path) else {
            continue;
        };
        let (mine, other) = (listed(mine), listed(&read.sheets[other.sheet]));
        let got: Vec<&String> = (other.iter().filter(|(l, n)| mine.get(*l) != Some(n)))
            .map(|(l, _)| l)
            .collect();
        let lost = mine.iter().filter(|(l, n)| other.get(*l) != Some(n));
        off.extend(lost.map(|(l, _)| beside_nearest(l, &got)));
        off.extend(got.iter().map(|l| format!("got {l}")));
    }
    off
}

/// Where a line that got lost first differs from the one that is most like it.
pub fn beside_nearest(lost: &str, got: &[&String]) -> String {
    let shared = |other: &str| lost.bytes().zip(other.bytes()).take_while(|(a, b)| a == b).count();
    let Some(near) = got.iter().max_by_key(|other| shared(other)) else {
        return format!("lost {lost}");
    };
    let from = shared(near).saturating_sub(60);
    let part = |text: &str| String::from_utf8_lossy(&text.as_bytes()[from.min(text.len())..]).into_owned();
    let part = |text: &str| part(text).chars().take(160).collect::<String>();
    let start: String = lost.chars().take(50).collect();
    format!("lost {start}\n      ...{}\n      ...{}", part(lost), part(near))
}
