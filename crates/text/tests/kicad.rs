//! What the texts of a small board say, beside what KiCad says.

use std::path::{Path, PathBuf};
use std::process::Command;

use ecad_model::{Board, Footprint, Text};
use ecad_text::fill_in;

/// What KiCad 10.0.0 draws for `variables.kicad_pcb`, in the order of the file.
const SAYS: [&str; 21] = [
    "/A/B",
    "$/",
    "~{A/B}",
    "A{slash}B, A{slash}B, {slash}r, c{slash}1",
    "F.Silkscreen",
    "xy",
    "literal: ${TITLE} ${DRC_ERROR no error}",
    "${NOBODY}A{slash}B",
    "${NOBODY {slash}r}",
    "v/1 v/1",
    "/x{slash}y",
    "m/2",
    "na{slash}me",
    "v/1+A{slash}B",
    "U1 v/1",
    "/x{slash}y x{slash}y p{slash}f",
    "${NET_NAME(7)}",
    "m/2 ${mpn}",
    "lib",
    "v/1+A{slash}B",
    "m/2",
];

fn file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/variables.kicad_pcb")
}

#[test]
fn variables_say_what_they_do_in_kicad() {
    let board = ecad_kicad::load_board(&file()).unwrap().board;
    let of_part =
        |part: &Footprint| -> Vec<String> { part.texts.iter().map(|t| says(t, Some(part), &board)).collect() };
    let mut ours: Vec<String> = board.texts.iter().map(|t| says(t, None, &board)).collect();
    ours.extend(board.footprints.iter().flat_map(|f| of_part(f)));
    assert_eq!(ours, SAYS);
}

fn says(text: &Text, part: Option<&Footprint>, board: &Board) -> String {
    fill_in(&text.text, text.layer, part, board).text
}

#[test]
fn a_field_that_holds_itself_ends() {
    let board = ecad_kicad::load_board(&file()).unwrap().board;
    let mut part = Footprint::clone(&board.footprints[0]);
    for property in &mut part.properties {
        property.value = "${Both}${MPN}".repeat(1000).into();
    }
    assert!(says(&part.texts[3], Some(&part), &board).len() < 1 << 20);
}

#[test]
#[ignore = "needs kicad-cli, whose place $KICAD_CLI can give"]
fn kicad_still_says_so() {
    let folder = std::env::temp_dir().join(format!("ecad-text-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (board, svg) = (folder.join("variables.kicad_pcb"), folder.join("out.svg"));
    // KiCad may write beside a board, so it only sees a copy.
    std::fs::copy(file(), &board).unwrap();
    let run = Command::new(std::env::var_os("KICAD_CLI").unwrap_or("kicad-cli".into()))
        .args([
            "pcb",
            "export",
            "svg",
            "--mode-single",
            "-l",
            "F.SilkS",
            "--exclude-drawing-sheet",
        ])
        .arg("-o")
        .args([&svg, &board])
        .output()
        .expect("kicad-cli does not run");
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let drawn = std::fs::read_to_string(&svg).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    // The first one describes the picture.
    let theirs = drawn.split("<desc>").skip(2).filter_map(|s| s.split("</desc>").next());
    assert_eq!(theirs.collect::<Vec<_>>(), SAYS);
}
