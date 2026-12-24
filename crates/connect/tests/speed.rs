//! How long it takes, on the two largest boards. Prints figures and checks nothing.
//!
//! `cargo test --release -p ecad-connect --test speed -- --ignored --nocapture`

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use ecad_connect::Connectivity;
use ecad_model::*;

fn middle(mut times: Vec<Duration>) -> (Duration, Duration) {
    times.sort();
    (times[times.len() / 2], times[times.len() - 1])
}

#[test]
#[ignore = "only prints times, and needs the corpus"]
fn times() {
    for name in ["jetson-agx-thor-baseboard", "vme-wren"] {
        let board = common::load(&format!("demos/{name}/{name}.kicad_pcb")).board;
        let time = |work: &mut dyn FnMut()| {
            let start = Instant::now();
            work();
            start.elapsed()
        };
        let whole = middle((0..9).map(|_| time(&mut || drop(Connectivity::new(&board)))).collect());
        let mut state = Connectivity::new(&board);
        let fixed = board.footprints.iter().map(|part| part.pads.len()).sum::<usize>();
        println!(
            "{name}: {} tracks, {} vias, {fixed} pads, {} missing. Whole: {:.1?}, worst {:.1?}",
            board.tracks.len(),
            board.vias.len(),
            state.missing(),
            whole.0,
            whole.1,
        );

        let copied = middle((0..9).map(|_| time(&mut || drop(state.clone()))).collect());
        println!("  copying the state: {:.1?}, worst {:.1?}", copied.0, copied.1);

        // The part with the most pads, and one with a few hundred, 0.1 mm further on each frame.
        let mut order: Vec<_> = (0..board.footprints.len()).collect();
        order.sort_by_key(|&i| board.footprints[i].pads.len());
        let some = order.iter().find(|&&i| board.footprints[i].pads.len() >= 200);
        for &part in some.into_iter().chain(order.last()) {
            let mut moved = board.clone();
            let mut frame = |i: i64| {
                let part = Arc::make_mut(&mut Arc::make_mut(&mut moved.footprints)[part]);
                part.place.at = part.place.at + Point::new(mm(0.1) * (i % 7 - 3), mm(0.1));
                time(&mut || drop(state.update(&moved)))
            };
            let (usual, worst) = middle((0..60).map(&mut frame).collect());
            let pads = board.footprints[part].pads.len();
            println!("  dragging {pads} pads: {usual:.2?}, worst {worst:.2?}");
            state.update(&board);
        }
        let mut moved = board.clone();
        let mut frame = |i: usize| {
            let track = &mut Arc::make_mut(&mut moved.tracks)[i * 97];
            track.width += 1;
            time(&mut || drop(state.update(&moved)))
        };
        let (usual, worst) = middle((0..60).map(&mut frame).collect());
        println!("  changing a track: {usual:.2?}, worst {worst:.2?}");
    }
}
