//! KiCad's demo projects, from `scripts/corpus.sh`.

use std::path::PathBuf;

use ecad_kicad::{load_board, load_schematic};
use ecad_model::{Board, Schematic};

pub struct Design {
    pub board: Board,
    pub schematic: Schematic,
}

impl Design {
    /// Opens a project by its path below the demos, without its ending.
    pub fn open(name: &str) -> Self {
        let home = std::env::var("HOME").unwrap();
        let root = std::env::var("ECAD_CORPUS").unwrap_or(format!("{home}/.cache/ecad-corpus"));
        let file = |ending: &str| PathBuf::from(format!("{root}/kicad/demos/{name}.{ending}"));
        Self {
            board: load_board(&file("kicad_pcb")).unwrap().board,
            schematic: load_schematic(&file("kicad_sch")).unwrap().schematic,
        }
    }
}
