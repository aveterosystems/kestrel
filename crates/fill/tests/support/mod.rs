//! Boards that KiCad has filled, and how close our own filling comes.
//!
//! - `settings`: what the board model leaves out, from the file itself
//! - `rules`: clearances from net classes and the items' own settings
//! - `compare`: how far two fills are apart
//! - `faults`: what KiCad's own checks say about our copper
//! - `holes`: bare holes that KiCad 10.0.0 pours over
//! - `spacing`: how close copper really is to everything else
#![allow(dead_code)]

pub mod compare;
pub mod faults;
pub mod holes;
pub mod rules;
pub mod settings;
pub mod spacing;
#[path = "../../../render/src/text/mod.rs"]
#[allow(clippy::all, unused)]
pub mod stroke_font;

use std::path::{Path, PathBuf};
use std::process::Command;

use ecad_fill::{AreaId, Control, Filled, Job, Settings, Strokes, fill};
use ecad_kicad::load_board;
use ecad_model::{Board, Footprint, Text, Zone};

pub fn kicad() -> String {
    std::env::var("KICAD_CLI").unwrap_or_else(|_| "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli".into())
}

pub fn corpus() -> PathBuf {
    let set = std::env::var_os("ECAD_CORPUS").map(PathBuf::from);
    set.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()).join(".cache/ecad-corpus"))
}

/// Every board with areas, as KiCad 10.0.0 has filled and saved it.
///
/// The copies are made on the first use, which takes KiCad about half an hour. Set `ECAD_BOARD` to
/// a part of a path to look at fewer, and `ECAD_REFILLED` to look in another folder.
pub fn refilled_boards() -> Vec<PathBuf> {
    if let Some(root) = std::env::var_os("ECAD_REFILLED") {
        return wanted(&PathBuf::from(root));
    }
    let root = corpus().join("refilled-10.0.0");
    for (from, to) in [("kicad/demos", "demos"), ("kicad/qa/data/pcbnew", "qa")] {
        if !root.join(to).exists() {
            std::fs::create_dir_all(&root).unwrap();
            let copied = Command::new("cp")
                .arg("-R")
                .arg(corpus().join(from))
                .arg(root.join(to))
                .status();
            assert!(copied.unwrap().success());
            for board in boards_in(&root.join(to)) {
                refill_by_kicad(&board);
            }
        }
    }
    wanted(&root)
}

fn wanted(root: &Path) -> Vec<PathBuf> {
    let part = std::env::var("ECAD_BOARD").unwrap_or_default();
    let mut boards = boards_in(root);
    boards.retain(|b| b.to_string_lossy().contains(&part));
    boards
}

/// Fills a board with KiCad, in place, and leaves its report of the rules beside it.
pub fn refill_by_kicad(board: &Path) {
    let report = board.with_extension("drc.json");
    let args = ["pcb", "drc", "--refill-zones", "--save-board", "--format", "json", "-o"];
    let run = Command::new(kicad()).args(args).arg(&report).arg(board).output();
    let run = run.unwrap();
    // A few boards are damaged on purpose, and are then compared as they are.
    println!("{}: {}", board.display(), run.status);
}

fn boards_in(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(boards_in(&path));
        } else if path.extension().is_some_and(|e| e == "kicad_pcb") {
            let text = std::fs::read(&path).unwrap();
            if text.windows(5).any(|w| w == b"(zone") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// A board with everything a fill needs.
pub struct Case {
    pub board: Board,
    pub settings: Settings,
    pub rules: rules::Rules,
}

impl Case {
    pub fn read(path: &Path) -> Option<Self> {
        let loaded = load_board(path).ok()?;
        Some(Self {
            settings: settings::read(&loaded, path),
            rules: rules::Rules::new(&loaded.board),
            board: loaded.board,
        })
    }

    pub fn zone(&self, id: AreaId) -> &Zone {
        match id.footprint {
            None => &self.board.zones[id.index as usize],
            Some(f) => &self.board.footprints[f as usize].zones[id.index as usize],
        }
    }

    pub fn job<T>(&self, work: impl FnOnce(&Job) -> T) -> T {
        let clearance = |ask: &ecad_fill::Ask| self.rules.clearance(&self.board, ask);
        let strokes = |text: &Text, footprint: Option<&Footprint>| self.strokes(text, footprint);
        work(&Job {
            board: &self.board,
            settings: &self.settings,
            clearance: &clearance,
            largest: self.rules.largest,
            strokes: &strokes,
        })
    }

    pub fn fill(&self) -> Filled {
        self.job(|job| fill(job, &Control::default()).unwrap())
    }

    fn strokes(&self, text: &Text, footprint: Option<&Footprint>) -> Strokes {
        if text.outlines.is_some() {
            return Strokes::default();
        }
        let words = stroke_font::resolve(&text.text, text.layer, footprint, &self.board);
        let lines = stroke_font::strokes(&words, &text.style).into_iter();
        Strokes {
            lines: lines
                .map(|line| line.into_iter().map(|p| stroke_font::place(text, p)).collect())
                .collect(),
            pen: stroke_font::pen(&text.style),
        }
    }
}
