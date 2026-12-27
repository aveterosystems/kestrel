//! Boards in the model against what KiCad makes of the same files.
//!
//! `scripts/corpus.sh` fetches the files. Run with `cargo test --release -- --ignored`. This file holds what the
//! comparisons share: `compare` runs one over the whole corpus.
//!
//! - `gerber` reads the files KiCad plots, `outlines` puts shapes in a form that can be compared with them, and
//!   `layer_files` finds the file of a layer.
//! - `copper`, `drawings`, `places`, `holes` and `texts` each compare one thing.

#[path = "../common/mod.rs"]
mod common;
mod copper;
mod dimensions;
mod drawings;
mod gerber;
mod holes;
mod layer_files;
mod outlines;
mod places;
mod texts;

use std::collections::HashSet;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use common::*;
use ecad_kicad::{LoadedBoard, load_board};

/// Compares every board in the corpus with what KiCad exports from it. `export` holds what follows
/// `kicad-cli pcb export`, and `{}` in it is a folder to write to. Boards in `known` may differ.
fn compare(export: &[&str], known: &[&str], check: impl Fn(&LoadedBoard, &Path) -> Vec<String> + Sync) {
    let c = corpus();
    let only = std::env::var("ONLY").unwrap_or_default();
    let all = files(&[c.join("demos"), c.join("qa/data/pcbnew")], |n| {
        n.ends_with(".kicad_pcb") && n.contains(&only)
    });
    let (checked, off) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    each(&all, |path| {
        let Ok(loaded) = load_board(path) else { return };
        let (folder, copy) = copy_of(path);
        let out = folder.0.join("out");
        std::fs::create_dir(&out).unwrap();
        let mut args = vec!["pcb".to_owned(), "export".into()];
        args.extend(export.iter().map(|a| a.replace("{}", out.to_str().unwrap())));
        args.push(copy.to_str().unwrap().into());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let wrong = if kicad(&args) {
            checked.fetch_add(1, Relaxed);
            check(&loaded, &out)
        } else {
            vec!["KiCad cannot read it".into()]
        };
        if !wrong.is_empty() {
            off.lock().unwrap().push((shown(path), wrong));
        }
    });
    let off = off.into_inner().unwrap();
    println!("{} boards compared, {} differ", checked.into_inner(), off.len());
    for (path, wrong) in &off {
        println!("{path}: {}", wrong.len());
        for w in wrong.iter().take(6) {
            println!("    {}", w.chars().take(420).collect::<String>());
        }
    }
    let new = off.iter().filter(|(path, _)| !known.iter().any(|k| path.contains(k)));
    assert_eq!(new.count(), 0, "boards differ from KiCad");
}

/// Says which of two lists of things are not the same.
fn differ<T: Ord + std::fmt::Debug>(mine: &mut Vec<T>, theirs: &mut Vec<T>, what: &str, say: &mut impl FnMut(String)) {
    mine.sort();
    theirs.sort();
    // KiCad joins or drops what lies exactly on top of something else.
    mine.dedup();
    theirs.dedup();
    let extra: Vec<_> = mine.iter().filter(|m| theirs.binary_search(m).is_err()).collect();
    let missing: Vec<_> = theirs.iter().filter(|t| mine.binary_search(t).is_err()).collect();
    if !extra.is_empty() || !missing.is_empty() {
        say(format!(
            "{} of {} {what} are not in KiCad's file ({:?}), and {} are missing ({:?})",
            extra.len(),
            mine.len(),
            extra.first(),
            missing.len(),
            missing.first()
        ));
    }
}

#[test]
#[ignore = "needs the corpus"]
fn models_inside_a_board_come_out_whole() {
    let path = corpus().join("demos/vme-wren/vme-wren.kicad_pcb");
    let loaded = load_board(&path).unwrap();
    let models = loaded.models();
    let used = loaded.board.footprints.iter().flat_map(|f| &f.models);
    let used: HashSet<&str> = used.filter_map(|m| m.path.strip_prefix("kicad-embed://")).collect();
    assert_eq!(used.len(), 33);
    for name in used {
        let data = models.get(name).unwrap_or_else(|| panic!("{name} is missing"));
        let text = String::from_utf8_lossy(data);
        assert!(
            text.starts_with("ISO-10303-21") && text.trim_end().ends_with("END-ISO-10303-21;"),
            "{name}"
        );
    }
}
