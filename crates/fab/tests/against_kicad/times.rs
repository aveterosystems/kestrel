//! How long the whole set takes.

use std::path::Path;
use std::time::Instant;

use ecad_fab::{Options, Target, export, make};
use ecad_model::{LayerId, LayerSet};

use crate::exports;

/// Prints the best of five runs, into a folder, with what each layer takes on its own.
#[test]
#[ignore = "takes times, for a quiet machine"]
fn how_long_a_set_takes() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("times");
    for board in exports::all() {
        let Ok(loaded) = ecad_kicad::load_board(&board.board()) else {
            continue;
        };
        let file = std::fs::read_to_string(board.board()).unwrap();
        let options = exports::options(&file);
        let best = |run: &dyn Fn()| {
            let times = (0..5).map(|_| {
                let start = Instant::now();
                run();
                start.elapsed()
            });
            times.min().unwrap()
        };
        let whole = best(&|| {
            export(&loaded.board, &options, &Target::Folder(folder.clone())).unwrap();
        });
        let read = best(&|| drop(ecad_kicad::load_board(&board.board())));
        println!("{}: {whole:.1?}, and {read:.1?} to read the board", board.name);
        for (i, layer) in loaded.board.layers.iter().enumerate() {
            let mut layers = LayerSet::default();
            layers.insert(LayerId(i as u8));
            let one = Options {
                layers,
                ..options.clone()
            };
            println!("  {:<12} {:.1?}", layer.name, best(&|| drop(make(&loaded.board, &one))));
        }
    }
}
