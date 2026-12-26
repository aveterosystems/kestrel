//! Panels of real boards opened by KiCad: `kicad-cli pcb drc` and a Gerber export run on them, every copy keeps the
//! board's nets and footprints, and the checks find nothing in the panel that they do not find in the board itself.
//! Run with `cargo test --release -- --ignored` after `scripts/corpus.sh`.

use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    process::Command,
};

use ecad_panel::{Joins, Layout, panel, project};
use serde_json::Value;

const CLI: &str = "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli";

fn corpus() -> PathBuf {
    std::env::var_os("ECAD_CORPUS").map_or_else(
        || PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".cache/ecad-corpus"),
        PathBuf::from,
    )
}

/// What KiCad's checks find, by kind, errors and warnings alike.
/// The first finding of each kind comes with the count, as KiCad wrote it.
fn checks(board: &Path) -> BTreeMap<String, (usize, String)> {
    let report = board.with_extension("drc.json");
    let ran = Command::new(CLI)
        .args(["pcb", "drc", "--format", "json", "--severity-all", "-o"])
        .arg(&report)
        .arg(board)
        .output()
        .unwrap();
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    let report: Value = serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
    let mut out = BTreeMap::new();
    for list in ["violations", "unconnected_items", "schematic_parity"] {
        for found in report[list].as_array().into_iter().flatten() {
            let kind = found["type"].as_str().unwrap_or("?").to_owned();
            let entry: &mut (usize, String) = out.entry(kind).or_default();
            entry.0 += 1;
            if entry.1.is_empty() {
                entry.1 = found.to_string();
            }
        }
    }
    out
}

/// Copies a folder and everything in it.
fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            copy_folder(&path, &to.join(entry.file_name()));
        } else {
            std::fs::copy(&path, to.join(entry.file_name())).unwrap();
        }
    }
}

fn make(project_name: &str, board: &str, layout: &Layout, name: &str) {
    // The panel goes beside the board in a copy of its project, where KiCad finds the project's own libraries.
    let out = std::env::temp_dir().join(format!("ecad-panel-{}-{name}", std::process::id()));
    copy_folder(&corpus().join("kicad/demos").join(project_name), &out);
    let path = out.join(board);
    let source = std::fs::read(&path).unwrap();
    let loaded = ecad_kicad::load_board(&path).unwrap();
    let made = panel(&source, &loaded.board, layout).unwrap();
    println!("{name}: notes {:?}", made.notes);
    let panel_path = out.join(format!("{name}.kicad_pcb"));
    std::fs::write(&panel_path, &made.text).unwrap();
    let own = std::fs::read_to_string(path.with_extension("kicad_pro")).unwrap();
    std::fs::write(
        panel_path.with_extension("kicad_pro"),
        project(&own, made.copies).unwrap(),
    )
    .unwrap();

    // KiCad reads it, checks it and makes its Gerber files.
    let in_board = checks(&path);
    let in_panel = checks(&panel_path);
    let counts = |all: &BTreeMap<String, (usize, String)>| -> BTreeMap<String, usize> {
        all.iter().map(|(kind, (n, _))| (kind.clone(), *n)).collect()
    };
    println!("{name}: checks of the board {:?}", counts(&in_board));
    println!("{name}: checks of the panel {:?}", counts(&in_panel));
    let gerbers = out.join("gerbers");
    let plotted = Command::new(CLI)
        .args(["pcb", "export", "gerbers", "-o"])
        .arg(&gerbers)
        .arg(&panel_path)
        .output()
        .unwrap();
    assert!(plotted.status.success(), "{}", String::from_utf8_lossy(&plotted.stderr));
    let files = std::fs::read_dir(&gerbers).unwrap().count();
    println!("{name}: {files} Gerber files");
    assert!(files > 0);

    // Every copy has every footprint and every net of the board.
    let read = ecad_kicad::load_board(&panel_path).unwrap().board;
    let references = |b: &ecad_model::Board| -> Vec<String> {
        let mut all: Vec<String> = b.footprints.iter().map(|f| f.reference().to_owned()).collect();
        all.sort();
        all
    };
    let own_parts = references(&loaded.board);
    let panel_parts: Vec<String> = references(&read).into_iter().filter(|r| !r.is_empty()).collect();
    let mut expected: Vec<String> = own_parts.iter().flat_map(|r| vec![r.clone(); made.copies]).collect();
    expected.retain(|r| !r.is_empty());
    expected.sort();
    assert_eq!(panel_parts, expected);
    let nets: HashSet<String> = read.nets.iter().map(|n| n.name.to_string()).collect();
    let own_nets: Vec<String> = loaded
        .board
        .nets
        .iter()
        .map(|n| n.name.to_string())
        .filter(|n| !n.is_empty())
        .collect();
    for copy in 1..=made.copies {
        for net in &own_nets {
            assert!(nets.contains(&format!("Board_{copy}-{net}")), "Board_{copy}-{net}");
        }
    }
    println!(
        "{name}: {} copies, {} footprints of the board each, {} nets each, {} footprints in all",
        made.copies,
        own_parts.len(),
        own_nets.len(),
        read.footprints.len()
    );

    // Nothing is found in the panel that is not found in each copy of the board.
    for (kind, (count, first)) in &in_panel {
        let allowed = in_board.get(kind).map_or(0, |found| found.0) * made.copies;
        assert!(
            *count <= allowed,
            "{name}: {count} of {kind}, and {allowed} in the copies of the board: {first}"
        );
    }
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
#[ignore]
fn complex_hierarchy_with_mouse_bites() {
    make(
        "complex_hierarchy",
        "complex_hierarchy.kicad_pcb",
        &Layout::default(),
        "bites",
    );
}

#[test]
#[ignore]
fn complex_hierarchy_scored() {
    let layout = Layout {
        rows: 1,
        columns: 3,
        joins: Joins::VScore,
        ..Layout::default()
    };
    make("complex_hierarchy", "complex_hierarchy.kicad_pcb", &layout, "scored");
}

#[test]
#[ignore]
fn pic_programmer_with_mouse_bites() {
    let layout = Layout {
        rows: 3,
        columns: 1,
        ..Layout::default()
    };
    make("pic_programmer", "pic_programmer.kicad_pcb", &layout, "pic");
}
