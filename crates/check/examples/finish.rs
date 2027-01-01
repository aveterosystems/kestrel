//! What makes boards look unfinished: `cargo run --release -p ecad-check --example finish board.kicad_pcb …`
//! With `LINES=1` every line is shown, and else how many of each kind.

use ecad_check::finish::{Fault, unfinished};

fn main() {
    for path in std::env::args().skip(1) {
        let board = match ecad_kicad::load_board(std::path::Path::new(&path)) {
            Ok(loaded) => loaded.board,
            Err(why) => {
                println!("{path}: {why}");
                continue;
            }
        };
        let all = unfinished(&board, |_| true);
        let count = |is: fn(&Fault) -> bool| all.iter().filter(|one| is(&one.what)).count();
        println!(
            "{path}: {} parts, {} facing away, {} turned, {} out of line",
            board.footprints.len(),
            count(|what| matches!(what, Fault::Facing { .. })),
            count(|what| matches!(what, Fault::Turned { .. })),
            count(|what| matches!(what, Fault::OutOfLine { .. })),
        );
        if std::env::var_os("LINES").is_some() {
            all.iter().for_each(|one| println!("  {}", one.line(&board)));
        }
    }
}
