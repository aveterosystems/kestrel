//! Marks set here, read by KiCad from the saved board: both have to leave out the same parts.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    process::Command,
};

use ecad_edit::{Command as Edit, History, Item, Setting};
use ecad_fab::{Contents, ListChoice, Options, PartsList};
use ecad_model::{Board, Footprint};

use crate::exports;

/// A small one, and one with parts on both sides.
const BOARDS: [&str; 2] = ["stickhub/StickHub", "openair-max/One-Air-Max"];

#[test]
#[ignore = "needs KiCad and its demo boards"]
fn kicad_leaves_out_the_same_parts_for_each_mark() {
    for board in BOARDS {
        let path = exports::corpus().join("demos").join(board).with_extension("kicad_pcb");
        let loaded = ecad_kicad::load_board(&path).unwrap();
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kicad-marks").join(board);
        std::fs::create_dir_all(&folder).unwrap();
        let mut history = History::new(loaded.board.clone());
        // Every fifth part that is in both lists gets the first mark, the one after it the second, and so on.
        let plain = |f: &Footprint| {
            let flags = f.flags;
            !(flags.board_only || flags.not_in_bom || flags.not_in_positions || flags.do_not_fit)
        };
        let parts = (0..).zip(loaded.board.footprints.iter()).filter(|(_, f)| plain(f));
        let parts: Vec<Item> = parts.map(|(n, _)| Item::Footprint(n)).collect();
        let before = lists(history.board());
        for (n, to) in [
            Setting::DoNotFit(true),
            Setting::InPartsList(false),
            Setting::InPositions(false),
        ]
        .into_iter()
        .enumerate()
        {
            let items: Vec<Item> = parts.iter().skip(n).step_by(5).copied().collect();
            assert!(items.len() > 3, "{board} has too few parts");
            history.apply(&Edit::Set { items, to }).unwrap();
            let file = folder.join(format!("{n}.kicad_pcb"));
            let saved = ecad_kicad::write_board(&loaded, history.board()).unwrap();
            std::fs::write(&file, saved.to_bytes()).unwrap();
            let ours = lists(history.board());
            assert_ne!(ours, before);
            let theirs = [positions(&file), parts_list(&file)];
            println!(
                "{board}, mark {n}: {} positions, {} in the list",
                ours[0].len(),
                ours[1].len()
            );
            for (what, (ours, theirs)) in ["positions", "parts"].iter().zip(ours.iter().zip(&theirs)) {
                let apart: Vec<_> = ours.symmetric_difference(theirs).collect();
                assert!(apart.is_empty(), "{board}, mark {n}, {what}: {apart:?}");
            }
        }
    }
}

/// The parts in our position file, and those to buy.
fn lists(board: &Board) -> [BTreeSet<String>; 2] {
    let options = Options {
        contents: Contents {
            board: false,
            positions: true,
            parts: false,
            ..Contents::NONE
        },
        ..exports::options("")
    };
    let set = ecad_fab::make(board, &options);
    let file = set.files.iter().find(|f| f.name.ends_with("positions.csv")).unwrap();
    let choice = ListChoice {
        not_fitted: false,
        ..Default::default()
    };
    let lines = PartsList::new(board, &choice, None).lines;
    let bought = lines.into_iter().flat_map(|line| line.references);
    [first_column(file.text()), bought.collect()]
}

fn positions(board: &Path) -> BTreeSet<String> {
    let options = ["--exclude-dnp", "--format", "csv", "--units", "mm"];
    first_column(&std::fs::read_to_string(export(board, "pos", &options, "csv")).unwrap())
}

/// Those to place in the parts list inside an IPC-2581 file, the only list that KiCad makes of a board alone.
fn parts_list(board: &Path) -> BTreeSet<String> {
    let text = std::fs::read_to_string(export(board, "ipc2581", &[], "xml")).unwrap();
    let parts = text
        .lines()
        .filter(|l| l.contains("<RefDes ") && l.contains(r#"populate="true""#));
    let name = |line: &str| {
        line.split_once(r#"name=""#)
            .unwrap()
            .1
            .split_once('"')
            .unwrap()
            .0
            .to_owned()
    };
    // It makes up these names for parts that have none, which our lists leave out.
    parts.map(name).filter(|name| !name.starts_with("NOREF_")).collect()
}

fn export(board: &Path, what: &str, options: &[&str], ending: &str) -> PathBuf {
    let to = board.with_extension(ending);
    let run = Command::new(exports::kicad_cli())
        .args(["pcb", "export", what])
        .args(options)
        .arg("-o")
        .args([&to, board])
        .output()
        .expect("kicad-cli does not run");
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    to
}

fn first_column(csv: &str) -> BTreeSet<String> {
    let rows = csv.lines().skip(1).filter_map(|line| line.split(',').next());
    rows.map(|name| name.trim_matches('"').to_owned()).collect()
}
