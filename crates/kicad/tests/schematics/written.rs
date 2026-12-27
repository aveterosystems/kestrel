//! Edited schematics, saved and read back.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use ecad_kicad::{LoadedSchematic, load_schematic, save, write_schematic};
use ecad_model::*;

use super::{all_sheets, common::*, report};

#[test]
#[ignore = "needs the corpus"]
fn schematics_come_back_as_they_were_edited() {
    let wrong = Mutex::new(BTreeMap::new());
    each(&all_sheets(), |path| {
        let Ok(loaded) = load_schematic(path) else { return };
        if loaded
            .files
            .iter()
            .any(|f| f.tree.version() > ecad_kicad::SCHEMATIC_VERSION)
        {
            return;
        }
        let same = write_schematic(&loaded, &loaded.schematic).map(|files| files.len());
        let mut off = Vec::new();
        if !matches!(same, Ok(0)) {
            off.push(format!("unchanged: {same:?}"));
        }
        for (name, change) in [("moved", moved as fn(&mut Sheet)), ("copied", copied), ("new", fresh)] {
            let mut edited = loaded.schematic.clone();
            for sheet in Arc::make_mut(&mut edited.sheets) {
                change(Arc::make_mut(sheet));
            }
            match read_back(path, &loaded, &edited) {
                Ok(read) => off.extend(differences(&edited, &read).into_iter().map(|d| format!("{name}: {d}"))),
                Err(e) => off.push(format!("{name}: {e}")),
            }
        }
        if !off.is_empty() {
            wrong.lock().unwrap().insert(shown(path), off);
        }
    });
    report(&wrong.into_inner().unwrap(), &[]);
}

/// New items, all of them, are the same to KiCad as those it wrote itself.
#[test]
#[ignore = "needs the corpus and KiCad"]
fn new_items_make_the_same_netlists() {
    let wrong = Mutex::new(BTreeMap::new());
    let compared = AtomicUsize::new(0);
    let mut sheets = all_sheets();
    sheets.retain(|p| p.with_extension("kicad_pro").exists());
    each(&sheets, |path| {
        let Ok(loaded) = load_schematic(path) else { return };
        if loaded
            .files
            .iter()
            .any(|f| f.tree.version() > ecad_kicad::SCHEMATIC_VERSION)
        {
            return;
        }
        let mut edited = loaded.schematic.clone();
        for sheet in Arc::make_mut(&mut edited.sheets) {
            fresh(Arc::make_mut(sheet));
        }
        let netlist = |s: &Schematic| {
            let (_folder, top) = saved(path, &loaded, s).unwrap();
            netlist(&top)
        };
        let (Some(before), after) = (netlist(&loaded.schematic), netlist(&edited)) else {
            return;
        };
        compared.fetch_add(1, Relaxed);
        let after = after.unwrap_or_default();
        let off: Vec<_> = before.symmetric_difference(&after).cloned().collect();
        if !off.is_empty() {
            wrong.lock().unwrap().insert(shown(path), off);
        }
    });
    println!("{compared:?} schematics compared");
    let known = [
        // The units of a part are listed in another order.
        "jetson-agx-thor-baseboard/jetson-agx-thor-baseboard.kicad_sch",
        "tinytapeout-demo.kicad_sch",
        // The model has no variants, so that a part without its old text has none.
        "variants/variants.kicad_sch",
        "issue22938.kicad_sch",
        "variant_test.kicad_sch",
        // New items are in no group.
        "groups_load_save.kicad_sch",
        "nested_groups.kicad_sch",
        // Several top sheets, which the reader does not take together.
        "issue23403.kicad_sch",
        // Pins of one name are told apart by their order.
        "issue22548.kicad_sch",
    ];
    report(&wrong.into_inner().unwrap(), &known);
}

/// The lines of KiCad's netlist that do not go by the order of things in the file.
fn netlist(top: &Path) -> Option<BTreeSet<String>> {
    let to = top.with_extension("net");
    let args = ["sch", "export", "netlist", "--format", "kicadsexpr", "-o"];
    kicad(&[&args[..], &[to.to_str().unwrap(), top.to_str().unwrap()]].concat());
    let text = std::fs::read_to_string(to).ok()?;
    let mut net = String::new();
    let mut lines = BTreeSet::new();
    for line in text.lines() {
        // The number of a net is no more than its place in the list.
        if let Some((_, name)) = line.split_once("(name ").filter(|_| line.contains("(net ")) {
            net = name.to_owned();
        }
        let skipped = ["(date", "(source", "(code", "(net ", "(tstamps"]
            .iter()
            .any(|w| line.contains(w));
        if !skipped {
            lines.insert(format!("{net} {}", line.trim().trim_end_matches(')')));
        }
    }
    Some(lines)
}

/// Saves an edited schematic to a folder of its own and reads it there.
fn read_back(top: &Path, loaded: &LoadedSchematic, edited: &Schematic) -> Result<Schematic, String> {
    let (_folder, top) = saved(top, loaded, edited)?;
    load_schematic(&top).map(|l| l.schematic).map_err(|e| e.to_string())
}

