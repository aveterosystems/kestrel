//! A board of the corpus, filled and saved as the app does, and what KiCad's own program finds in it.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command as Run;
use std::sync::Arc;

use super::boards::{corpus, draw};
use ecad_edit::{Command, History};
use ecad_kicad::{LoadedBoard, load_board, load_settings, write_board};
use ecad_model::*;
use ecad_rules::{ItemId, Rules};

/// Boards of the demos with pads, vias and tracks.
const BOARDS: [&str; 5] = [
    "pic_programmer/pic_programmer.kicad_pcb",
    "video/video.kicad_pcb",
    "kit-dev-coldfire-xilinx_5213/kit-dev-coldfire-xilinx_5213.kicad_pcb",
    "interf_u/interf_u.kicad_pcb",
    "complex_hierarchy/complex_hierarchy.kicad_pcb",
];

/// A board of the corpus, read with its settings.
pub struct Trial {
    pub path: PathBuf,
    pub loaded: LoadedBoard,
    pub settings: DesignSettings,
    pub folder: PathBuf,
}

impl Trial {
    pub fn all() -> Vec<Self> {
        let only = std::env::var("ROUTE_BOARD").unwrap_or_default();
        let wanted = BOARDS.iter().filter(|b| b.contains(&only));
        wanted
            .map(|b| Self::read(&corpus().join("kicad/demos").join(b)))
            .collect()
    }

    pub fn read(path: &Path) -> Self {
        let loaded = load_board(path).unwrap();
        let settings = load_settings(path, &loaded).unwrap();
        let name = path.file_stem().unwrap().to_string_lossy();
        // Tests run side by side, and each empties its own folder.
        let test = std::thread::current().id();
        let folder = std::env::temp_dir().join(format!("ecad-route-checks-{}-{test:?}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        Self {
            path: path.to_owned(),
            loaded,
            settings,
            folder,
        }
    }

    /// The board after a command, as one step.
    pub fn after(&self, command: &Command) -> Board {
        let mut history = History::new(self.loaded.board.clone());
        history.apply(command).unwrap();
        history.board().clone()
    }

    /// Fills the areas of a board as the app does, saves it beside the project's settings and gives the file.
    pub fn save(&self, board: &Board, name: &str) -> PathBuf {
        let board = self.filled(board);
        let path = self.folder.join(name).with_extension("kicad_pcb");
        std::fs::write(&path, write_board(&self.loaded, &board).unwrap().to_bytes()).unwrap();
        for other in ["kicad_pro", "kicad_dru"] {
            let from = self.path.with_extension(other);
            if from.exists() {
                std::fs::copy(from, path.with_extension(other)).unwrap();
            }
        }
        path
    }
}

impl Trial {
    /// The board with its areas filled as the app fills them.
    pub fn filled(&self, board: &Board) -> Board {
        let rules = Rules::new(board, &self.settings, draw);
        let filled = ecad_fill::fill(rules, &Default::default()).unwrap();
        let mut board = board.clone();
        for (n, zone) in Arc::make_mut(&mut board.zones).iter_mut().enumerate() {
            Arc::make_mut(zone).fills = filled.fills(ItemId::Zone(n as u32));
        }
        board
    }
}

impl Drop for Trial {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn kicad_cli() -> PathBuf {
    let usual = || "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli".into();
    std::env::var_os("KICAD_CLI").map_or_else(usual, PathBuf::from)
}

/// How often KiCad's design rule check finds each kind of fault, of every severity.
pub fn faults(board: &Path) -> BTreeMap<String, usize> {
    let report = board.with_extension("json");
    let run = Run::new(kicad_cli())
        .args(["pcb", "drc", "--format", "json", "--severity-all", "-o"])
        .arg(&report)
        .arg(board)
        .output()
        .unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let text = std::fs::read_to_string(report).unwrap();
    let mut found = BTreeMap::new();
    for kind in text.split("\"type\": \"").skip(1) {
        *found.entry(kind.split('"').next().unwrap().to_owned()).or_default() += 1;
    }
    found
}

/// About where KiCad stops counting one kind. Past it the same board gives one more or less from run to run.
const MOST: usize = 499;

/// The kinds of fault that KiCad finds more often in the second report.
pub fn new_faults(before: &BTreeMap<String, usize>, after: &BTreeMap<String, usize>) -> Vec<String> {
    let more = after
        .iter()
        .filter(|(kind, n)| before.get(*kind).copied().unwrap_or(0) < (**n).min(MOST));
    more.map(|(kind, n)| format!("{kind}: {} -> {n}", before.get(kind).copied().unwrap_or(0)))
        .collect()
}

/// The board as KiCad writes it again after reading it.
pub fn resaved_by_kicad(board: &Path) -> Board {
    let copy = board.with_file_name("resaved.kicad_pcb");
    std::fs::copy(board, &copy).unwrap();
    let run = Run::new(kicad_cli())
        .args(["pcb", "upgrade", "--force"])
        .arg(&copy)
        .output()
        .unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    load_board(&copy).unwrap().board
}
