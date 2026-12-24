//! Netlists of schematics.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use ecad_kicad::{SCHEMATIC_VERSION, Tree, load_schematic, quote, save};
use ecad_model::*;

use crate::common::*;
use crate::{nothing_wrong, rewrite};

#[test]
#[ignore = "needs the corpus and KiCad"]
fn saved_schematics_make_the_same_netlists() {
    let (_folder, sheets) = copied_sheets();
    let loaded = sheets.iter().filter_map(|p| load_schematic(p).ok());
    let used: Vec<PathBuf> = loaded
        .flat_map(|l| l.files.into_iter().skip(1).map(|f| f.path.canonicalize().unwrap()))
        .collect();
    // Those that no other sheet uses, and that are not newer than may be saved.
    let known = |p: &&PathBuf| Tree::read(p).is_ok_and(|t| t.version() <= SCHEMATIC_VERSION);
    let tops = sheets.iter().filter(|p| !used.contains(&p.canonicalize().unwrap()));
    let tops: Vec<_> = tops.filter(known).collect();
    let before = Mutex::new(BTreeMap::new());
    each(&tops, |path| {
        before
            .lock()
            .unwrap()
            .insert(path.to_path_buf(), netlist(path, "before"));
    });
    // Only once all are done, as sheets share files.
    each(&sheets, |path| rewrite(path));
    let wrong = Mutex::new(Vec::new());
    let (compared, changed) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let before = before.into_inner().unwrap();
    each(&tops, |path| {
        let (before, after) = (&before[*path], netlist(path, "after"));
        if before.is_empty() {
            return;
        }
        compared.fetch_add(1, Relaxed);
        if *before != after {
            let line = before.iter().zip(&after).find(|(a, b)| a != b);
            wrong.lock().unwrap().push(format!("{}: {line:?}", shown(path)));
        }
    });
    each(&tops, |path| match change_a_value(path) {
        Some(Ok(())) => _ = changed.fetch_add(1, Relaxed),
        Some(Err(what)) => {
            changed.fetch_add(1, Relaxed);
            wrong.lock().unwrap().push(format!("{}: {what}", shown(path)));
        }
        None => {}
    });
    println!("{compared:?} schematics compared, and a value changed on {changed:?}");
    nothing_wrong(wrong);
}

/// A real change: a new value, which is then all that is new in the netlist. `None` when no part
/// will do, or KiCad gives no netlist.
fn change_a_value(path: &Path) -> Option<Result<(), String>> {
    let mut loaded = load_schematic(path).unwrap();
    let sheet = loaded.schematic.sheets[0].clone();
    let part = sheet.symbols.iter().find(|s| can_change(&sheet, s));
    let value = part.and_then(|s| s.properties.iter().find(|p| &*p.name == "Value"));
    let tree = &mut loaded.files[0].tree;
    // Files from before KiCad 7 have the value a second time, which wins.
    let value = value.filter(|_| tree.version() >= 20221002)?;
    let before = netlist(path, "before");
    let word = tree.node(value.text.src.unwrap()).unwrap().arg(1).unwrap().id();
    tree.replace(word, &quote("a \"new\" value")).unwrap();
    save(tree, path).unwrap();
    let after = netlist(path, "after");
    if before.is_empty() {
        return None;
    }
    // The uuids of a part's units come in no fixed order.
    let uuids = |l: &str| l.trim().starts_with("(tstamps") || l.trim().starts_with('"');
    let new: Vec<_> = after.iter().filter(|a| !before.contains(a) && !uuids(a)).collect();
    let right = new.len() == 1 && new[0].trim() == r#"(value "a \"new\" value")"#;
    // KiCad 10.0.0 loses this one, as another field differs from it only in case.
    let lost = path.ends_with("issue23952.kicad_sch");
    Some(if right || lost {
        Ok(())
    } else {
        Err(format!("{new:?} after a new value"))
    })
}

/// Whether the part is in the netlist once, with the value that its file gives.
fn can_change(sheet: &Sheet, s: &Symbol) -> bool {
    let def = s.def.map(|d| &sheet.library[d]);
    let plain = def.is_some_and(|d| !d.power && !d.units.iter().any(|u| u.unit > 1));
    // KiCad works the value of a simulated part out from its other fields.
    let simulated = s.properties.iter().any(|p| p.name.starts_with("Sim."));
    let reference = || &s.instances[0].reference;
    plain && !simulated && s.on_board && !reference().starts_with('#') && !reference().ends_with('?')
}

/// The lines of KiCad's netlist, without those that say when and from where.
fn netlist(path: &Path, name: &str) -> Vec<String> {
    let to = path.with_extension(name);
    let args = ["sch", "export", "netlist", "--format", "kicadsexpr", "-o"];
    if !kicad(&[&args[..], &[to.to_str().unwrap(), path.to_str().unwrap()]].concat()) {
        return Vec::new();
    }
    let text = std::fs::read_to_string(to).unwrap_or_default();
    let lines = text.lines().filter(|l| !l.contains("(date") && !l.contains("(source"));
    lines.map(str::to_owned).collect()
}
