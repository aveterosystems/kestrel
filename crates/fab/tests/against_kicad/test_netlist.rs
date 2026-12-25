//! The netlist for testing the bare board, line by line.

use ecad_fab::{Contents, Options};

use crate::exports;

#[test]
#[ignore = "needs KiCad and its demo boards"]
fn test_netlists_are_the_same() {
    let (mut boards, mut lines, mut wrong) = (0, 0, vec![]);
    for export in exports::all() {
        let Ok(loaded) = ecad_kicad::load_board(&export.board()) else {
            continue;
        };
        let Some(theirs) = export.made("ipcd356", &[], "board.d356") else {
            continue;
        };
        let theirs = std::fs::read_to_string(theirs).unwrap();
        let file = std::fs::read_to_string(export.board()).unwrap();
        let options = Options {
            contents: Contents {
                test_netlist: true,
                ..Contents::NONE
            },
            origin: exports::drill_origin(&file),
            ..exports::options(&file)
        };
        let set = ecad_fab::make(&loaded.board, &options);
        let ours = set.files.iter().find(|f| f.name.ends_with(".d356")).unwrap().text();
        if let Some(folder) = std::env::var_os("DUMP") {
            std::fs::write(
                std::path::Path::new(&folder).join(format!("{}.d356", export.name)),
                ours,
            )
            .unwrap();
        }
        boards += 1;
        lines += theirs.lines().count();
        let differ: Vec<_> = ours.lines().zip(theirs.lines()).filter(|(a, b)| a != b).collect();
        if !differ.is_empty() || ours.lines().count() != theirs.lines().count() {
            let count = (ours.lines().count(), theirs.lines().count());
            wrong.push(format!(
                "{}: {} lines differ, {count:?}, first {:?}",
                export.name,
                differ.len(),
                differ.first()
            ));
        }
    }
    println!("{boards} boards, {lines} lines");
    assert!(wrong.is_empty(), "{} boards differ: {wrong:#?}", wrong.len());
}
