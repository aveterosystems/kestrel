//! What KiCad's own program makes of boards once their silkscreen is written. Needs KiCad and the corpus:
//! `cargo test --release -p ecad-actions --test silkscreen_kicad -- --ignored --nocapture`. `BOARDS=<file>,<file>` looks
//! at boards of your own, which stay as they are, and `OUT=<folder>` keeps what comes out.

#[path = "../../check/tests/boards/mod.rs"]
mod boards;
#[path = "../../route/tests/kicad_trial/mod.rs"]
mod kicad_trial;

use std::path::{Path, PathBuf};

use ecad_actions::{Draft, Start, Watch, find};
use ecad_edit::History;
use ecad_kicad::load_schematic;
use ecad_model::Board;
use kicad_trial::{Trial, faults, new_faults, resaved_by_kicad};
use serde_json::json;

const BOARDS: [&str; 6] = [
    "ecc83/ecc83-pp",
    "interf_u/interf_u",
    "pic_programmer/pic_programmer",
    "stickhub/StickHub",
    "cm5_minima/CM5_MINIMA_3",
    "video/video",
];

/// The board with its silkscreen written, and what was said of it.
fn written(trial: &Trial, board: &Board) -> Result<(Board, String), String> {
    let sheets = load_schematic(&trial.path.with_extension("kicad_sch"));
    let start = Start {
        board: board.clone(),
        settings: trial.settings.clone(),
        schematic: sheets.map(|loaded| loaded.schematic).unwrap_or_default(),
        ..Start::default()
    };
    let mut draft = Draft::new(start).unwrap();
    let done = draft.take(find("place_names").unwrap(), &json!({}), Watch::default())?;
    let mut history = History::new(board.clone());
    for command in draft.commands() {
        history.apply(&command).unwrap();
    }
    Ok((
        history.board().clone(),
        [&[done.said], &done.left[..]].concat().join("\n  "),
    ))
}

fn paths() -> Vec<PathBuf> {
    let demo = |name: &str| boards::corpus().join("kicad/demos").join(format!("{name}.kicad_pcb"));
    match std::env::var("BOARDS") {
        Ok(own) => own.split(',').map(PathBuf::from).collect(),
        Err(_) => BOARDS.into_iter().map(demo).collect(),
    }
}

fn keep(file: &Path, name: &Path) {
    let Some(out) = std::env::var_os("OUT") else { return };
    let folder = PathBuf::from(out);
    std::fs::create_dir_all(&folder).unwrap();
    for ending in ["kicad_pcb", "kicad_pro"] {
        let to = folder.join(name.with_extension(ending).file_name().unwrap());
        let _ = std::fs::copy(file.with_extension(ending), to);
    }
}

#[test]
#[ignore = "needs KiCad and the corpus"]
fn kicad_finds_nothing_new_and_keeps_what_is_ours() {
    for path in paths() {
        let trial = Trial::read(&path);
        let started = std::time::Instant::now();
        let (board, said) = written(&trial, &trial.loaded.board).unwrap();
        println!("{}: {:.1} s\n  {said}", path.display(), started.elapsed().as_secs_f64());
        for (at, _) in board.markings.iter() {
            let text = board.texts.iter().find(|text| text.src == Some(*at)).unwrap();
            println!(
                "    {:?} at {:.2} {:.2}",
                text.text,
                text.at.x as f64 / 1e6,
                text.at.y as f64 / 1e6
            );
        }
        let before = faults(&trial.save(&trial.loaded.board, "before"));
        let file = trial.save(&board, "after");
        keep(&file, &path);
        let after = faults(&file);
        let more = new_faults(&before, &after);
        assert!(more.is_empty(), "{}: {more:?}", path.display());
        // KiCad keeps the uuids, so they are still known as ours and nothing is left to do.
        // The copy has no project file, which is where the variables are.
        let again = Board {
            variables: board.variables.clone(),
            ..resaved_by_kicad(&file)
        };
        assert_eq!(again.markings.len(), board.markings.len());
        match written(&trial, &again) {
            Err(said) => assert!(
                said.starts_with("The silkscreen is clear") || said.starts_with("Nothing to improve"),
                "{said}"
            ),
            // Another look at a crowded board can find room for one more.
            Ok((_, more)) => assert!(said.contains("No room"), "{more}"),
        }
    }
}
