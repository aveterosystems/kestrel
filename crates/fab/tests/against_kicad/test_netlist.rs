//! The netlist for testing the bare board, line by line.

use ecad_fab::{Contents, Options};
use ecad_model::Board;

use crate::exports::{self, Export};

#[test]
#[ignore = "needs KiCad and its demo boards"]
fn test_netlists_are_the_same() {
    let (mut boards, mut lines, mut wrong) = (0, 0, vec![]);
    for export in exports::all() {
        let Ok(loaded) = ecad_kicad::load_board(&export.board()) else {
            continue;
        };
        let Some((count, differ)) = compare(&export, &loaded.board) else {
            continue;
        };
        boards += 1;
        lines += count;
        wrong.extend(differ);
    }
    println!("{boards} boards, {lines} lines");
    assert!(wrong.is_empty(), "{} boards differ: {wrong:#?}", wrong.len());
}

/// Our netlist of a board beside KiCad's: how many lines KiCad's has, and what differs. `None` when KiCad made none.
pub fn compare(export: &Export, board: &Board) -> Option<(usize, Option<String>)> {
    let theirs = export.made("ipcd356", &[], "board.d356")?;
    let theirs = std::fs::read_to_string(theirs).unwrap();
    let file = std::fs::read_to_string(export.board()).unwrap();
    let options = Options {
        contents: Contents {
            test_netlist: true,
            ..Contents::NONE
        },
        origin: exports::drill_origin(&file),
        ..exports::options()
    };
    let set = ecad_fab::make(board, &options);
    let ours = set.files.iter().find(|f| f.name.ends_with(".d356")).unwrap().text();
    if let Some(folder) = std::env::var_os("DUMP") {
        std::fs::write(
            std::path::Path::new(&folder).join(format!("{}.d356", export.name)),
            ours,
        )
        .unwrap();
    }
    let differ: Vec<_> = ours.lines().zip(theirs.lines()).filter(|(a, b)| a != b).collect();
    let count = (ours.lines().count(), theirs.lines().count());
    let is_same = differ.is_empty() && count.0 == count.1;
    let wrong = format!(
        "{}: {} lines differ, {count:?}, first {:?}",
        export.name,
        differ.len(),
        differ.first()
    );
    Some((count.1, (!is_same).then_some(wrong)))
}
