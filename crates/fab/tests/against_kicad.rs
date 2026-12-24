//! Every file beside the one KiCad makes of the same board, layer by layer and hole by hole.
//!
//! Run with `cargo test --release -p ecad-fab --test against_kicad -- --ignored --nocapture`. `BOARD`
//! picks the boards whose name holds it.

mod exports;
mod reader;

use std::collections::BTreeMap;
use std::time::Instant;

use reader::{areas, gerber};

#[test]
#[ignore = "needs KiCad and its demo boards"]
fn gerbers_show_the_same() {
    let mut worst: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for export in exports::all() {
        let loaded = match ecad_kicad::load_board(&export.board()) {
            Ok(l) => l,
            Err(e) => {
                println!("{}: {e}", export.name);
                continue;
            }
        };
        let options = exports::options(&loaded.board);
        let start = Instant::now();
        let set = ecad_fab::make(&loaded.board, &options);
        println!("== {} {:.2?}", export.name, start.elapsed());
        for layer in loaded.board.layers.iter() {
            let Some(theirs) = export.gerber(layer) else {
                println!("  no {} of KiCad's", layer.name);
                continue;
            };
            let Some(ours) = set.files.iter().find(|f| f.name == exports::file_name(layer)) else {
                println!("  no {}", layer.name);
                continue;
            };
            let start = Instant::now();
            let (a, b) = (gerber::read(&ours.contents), gerber::read(&theirs));
            let d = areas::difference(&a.area, &b.area);
            if start.elapsed().as_secs() > 5 {
                println!("  {} took {:.0?} to compare", layer.name, start.elapsed());
            }
            let count = worst.entry(format!("{:?}", layer.kind)).or_default();
            count.0 += 1;
            if d.distance > 5.0 {
                count.1 += 1;
                println!(
                    "  {:<12} {:.4}% {:.4} mm² {:.1} µm at {:.3},{:.3}",
                    layer.name,
                    d.share * 100.0,
                    d.area,
                    d.distance,
                    d.at.0,
                    d.at.1
                );
            }
            for fault in a.faults.iter().take(3) {
                println!(
                    "  {:<12} FAULT {fault} (of {}, KiCad's {})",
                    layer.name,
                    a.faults.len(),
                    b.faults.len()
                );
            }
        }
    }
    println!("{worst:#?}");
}
