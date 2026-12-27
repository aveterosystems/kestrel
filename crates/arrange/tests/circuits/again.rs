//! Every sheet of KiCad's demo projects arranged anew where it is, with all that its designer put on it. `ONLY` picks
//! sheets by parts of their names, and with `QUICK` there are figures alone, without the check against KiCad.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Instant;

use ecad_arrange::{Watch, figures, rearrange};
use ecad_kicad::load_schematic;
use ecad_model::*;
use ecad_nets::Nets;

use crate::demos::{row, sheets, stem};
use crate::read_back::{ours, picture_of_page, save, theirs};

/// What must be on a sheet afterwards just as before, but for places.
fn kept(sheet: &Sheet) -> BTreeMap<String, usize> {
    let texts = sheet
        .texts
        .iter()
        .map(|text| format!("{} {:?} {}", text.text, text.style, text.angle));
    let shapes = sheet.shapes.iter().map(|shape| format!("{shape:?}"));
    let children = sheet.children.iter().map(|child| format!("{child:?}"));
    let entries = sheet.bus_entries.iter().map(|entry| format!("{entry:?}"));
    let buses = sheet.wires.iter().filter(|wire| wire.kind == WireKind::Bus);
    let buses = buses.map(|wire| format!("{wire:?}"));
    let flags = sheet.labels.iter().filter(|label| label.kind == LabelKind::Directive);
    let flags = flags.map(|label| format!("{label:?}"));
    let is_part = |symbol: &&Symbol| symbol.def.is_some_and(|def| !sheet.library[def].power);
    let parts = sheet.symbols.iter().filter(is_part).map(|symbol| {
        let fields: Vec<_> = symbol
            .properties
            .iter()
            .map(|p| (&p.name, &p.text.text, p.text.visible))
            .collect();
        format!(
            "{} {:?} {fields:?} {}",
            symbol.uuid, symbol.instances, symbol.do_not_fit
        )
    });
    let all = texts
        .chain(shapes)
        .chain(children)
        .chain(entries)
        .chain(buses)
        .chain(flags)
        .chain(parts);
    let mut count = BTreeMap::new();
    all.for_each(|one| *count.entry(one).or_default() += 1);
    count
}

/// The schematics of a project, with their folders.
fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten().map(|entry| entry.path()) {
        let there = to.join(entry.file_name().unwrap());
        if entry.is_dir() {
            copy(&entry, &there);
        } else if entry.extension().is_some_and(|e| e == "kicad_sch" || e == "kicad_pro") {
            std::fs::copy(&entry, &there).unwrap();
        }
    }
}

#[test]
#[ignore = "needs KiCad and its demo projects"]
fn demos_are_arranged_with_all_that_is_on_them() {
    let only = std::env::var("ONLY").unwrap_or_default();
    let (mut drawn, mut refused) = (0, BTreeMap::<String, usize>::new());
    for path in sheets() {
        let Ok(loaded) = load_schematic(&path) else { continue };
        let before = &loaded.schematic;
        let nets = Nets::build(before);
        let mut seen = BTreeSet::new();
        for (n, instance) in before
            .instances
            .iter()
            .enumerate()
            .filter(|(_, i)| seen.insert(i.sheet))
        {
            let sheet = &before.sheets[instance.sheet];
            let name = format!("{}-{}", stem(&path), stem(Path::new(&*sheet.file)));
            if sheet.symbols.len() < 5 || !only.split(',').any(|only| name.contains(only)) {
                continue;
            }
            let start = Instant::now();
            let drawing = match rearrange(before, instance.sheet as u32, &[], Watch::default()) {
                Ok(drawing) => drawing,
                Err(why) => {
                    println!("{name}: {why} {:.1?}", start.elapsed());
                    *refused.entry(why.to_string().chars().take(24).collect()).or_default() += 1;
                    continue;
                }
            };
            drawn += 1;
            println!(
                "{name}: {:.1?}\n{}",
                start.elapsed(),
                row("was", &figures(before, &nets, n))
            );
            println!("{}", row("now", &drawing.figures));
            assert_eq!(kept(sheet), kept(&drawing.schematic.sheets[instance.sheet]), "{name}");
            assert_eq!(ours(before), ours(&drawing.schematic), "{name}");
            if std::env::var_os("QUICK").is_some() && std::env::var_os("PICTURES").is_none() {
                continue;
            }
            let folder = crate::common::Folder::new(&format!("again-{name}"));
            copy(path.parent().unwrap(), &folder.0);
            let copy = folder.0.join(path.file_name().unwrap());
            let was = theirs(&copy);
            picture_of_page(&format!("{name}-0"), &copy, &instance.page);
            save(&load_schematic(&copy).unwrap(), &drawing);
            picture_of_page(&format!("{name}-1"), &copy, &instance.page);
            assert_eq!(was, theirs(&copy), "{name} in KiCad");
        }
    }
    println!("{drawn} arranged, {refused:?}");
}
