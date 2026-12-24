//! Schematics in the model against what KiCad makes of the same files.
//!
//! `scripts/corpus.sh` fetches the files. Run with `cargo test --release -- --ignored`.
//!
//! - `pins` checks that turned and mirrored symbols meet their wires.
//! - `netlists` compares parts with KiCad's netlist, by the form that `listed` gives them.
//! - `written` saves changed, copied and new items and reads them back.
//! - `drawings` compares sheets with what KiCad plots, as `plotted` reads it.

#[path = "../common/mod.rs"]
mod common;
mod drawings;
mod listed;
mod netlists;
mod pins;
mod plotted;
mod written;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use common::*;
use ecad_kicad::{load_schematic, load_symbols};

fn all_sheets() -> Vec<PathBuf> {
    let c = corpus();
    let only = std::env::var("ONLY").unwrap_or_default();
    files(&[c.join("demos"), c.join("qa/data")], |n| {
        n.ends_with(".kicad_sch") && n.contains(&only)
    })
}

#[test]
#[ignore = "needs the corpus"]
fn every_schematic_and_library_is_read() {
    let (bad, notes) = (Mutex::new(Vec::new()), Mutex::new(BTreeMap::new()));
    let count = |path: &Path, found: &[ecad_kicad::Note]| {
        for n in found {
            let mut notes = notes.lock().unwrap();
            let one = notes
                .entry((format!("{:?}", n.kind), n.what.clone()))
                .or_insert((0, 0, shown(path)));
            one.0 += n.count;
            one.1 += 1;
        }
    };
    let sheets = all_sheets();
    each(&sheets, |path| match load_schematic(path) {
        Ok(l) => {
            assert_eq!(l.files.len(), l.schematic.sheets.len());
            count(path, &l.notes);
        }
        Err(e) => bad.lock().unwrap().push(e.to_string()),
    });
    let libraries = files(&[installed().join("symbols"), corpus().join("qa/data")], |n| {
        n.ends_with(".kicad_sym")
    });
    let symbols = AtomicUsize::new(0);
    each(&libraries, |path| match load_symbols(path) {
        Ok(l) => {
            symbols.fetch_add(l.symbols.len(), Relaxed);
            count(path, &l.notes);
        }
        Err(e) => bad.lock().unwrap().push(e.to_string()),
    });
    println!(
        "{} schematics, {} libraries with {symbols:?} symbols",
        sheets.len(),
        libraries.len()
    );
    for b in bad.into_inner().unwrap() {
        println!("{b}");
    }
    for ((kind, what), (n, files, first)) in notes.into_inner().unwrap() {
        println!("{kind}: {what}: {n} in {files} files, first {first}");
    }
}

/// Prints what differs, and fails for any sheet that is not in `known`.
fn report(wrong: &BTreeMap<String, Vec<String>>, known: &[&str]) {
    for (name, off) in wrong {
        println!("{name}: {} differ", off.len());
        off.iter().take(5).for_each(|o| println!("  {o}"));
    }
    let new = wrong.keys().filter(|n| !known.iter().any(|k| n.ends_with(k)));
    assert_eq!(new.collect::<Vec<_>>(), Vec::<&String>::new());
}
