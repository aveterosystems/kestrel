//! Says how whole the ground of boards is, and how long that took.
//!
//! `cargo run --release -p ecad-check --example ground -- <board>...`

use std::path::Path;
use std::time::Instant;

use ecad_check::ground::Ground;
use ecad_model::to_mm;

fn main() {
    for path in std::env::args().skip(1) {
        let board = match ecad_kicad::load_board(Path::new(&path)) {
            Ok(loaded) => loaded.board,
            Err(error) => {
                println!("{path}: {error}");
                continue;
            }
        };
        let started = Instant::now();
        let ground = Ground::of(&board);
        println!("{path}: {:.0?}", started.elapsed());
        ground.lines(&board).iter().for_each(|line| println!("  {line}"));
        let cut_off = ground.returns.iter().filter(|back| back.is_cut_off()).count();
        println!(
            "  {} cuts. {} nets go round: {:.1} mm further in all, {cut_off} have no way back at a place.",
            ground.cuts.len(),
            ground.returns.len(),
            to_mm(ground.extra()),
        );
    }
}