/// The folder that an edited schematic was saved to, and the top sheet in it.
fn saved(top: &Path, loaded: &LoadedSchematic, edited: &Schematic) -> Result<(Folder, PathBuf), String> {
    let from = top.parent().unwrap();
    let folder = Folder::new("written");
    // Some projects have sheets in folders beside their own.
    let depth = folder.0.join("a/b/c");
    let place = |path: &Path| match path.strip_prefix(from) {
        Ok(inside) => depth.join(inside),
        Err(_) => path.components().rev().take(1).fold(depth.clone(), |d, n| d.join(n)),
    };
    let mut kept: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    for file in &loaded.files {
        kept.push((place(&file.path), file.tree.to_bytes().into_owned()));
    }
    if let Ok(project) = std::fs::read(top.with_extension("kicad_pro")) {
        kept.push((place(&top.with_extension("kicad_pro")), project));
    }
    for (path, bytes) in kept {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    for file in write_schematic(loaded, edited).map_err(|e| e.to_string())? {
        save(&file.tree, &place(&file.path)).map_err(|e| e.to_string())?;
    }
    let top = place(top);
    Ok((folder, top))
}

fn moved(sheet: &mut Sheet) {
    let by = Point::new(2_540_000, 1_270_000);
    let shift = |p: &mut Point| *p = *p + by;
    for s in Arc::make_mut(&mut sheet.symbols) {
        shift(&mut s.place.at);
        s.properties.iter_mut().for_each(|p| shift(&mut p.text.at));
    }
    for w in Arc::make_mut(&mut sheet.wires) {
        shift(&mut w.start);
        shift(&mut w.end);
    }
    Arc::make_mut(&mut sheet.junctions)
        .iter_mut()
        .for_each(|j| shift(&mut j.at));
    Arc::make_mut(&mut sheet.no_connects).iter_mut().for_each(shift);
    for (a, b) in Arc::make_mut(&mut sheet.bus_entries) {
        shift(a);
        shift(b);
    }
    for l in Arc::make_mut(&mut sheet.labels) {
        shift(&mut l.at);
        l.properties.iter_mut().for_each(|p| shift(&mut p.text.at));
    }
    for c in Arc::make_mut(&mut sheet.children) {
        shift(&mut c.at);
        c.properties.iter_mut().for_each(|p| shift(&mut p.text.at));
        c.pins.iter_mut().for_each(|p| shift(&mut p.at));
    }
    Arc::make_mut(&mut sheet.shapes)
        .iter_mut()
        .for_each(|s| s.kind.each_point(shift));
    Arc::make_mut(&mut sheet.texts)
        .iter_mut()
        .for_each(|t| shift(&mut t.at));
    Arc::make_mut(&mut sheet.pictures)
        .iter_mut()
        .for_each(|p| shift(&mut p.at));
}

/// Gives every item another number. `change` gets the numbers of what is inside items.
fn renumber(sheet: &mut Sheet, mut number: impl FnMut(&mut Source), change: impl Fn(&mut Source)) {
    for s in Arc::make_mut(&mut sheet.symbols) {
        number(&mut s.src);
        s.properties.iter_mut().for_each(|p| change(&mut p.text.src));
    }
    Arc::make_mut(&mut sheet.wires)
        .iter_mut()
        .for_each(|w| number(&mut w.src));
    Arc::make_mut(&mut sheet.junctions)
        .iter_mut()
        .for_each(|j| number(&mut j.src));
    Arc::make_mut(&mut sheet.no_connect_sources)
        .iter_mut()
        .for_each(&mut number);
    Arc::make_mut(&mut sheet.bus_entry_sources)
        .iter_mut()
        .for_each(&mut number);
    for l in Arc::make_mut(&mut sheet.labels) {
        number(&mut l.src);
        l.properties.iter_mut().for_each(|p| change(&mut p.text.src));
    }
    for c in Arc::make_mut(&mut sheet.children) {
        number(&mut c.src);
        c.properties.iter_mut().for_each(|p| change(&mut p.text.src));
        c.pins.iter_mut().for_each(|p| change(&mut p.src));
    }
    Arc::make_mut(&mut sheet.shapes)
        .iter_mut()
        .for_each(|s| number(&mut s.src));
    Arc::make_mut(&mut sheet.texts)
        .iter_mut()
        .for_each(|t| number(&mut t.src));
    Arc::make_mut(&mut sheet.pictures)
        .iter_mut()
        .for_each(|p| number(&mut p.src));
}

fn copied(sheet: &mut Sheet) {
    let origin = sheet.origin.unwrap();
    let mut made: Vec<Option<(u32, u32)>> = Vec::new();
    let number = |src: &mut Source| {
        let from = Some((origin, src.unwrap()));
        let n = made.iter().rposition(|m| *m == from).unwrap_or(made.len());
        if n == made.len() {
            made.push(from);
        }
        *src = Some(MADE + n as u32);
    };
    renumber(sheet, number, |_| {});
    sheet.made = Arc::new(made);
}

fn fresh(sheet: &mut Sheet) {
    // Tables are not made in the app.
    let mut lines: BTreeMap<u32, usize> = BTreeMap::new();
    for shape in sheet.shapes.iter().filter(|s| matches!(s.kind, ShapeKind::Line { .. })) {
        *lines.entry(shape.src.unwrap()).or_default() += 1;
    }
    copied(sheet);
    let texts = |src: Source| sheet.texts.iter().filter(|t| t.src == src).count();
    let shapes = |src: Source| sheet.shapes.iter().filter(|s| s.src == src).count();
    let is_table = |n: usize| {
        let src = Some(MADE + n as u32);
        texts(src) > 1 || (texts(src) == 1 && shapes(src) > 1) || !joined(sheet, src)
    };
    let made = sheet
        .made
        .iter()
        .enumerate()
        .map(|(n, from)| from.filter(|_| is_table(n)));
    let made: Vec<_> = made.collect();
    sheet.made = Arc::new(made);
    let kept = |src: Source| src.is_some_and(|n| n >= MADE);
    assert!(sheet.symbols.iter().all(|s| kept(s.src)));
    let none = |src: &mut Source| *src = None;
    for s in Arc::make_mut(&mut sheet.symbols) {
        s.properties.iter_mut().for_each(|p| none(&mut p.text.src));
    }
    for c in Arc::make_mut(&mut sheet.children) {
        c.properties.iter_mut().for_each(|p| none(&mut p.text.src));
        c.pins.iter_mut().for_each(|p| none(&mut p.src));
    }
}

/// Whether the lines with one number run on from each other, which those of a table do not.
fn joined(sheet: &Sheet, src: Source) -> bool {
    let mut last = None;
    sheet.shapes.iter().filter(|s| s.src == src).all(|s| match s.kind {
        ShapeKind::Line { start, end } => last.replace(end).is_none_or(|last| last == start),
        _ => true,
    })
}

/// What two schematics do not have in common, but for numbers and the order of things.
fn differences(edited: &Schematic, read: &Schematic) -> Vec<String> {
    let mut off = Vec::new();
    if edited.instances != read.instances {
        off.push("other uses of sheets".into());
    }
    for (n, sheet) in edited.sheets.iter().enumerate() {
        let is_used = edited.instances.iter().any(|i| i.sheet == n);
        let Some(other) = read
            .sheets
            .iter()
            .find(|s| s.file.rsplit('/').next() == sheet.file.rsplit('/').next())
        else {
            off.extend(is_used.then(|| format!("{} is not there", sheet.file)));
            continue;
        };
        let (mine, theirs) = (listed(sheet), listed(other));
        let missing = mine.difference(&theirs);
        let extra = theirs.difference(&mine);
        off.extend(
            missing
                .map(|l| format!("lost {l}"))
                .chain(extra.map(|l| format!("got {l}"))),
        );
        if mine.len() != theirs.len() {
            off.push(format!("{} and {} items", mine.len(), theirs.len()));
        }
    }
    off
}

/// Every item as text, without numbers.
fn listed(sheet: &Sheet) -> BTreeSet<String> {
    let mut sheet = sheet.clone();
    let none = |src: &mut Source| *src = None;
    renumber(&mut sheet, none, none);
    // Files hold ten places of a scale.
    for picture in Arc::make_mut(&mut sheet.pictures) {
        picture.scale = (picture.scale * 1e9).round() / 1e9;
    }
    let def = |n: Option<usize>| {
        let def = &sheet.library[n?];
        let pins: Vec<_> = def.units.iter().flat_map(|u| &u.pins).collect();
        Some(format!("{} {pins:?}", def.id))
    };
    let symbols = sheet
        .symbols
        .iter()
        .map(|s| format!("{:?} {:?}", Symbol { def: None, ..s.clone() }, def(s.def)));
    let mut all: BTreeSet<String> = symbols.collect();
    all.extend(sheet.wires.iter().map(|x| format!("{x:?}")));
    all.extend(sheet.junctions.iter().map(|x| format!("{x:?}")));
    all.extend(sheet.no_connects.iter().map(|x| format!("cross {x:?}")));
    all.extend(sheet.bus_entries.iter().map(|x| format!("entry {x:?}")));
    all.extend(sheet.labels.iter().map(|x| format!("{x:?}")));
    all.extend(sheet.children.iter().map(|x| format!("{x:?}")));
    let areas = |n: usize| sheet.rule_areas.contains(&(n as u32));
    all.extend(
        sheet
            .shapes
            .iter()
            .enumerate()
            .map(|(n, x)| format!("{x:?} {}", areas(n))),
    );
    all.extend(sheet.texts.iter().map(|x| format!("{x:?}")));
    all.extend(sheet.pictures.iter().map(|x| format!("{x:?}")));
    all
}
