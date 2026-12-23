//! Boards for the tests, by way of the real KiCad reader.

use std::{
    path::Path,
    sync::atomic::{AtomicU32, Ordering},
};

use ecad_model::Board;

pub fn read(path: &Path) -> Board {
    ecad_kicad::load_board(path).expect("a KiCad board").board
}

#[allow(dead_code)]
pub fn parse_board(text: &str) -> Board {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let name = format!(
        "ecad-render-{}-{}.kicad_pcb",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let path = std::env::temp_dir().join(name);
    std::fs::write(&path, text).expect("a file for the test");
    let board = read(&path);
    std::fs::remove_file(&path).expect("the file to go again");
    board
}
