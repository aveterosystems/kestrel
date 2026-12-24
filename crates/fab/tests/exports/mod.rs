//! What KiCad's own program makes of its demo and test boards, kept from one run to the next.
#![allow(dead_code)]

use std::path::PathBuf;

use ecad_fab::{Options, Program};
use ecad_model::{Board, Layer};

pub struct Export {
    pub name: String,
    pub folder: PathBuf,
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("kicad-fab")
}

/// Every finished export whose name holds `BOARD`.
pub fn all() -> Vec<Export> {
    let wanted = std::env::var("BOARD").unwrap_or_default();
    let mut out: Vec<Export> = std::fs::read_dir(root())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.join("done").exists())
        .map(|folder| Export {
            name: folder.file_name().unwrap().to_string_lossy().into_owned(),
            folder,
        })
        .filter(|e| wanted.split(',').any(|w| e.name.contains(w)))
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

impl Export {
    pub fn board(&self) -> PathBuf {
        self.folder.join("board.kicad_pcb")
    }

    /// KiCad names a file after what the user calls the layer.
    pub fn gerber(&self, layer: &Layer) -> Option<String> {
        let titled = layer.title.as_ref().map(|t| t.replace(['.', '/', '\\', ':'], "_"));
        let names = titled
            .into_iter()
            .chain([friendly(layer), layer.name.replace('.', "_")]);
        names
            .map(|n| self.folder.join(format!("gerbers/board-{n}.gbr")))
            .find_map(|p| std::fs::read_to_string(p).ok())
    }
}

pub fn options(_board: &Board) -> Options {
    let program = Program {
        vendor: "Test".into(),
        name: "Test".into(),
        version: "1".into(),
    };
    Options::new("board", program)
}

pub fn file_name(layer: &Layer) -> String {
    format!("board-{}.gbr", friendly(layer))
}

fn friendly(layer: &Layer) -> String {
    let long = [("SilkS", "Silkscreen"), ("CrtYd", "Courtyard"), ("Adhes", "Adhesive")];
    let short = match &*layer.name {
        "Dwgs.User" => "User_Drawings",
        "Cmts.User" => "User_Comments",
        "Eco1.User" => "User_Eco1",
        "Eco2.User" => "User_Eco2",
        name => name,
    };
    long.iter()
        .fold(short.replace('.', "_"), |n, (from, to)| n.replace(from, to))
}
