//! Positions of parts, in both layouts.

use std::collections::BTreeSet;

use ecad_model::{Board, Footprint};

use crate::exports::{self, Export};

type Row = Vec<String>;

#[test]
#[ignore = "needs KiCad and its demo boards"]
fn positions_are_the_same() {
    let (mut boards, mut parts, mut wrong) = (0, 0, vec![]);
    for export in exports::all() {
        let Ok(loaded) = ecad_kicad::load_board(&export.board()) else {
            continue;
        };
        boards += 1;
        let (rows, differ) = compare(&export, &loaded.board);
        parts += rows;
        wrong.extend(differ);
    }
    println!("{boards} boards, {parts} rows");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Our position files of a board beside KiCad's: how many rows ours have, and what differs.
pub fn compare(export: &Export, board: &Board) -> (usize, Vec<String>) {
    let set = exports::ours(export, board, &exports::options());
    let left_out = not_fitted(board);
    let (mut parts, mut wrong) = (0, vec![]);
    for (ending, file, read) in [
        (".csv", "pos.csv", csv as fn(&str) -> Vec<Row>),
        (".pos", "pos.pos", columns),
    ] {
        let ours = set
            .files
            .iter()
            .find(|f| f.name.ends_with(&format!("positions{ending}")));
        let ours = read(ours.unwrap().text());
        let Ok(theirs) = std::fs::read_to_string(export.folder.join(file)) else {
            println!("{}: KiCad has no {file}", export.name);
            continue;
        };
        let mut theirs = read(&theirs);
        theirs.retain(|r| !left_out.contains(&[r[0].clone(), r[2].clone()]));
        parts += ours.len();
        let extra: Vec<_> = ours.iter().filter(|r| !theirs.iter().any(|t| same(r, t))).collect();
        let missing: Vec<_> = theirs.iter().filter(|r| !ours.iter().any(|t| same(r, t))).collect();
        if !extra.is_empty() || !missing.is_empty() || ours.len() != theirs.len() {
            let (a, b) = (extra.first(), missing.first());
            wrong.push(format!(
                "{} {file}: {} {a:?}, {} {b:?}",
                export.name,
                extra.len(),
                missing.len()
            ));
        }
    }
    (parts, wrong)
}

/// KiCad lists these unless it is told not to. We never do.
fn not_fitted(board: &Board) -> BTreeSet<[String; 2]> {
    let parts = board.footprints.iter().filter(|f| f.flags.do_not_fit);
    let package = |f: &Footprint| f.library.rsplit(':').next().unwrap_or("").to_owned();
    parts.map(|f| [f.reference().replace(' ', "_"), package(f)]).collect()
}

/// Numbers may differ in their last figure, and half a turn is written as 180 or -180.
fn same(a: &Row, b: &Row) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .enumerate()
            .all(|(i, (a, b))| match (a.parse::<f64>(), b.parse::<f64>()) {
                (Ok(a), Ok(b)) if i == 5 => ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs() < 2e-4,
                (Ok(a), Ok(b)) if i > 2 => (a - b).abs() < 2e-4,
                _ => a == b,
            })
}

fn csv(text: &str) -> Vec<Row> {
    let row = |line: &str| {
        let (mut fields, mut quoted) = (vec![String::new()], false);
        for c in line.chars() {
            match c {
                '"' => quoted = !quoted,
                ',' if !quoted => fields.push(String::new()),
                _ => fields.last_mut().unwrap().push(c),
            }
        }
        fields
    };
    text.lines().skip(1).map(row).collect()
}

fn columns(text: &str) -> Vec<Row> {
    let rows = text.lines().filter(|l| !l.starts_with('#') && !l.is_empty());
    rows.map(|l| l.split_whitespace().map(str::to_owned).collect())
        .collect()
}
