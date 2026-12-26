//! Holes and slots, one by one.

use std::collections::BTreeMap;

use crate::exports::{self, Export};
use crate::reader::excellon::{self, Drills, Hole};

#[test]
#[ignore = "needs KiCad and its demo boards"]
fn holes_are_the_same() {
    let (mut boards, mut holes, mut slots, mut wrong) = (0, 0, 0, vec![]);
    for export in exports::all().iter() {
        let Ok(loaded) = ecad_kicad::load_board(&export.board()) else {
            continue;
        };
        let Some(compared) = compare(export, &loaded.board) else {
            println!("{}: KiCad has no drill files", export.name);
            continue;
        };
        boards += 1;
        holes += compared.holes;
        slots += compared.slots;
        wrong.extend(compared.wrong);
    }
    println!("{boards} boards, {holes} holes, {slots} of them slots");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// What was compared on one board, and what differs.
pub struct Compared {
    pub holes: usize,
    pub slots: usize,
    pub wrong: Vec<String>,
}

/// Our drill files of a board beside KiCad's. `None` when KiCad made none.
pub fn compare(export: &Export, board: &ecad_model::Board) -> Option<Compared> {
    let set = exports::ours(export, board, &exports::options());
    let ours = set.files.iter().filter(|f| f.name.ends_with(".drl"));
    let mut ours = by_function(ours.map(|f| f.text().to_owned()));
    let theirs = by_function(their_files(export));
    if theirs.is_empty() {
        return None;
    }
    let mut out = Compared {
        holes: 0,
        slots: 0,
        wrong: vec![],
    };
    for (function, theirs) in theirs {
        let ours = ours.remove(&function).unwrap_or_default();
        out.wrong
            .extend(ours.faults.iter().map(|f| format!("{} {function}: {f}", export.name)));
        out.holes += ours.holes.len();
        out.slots += ours.holes.iter().filter(|h| h.from != h.to).count();
        let (extra, missing) = unmatched(&ours.holes, &theirs.holes);
        if !extra.is_empty() || !missing.is_empty() {
            let (a, b) = (&extra[..extra.len().min(3)], &missing[..missing.len().min(3)]);
            let counts = (extra.len(), missing.len(), theirs.holes.len());
            out.wrong.push(format!(
                "{} {function}: {counts:?} extra {a:?}, missing {b:?}",
                export.name
            ));
        }
    }
    let left = ours.into_iter().filter(|(_, d)| !d.holes.is_empty());
    // Of the two back-drills that a via can have, KiCad 10.0.0 leaves out the second, the one from the bottom, and
    // later ones do not.
    let has_second = export.name.ends_with("_backdrill") || export.name.starts_with("marked_");
    let is_second = |f: &str| has_second && f.starts_with("NonPlated") && f.ends_with("Blind");
    let left = left.filter(|(f, _)| !is_second(f));
    out.wrong
        .extend(left.map(|(f, _)| format!("{}: {f} is only ours", export.name)));
    Some(out)
}

fn their_files(export: &Export) -> impl Iterator<Item = String> {
    let files = std::fs::read_dir(export.folder.join("drill"))
        .into_iter()
        .flatten()
        .flatten();
    let drills = files
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e == "drl"));
    drills.map(|p| std::fs::read_to_string(p).unwrap())
}

/// Files by what they say they are for, such as `Plated,1,2,PTH`.
fn by_function(files: impl Iterator<Item = String>) -> BTreeMap<String, Drills> {
    let mut out = BTreeMap::new();
    for file in files {
        let drills = excellon::read(&file);
        let function = drills
            .attributes
            .iter()
            .find_map(|a| a.strip_prefix("TF.FileFunction,"));
        out.insert(function.unwrap_or("none").to_owned(), drills);
    }
    out
}

/// The holes of each that the other lacks. Both files round to micrometres in their own way.
fn unmatched(ours: &[Hole], theirs: &[Hole]) -> (Vec<Hole>, Vec<Hole>) {
    let near = |a: (i64, i64), b: (i64, i64)| (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1;
    let same = |a: &Hole, b: &Hole| a.width == b.width && near(a.from, b.from) && near(a.to, b.to);
    let mut left: BTreeMap<(i64, i64), Vec<Hole>> = BTreeMap::new();
    for hole in theirs {
        left.entry((hole.width, hole.from.0)).or_default().push(*hole);
    }
    let mut extra = vec![];
    for hole in ours {
        let found = (-1..=1).any(|d| {
            let Some(row) = left.get_mut(&(hole.width, hole.from.0 + d)) else {
                return false;
            };
            let place = row.iter().position(|other| same(hole, other));
            place.map(|i| row.swap_remove(i)).is_some()
        });
        if !found {
            extra.push(*hole);
        }
    }
    (extra, left.into_values().flatten().collect())
}
