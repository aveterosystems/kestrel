//! Prints the switching loops of boards with their inductance.
//! Run with `cargo run --release -p ecad-needs --example loops <board.kicad_pcb>...`.

use std::path::Path;
use std::time::Instant;

use ecad_kicad::{load_board, load_schematic};
use ecad_needs::{Corrections, find, merge, switching_loops};
use ecad_sim::{Control, Setup, loops::inductance};

fn main() {
    for path in std::env::args().skip(1) {
        println!("{path}");
        let path = Path::new(&path);
        let (Ok(board), Ok(schematic)) = (load_board(path), load_schematic(&path.with_extension("kicad_sch"))) else {
            println!("  can't be opened");
            continue;
        };
        let (board, schematic) = (board.board, schematic.schematic);
        let needs = merge(&find(&board, &schematic).needs, &Corrections::on(&board));
        for asked in switching_loops(&board, &needs) {
            let name = |part: usize| board.footprints[part].reference().to_owned();
            let switches: Vec<String> = asked.switches.iter().map(|s| name(s.part)).collect();
            let start = Instant::now();
            print!("  {}: ", switches.join(" and "));
            match inductance(&board, &Setup::default(), &asked, &Control::default()) {
                Ok(found) => {
                    print!(
                        "{:.2} nH ± {:.1} %, squares of {:.2} mm, {:.1} s;",
                        found.henries * 1e9,
                        found.error * 100.0,
                        found.square_mm,
                        start.elapsed().as_secs_f64()
                    );
                    for (capacitor, result) in asked.capacitors.iter().zip(&found.capacitors) {
                        let alone = result
                            .alone
                            .map_or("not joined".into(), |h| format!("{:.2} nH alone", h * 1e9));
                        print!(" {} {:.0} %, {alone};", name(capacitor.part), result.share * 100.0);
                    }
                    println!();
                }
                Err(why) => println!("{why:?}"),
            }
        }
    }
}
