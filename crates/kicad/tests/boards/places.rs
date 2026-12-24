//! Footprints against the position file.

use std::path::Path;

use ecad_kicad::LoadedBoard;
use ecad_model::*;

use crate::common::nm;
use crate::{compare, differ};

#[test]
#[ignore = "needs the corpus and KiCad"]
fn footprints_are_where_kicad_says() {
    let export = [
        "pos", "--format", "csv", "--units", "mm", "--side", "both", "-o", "{}/a.csv",
    ];
    compare(&export, &["c4_motherboard"], compare_places);
}

fn compare_places(loaded: &LoadedBoard, folder: &Path) -> Vec<String> {
    let mut mine: Vec<_> = loaded
        .board
        .footprints
        .iter()
        .filter(|f| !f.flags.not_in_positions)
        .map(|f| {
            let turned = (f.place.angle * 1e3).round() as i64;
            let side = if f.side == Side::Bottom { "bottom" } else { "top" };
            let name = f.library.split_once(':').map_or(&*f.library, |(_, n)| n);
            let plain = |s: &str| s.replace(['"', '\n'], "");
            (
                plain(f.reference()),
                plain(f.value()),
                name.to_owned(),
                f.place.at,
                turned.rem_euclid(360_000),
                side,
            )
        })
        .collect();
    let theirs = rows(&folder.join("a.csv"));
    let mut theirs: Vec<_> = theirs
        .iter()
        .map(|r| {
            let turned = (r[5].parse::<f64>().unwrap() * 1e3).round() as i64;
            let side = if r[6] == "bottom" { "bottom" } else { "top" };
            (
                r[0].clone(),
                r[1].clone(),
                r[2].clone(),
                Point::new(nm(&r[3]), -nm(&r[4])),
                turned.rem_euclid(360_000),
                side,
            )
        })
        .collect();
    let mut wrong = Vec::new();
    differ(&mut mine, &mut theirs, "footprints", &mut |w| wrong.push(w));
    wrong
}

/// The lines of a CSV file without its first, cut into fields.
fn rows(path: &Path) -> Vec<Vec<String>> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut rows = vec![vec![String::new()]];
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => rows.last_mut().unwrap().push(String::new()),
            '\n' if !quoted => rows.push(vec![String::new()]),
            c => rows.last_mut().unwrap().last_mut().unwrap().push(c),
        }
    }
    rows.retain(|r| r.len() > 1);
    rows.remove(0);
    rows
}
