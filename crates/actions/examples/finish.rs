//! What makes boards look unfinished: `cargo run --release -p ecad-actions --example finish board.kicad_pcb …`
//! With `LINES=1` every line is shown, and else how many of each kind.

use ecad_actions::finish::unfinished;
use ecad_check::finish::Fault;

fn main() {
    for path in std::env::args().skip(1) {
        let path = std::path::Path::new(&path);
        let board = match ecad_kicad::load_board(path) {
            Ok(loaded) => loaded.board,
            Err(why) => {
                println!("{}: {why}", path.display());
                continue;
            }
        };
        let drawn = ecad_kicad::load_schematic(&path.with_extension("kicad_sch"));
        let all = unfinished(&board, &drawn.map(|drawn| drawn.schematic).unwrap_or_default());
        let count = |is: fn(&Fault) -> bool| all.iter().filter(|one| is(&one.what)).count();
        println!(
            "{}: {} parts, {} facing away, {} turned, {} out of line",
            path.display(),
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
