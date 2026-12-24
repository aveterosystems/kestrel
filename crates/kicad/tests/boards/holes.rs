//! Holes against the drill files.

use std::collections::HashMap;
use std::path::Path;

use ecad_kicad::LoadedBoard;
use ecad_model::*;

use crate::common::{files, nm, shown};
use crate::compare;

#[test]
#[ignore = "needs the corpus and KiCad"]
fn holes_are_where_kicad_drills_them() {
    let export = ["drill", "--excellon-separate-th", "-o", "{}/"];
    // The model has no place for a second hole drilled from the back.
    compare(&export, &["c4_motherboard", "backdrill"], compare_holes);
}

/// Whether it is plated, its width, and both ends of its slot. The ends of a round hole are the same.
type Hole = (bool, Nm, Point, Point);

fn compare_holes(loaded: &LoadedBoard, folder: &Path) -> Vec<String> {
    let (mut mine, mut theirs) = (holes_of(&loaded.board), holes_in(folder));
    // KiCad also lists plated pads that have no hole.
    theirs.retain(|h| h.1 > 0);
    mine.retain(|h| h.1 > 1000);
    let (mut wrong, mut left) = (Vec::new(), theirs.clone());
    left.sort_by_key(|h| h.2);
    for m in &mine {
        let from = left.partition_point(|h| h.2.x < m.2.x - 1100);
        match left[from..]
            .iter()
            .take_while(|h| h.2.x <= m.2.x + 1100)
            .position(|t| near(m, t))
        {
            Some(n) => {
                left.remove(from + n);
            }
            None => wrong.push(format!("hole {m:?} is not in KiCad's file")),
        }
    }
    if let Some(one) = left.first() {
        wrong.push(format!(
            "{} of {} holes are missing, such as {one:?}",
            left.len(),
            theirs.len()
        ));
    }
    wrong
}

fn holes_of(board: &Board) -> Vec<Hole> {
    let mut mine: Vec<Hole> = Vec::new();
    for v in board.vias.iter() {
        mine.push((true, v.drill, v.at, v.at));
    }
    for f in board.footprints.iter() {
        for p in f.pads.iter() {
            let Some((w, h)) = p.drill else { continue };
            let half = Point::new((w - h).max(0) / 2, (h - w).max(0) / 2).rotated(p.angle);
            let at = f.place.apply(p.at);
            let (a, b) = (at + half, at - half);
            mine.push((p.kind != PadKind::Unplated, w.min(h), a.min(b), a.max(b)));
        }
    }
    mine
}

/// The holes in the drill files of a folder.
fn holes_in(folder: &Path) -> Vec<Hole> {
    let mut theirs: Vec<Hole> = Vec::new();
    for file in files(&[folder.to_owned()], |n| n.ends_with(".drl")) {
        let plated = !shown(&file).contains("NPTH");
        let (mut sizes, mut size) = (HashMap::new(), 0);
        for line in std::fs::read_to_string(&file).unwrap().lines() {
            if let Some((tool, d)) = line.split_once('C').filter(|_| line.starts_with('T')) {
                sizes.insert(tool.to_owned(), nm(d));
            } else if line.starts_with('T') {
                size = sizes.get(line).copied().unwrap_or(0);
            } else if let Some((a, b)) = line.split_once("G85") {
                let (a, b) = (place(a), place(b));
                theirs.push((plated, size, a.min(b), a.max(b)));
            } else if line.starts_with('X') {
                theirs.push((plated, size, place(line), place(line)));
            }
        }
    }
    theirs
}

/// A place such as `X12.5Y-3.0`.
fn place(text: &str) -> Point {
    let (x, y) = text[1..].split_once('Y').unwrap();
    Point::new(nm(x), -nm(y))
}

/// The files give hundredths of a millimetre for sizes and thousandths for places.
fn near(a: &Hole, b: &Hole) -> bool {
    a.0 == b.0
        && (a.1 - b.1).abs() < 1000
        && [a.2 - b.2, a.3 - b.3]
            .iter()
            .all(|d| d.x.abs() < 1100 && d.y.abs() < 1100)
}
